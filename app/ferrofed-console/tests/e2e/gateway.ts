// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

// The FerroFED gateway the screens read, on loopback in CI only: it answers each read the console
// makes with the invented fixture under `tests/fixtures/gateway/`, the same documents the Rust
// suite reads as the operator API's types, so every answer is one the gateway could give. No
// specification governs the stub itself: our own test design.

import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';

import { serves } from '../served/served.ts';
import { answers, FIXTURE_QUERY_ID } from './answers.ts';

/** Where the gateway listens; the console's `[gateway]` names the same address. */
const BASE = 'http://127.0.0.1:18080';

const fixtures = new URL('../fixtures/gateway/', import.meta.url);

/**
 * The resources of the fixture, with the waiting organisation's node on three endpoints, one of them suspended and
 * one for the exchange format, with a node of twelve endpoints whose names are as long as the registry takes, and
 * with a binding section the console holds.
 */
function resources(text: string): string {
    const read = JSON.parse(text) as {
        members: {
            node: string;
            organisation: string;
            system_id: string;
            endpoints: string[];
            owner: string;
            state?: string;
            member?: {
                organisation: { id: string; name: string };
                node: { id: string; system_id: string };
                endpoints: Record<string, string | string[]>[];
            };
        }[];
        sections: object[];
    };
    const waiting = read.members.find((held) => held.node === 'node-d');
    waiting?.endpoints.push('node-d-old');
    waiting?.member?.endpoints.push({
        id: 'node-d-old',
        url: 'https://old.cdr-d.example.org/openehr/v1',
        connection_type: 'openehr-rest-query',
        status: 'suspended',
    });
    waiting?.endpoints.push('node-d-fhir');
    waiting?.member?.endpoints.push({
        id: 'node-d-fhir',
        url: 'https://cdr-d.example.org/fhir',
        connection_type: 'hl7-fhir-rest',
        status: 'active',
        categories: ['Patient-Summaries', 'nl-example-category-of-a-long-national-name'],
        profiles: ['https://example.org/fhir/StructureDefinition/an-invented-profile-with-a-long-name-for-the-form'],
        ehr_id_system: 'urn:oid:2.999.1',
    });
    const node = 'node-of-the-regional-collaboration-of-invented-hospitals-north-1';
    const wide = Array.from(
        { length: 12 },
        (_, at) => `endpoint-of-the-regional-collaboration-of-invented-hospitals-${at + 10}`,
    );
    read.members.push({
        node,
        organisation: 'organisation-of-the-regional-collaboration-of-invented-hospitals',
        system_id: 'cdr.regional-collaboration-of-invented-hospitals.example.org',
        endpoints: wide,
        owner: 'console',
        state: 'pending',
        member: {
            organisation: {
                id: 'organisation-of-the-regional-collaboration-of-invented-hospitals',
                name: 'Regional Collaboration of Invented Hospitals, Clinics and Long-Term Care Homes of the Northern Provinces',
            },
            node: { id: node, system_id: 'cdr.regional-collaboration-of-invented-hospitals.example.org' },
            endpoints: wide.map((id, at) => ({
                id,
                url: `https://${id}.regional-collaboration-of-invented-hospitals.example.org/ehrbase/rest/openehr/v1`,
                connection_type: 'openehr-rest-query',
                status: at % 4 === 3 ? 'suspended' : 'active',
            })),
        },
    });
    read.sections.push({
        resource: { binding: 'pixm' },
        owner: 'console',
        state: 'running',
        settings:
            '{ base_url = "https://resolver.example.org/a/long/path/of/an/invented/resolver/fhir", timeout = "5s", retries = 2, nodes = ["node-a", "node-b"], oauth2 = { client_id = "ferrofed-gateway" } }',
        secrets: [{ key: 'oauth2.client_secret', reference: '/var/lib/ferrofed/secrets/pixm-client_secret' }],
    });
    return JSON.stringify(read);
}

