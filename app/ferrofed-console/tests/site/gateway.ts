// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

// The FerroFED gateway the website's screens read, on loopback in CI only: the documents of
// `tests/fixtures/gateway/`, which the Rust suite reads as the operator API's types, with a healthy
// federation of three invented organisations in place of the fixture's two. No specification
// governs the stub: our own test design.

import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';

import { answers } from '../e2e/answers.ts';

/** Where the gateway listens; the console's `[gateway]` names the same address. */
const BASE = 'http://127.0.0.1:18080';

const fixtures = new URL('../fixtures/gateway/', import.meta.url);

/** The invented organisations, each with its one node and that node's answer times. */
const ORGANISATIONS = [
    { id: 'city-hospital', name: 'City Hospital', node: 'hospital-record', times: { p50_ms: 118, p95_ms: 340 } },
    { id: 'harbour-practice', name: 'Harbour Practice', node: 'practice-record', times: { p50_ms: 96, p95_ms: 270 } },
    { id: 'lakeside-care-home', name: 'Lakeside Care Home', node: 'care-record', times: { p50_ms: 142, p95_ms: 390 } },
];

/** The invented callers, in the fixture's order: the staff, the patients and the contact point. */
const CALLERS = [
    { issuer: 'https://staff.example.org', queries: 700 },
    { issuer: 'https://patients.example.org', queries: 140 },
    { issuer: 'https://ncp.example.net', queries: 85 },
];

type Node = { endpoints: object[] };

/** Each fixture that changes, as the healthy federation answers it. */
const healthy: Record<string, (read: Record<string, unknown>) => object> = {
    'nodes.json': (read) => {
        const [first] = read.nodes as Node[];
        return {
            ...read,
            organisations: ORGANISATIONS.map(({ id, times }) => ({ organisation: id, times })),
            nodes: ORGANISATIONS.map(({ id, name, node, times }) => ({
                ...first,
                node,
                organisation: id,
                organisation_name: name,
                times,
                endpoints: first?.endpoints.map((endpoint) => ({ ...endpoint, endpoint: `${node}-rest`, times })),
            })),
        };
    },
    'dependencies.json': (read) => ({
        replica: read.replica,
        endpoints: Object.fromEntries(ORGANISATIONS.map(({ node }) => [`${node}-rest`, 'up'])),
        resolver: 'up',
        consent: 'up',
        audit_repository: 'up',
    }),
    'trust.json': (read) => ({
        ...read,
        issuers: CALLERS.map(({ issuer }, at) => ({ ...(read.issuers as object[])[at], issuer })),
    }),
    'queries.json': (read) => ({
        ...read,
        summary: {
            ...(read.summary as object),
            issuers: Object.fromEntries(CALLERS.map(({ issuer, queries }) => [issuer, queries])),
        },
    }),
};

const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', BASE);
    if (url.pathname === '/up') {
        response.writeHead(204);
        response.end();
        return;
    }
    const fixture = answers.get(`${request.method} ${url.pathname}`);
    if (!fixture) {
        response.writeHead(404, { 'content-type': 'application/problem+json' });
        response.end(JSON.stringify({ title: 'Not Found', status: 404, code: 'not-found' }));
        return;
    }
    const body = readFileSync(new URL(fixture, fixtures), 'utf8');
    const change = healthy[fixture];
    response.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' });
    response.end(change ? JSON.stringify(change(JSON.parse(body) as Record<string, unknown>)) : body);
});

server.listen(Number(new URL(BASE).port), '127.0.0.1');