/** A gateway of an empty federation: the lists of the fixture without their rows, and no count above zero. */
function empty(fixture: string, text: string): string {
    const read = JSON.parse(text) as Record<string, unknown>;
    const without = (lists: string[]) => Object.assign(read, Object.fromEntries(lists.map((list) => [list, []])));
    switch (fixture) {
        case 'options.json':
            without(['endpoints']);
            break;
        case 'dependencies.json':
            read.endpoints = {};
            break;
        case 'nodes.json':
            without(['nodes', 'organisations']);
            break;
        case 'resources.json':
            without(['members', 'sections']);
            break;
        case 'incidents.json':
            without(['recent', 'cleared']);
            read.counts = zeroed(read.counts);
            break;
        case 'stored-queries.json':
        case 'queries.json':
        case 'consent.json':
            without(['items']);
            read.total = 0;
            if (read.summary)
                read.summary = { ...(zeroed(read.summary) as object), clients: {}, stored: {}, issuers: {} };
            break;
        case 'audit.json':
            Object.assign(read.page as object, { items: [], total: 0 });
            break;
    }
    return JSON.stringify(read);
}

/** `value` with every number zero and every measured time unknown. */
function zeroed(value: unknown): unknown {
    if (typeof value === 'number') return 0;
    if (Array.isArray(value)) return value.map(zeroed);
    if (value === null || typeof value !== 'object') return value;
    return Object.fromEntries(
        Object.entries(value).map(([key, held]) => [key, key.endsWith('_ms') ? null : zeroed(held)]),
    );
}

const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', BASE);
    if (request.method === 'GET' && url.pathname === '/up') {
        response.writeHead(204);
        response.end();
        return;
    }
    // The self-description is public; everything else takes the operator's token, as the gateway does.
    if (request.method !== 'OPTIONS' && !request.headers.authorization?.startsWith('Bearer ')) {
        response.writeHead(401, { 'content-type': 'application/problem+json', 'www-authenticate': 'Bearer' });
        response.end(JSON.stringify({ title: 'Unauthorized', status: 401, code: 'unauthenticated' }));
        return;
    }
    // The operator `provider.ts` signed in decides what the gateway is to them.
    const operator = request.headers.authorization?.slice('Bearer '.length).split('.')[0];
    if (operator === 'refused') {
        response.writeHead(403, { 'content-type': 'application/problem+json' });
        response.end(JSON.stringify({ title: 'Forbidden', status: 403, code: 'scope-insufficient' }));
        return;
    }
    if (operator === 'silent') {
        request.socket.destroy();
        return;
    }
    if (!serves(request.method ?? 'GET', url.pathname)) {
        console.error(`the gateway serves no ${request.method} ${url.pathname}`);
        response.writeHead(500, { 'content-type': 'application/problem+json' });
        response.end(JSON.stringify({ title: 'The gateway serves no such route', status: 500 }));
        return;
    }
    const fixture = answers.get(`${request.method} ${url.pathname}`);
    if (!fixture) {
        response.writeHead(404, { 'content-type': 'application/problem+json' });
        response.end(JSON.stringify({ title: 'Not Found', status: 404, code: 'not-found' }));
        return;
    }
    // The admin listener answers a saved or imported revision 201 Created, as the gateway does.
    const created = request.method !== 'GET' && (fixture === 'revision.json' || fixture === 'imported.json');
    // One member of the fixture misses its copy, which the gateway answers 207 Multi-Status.
    const partly = fixture === 'copies.json';
    response.writeHead(created ? 201 : partly ? 207 : 200, {
        'content-type': fixture.endsWith('.toml') ? 'application/toml' : 'application/json',
        'cache-control': 'no-store',
        'x-request-id': FIXTURE_QUERY_ID,
    });
    const body = readFileSync(new URL(fixture, fixtures));
    if (operator === 'empty' && fixture.endsWith('.json')) {
        response.end(empty(fixture, body.toString()));
        return;
    }
    response.end(fixture === 'resources.json' ? resources(body.toString()) : body);
});

server.listen(Number(new URL(BASE).port), '127.0.0.1');
