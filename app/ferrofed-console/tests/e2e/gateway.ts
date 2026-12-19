// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

// The FerroFED gateway the screens read, on loopback in CI only: it answers each read the console
// makes with the invented fixture under `tests/fixtures/gateway/`, the same documents the Rust
// suite reads as the operator API's types, so every answer is one the gateway could give. No
// specification governs the stub itself: our own test design.

import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';

/** Where the gateway listens; the console's `[gateway]` names the same address. */
const BASE = 'http://127.0.0.1:18080';

const fixtures = new URL('../fixtures/gateway/', import.meta.url);

/** The fixture each read is answered with, by method and path. */
const answers = new Map<string, string>([
    ['OPTIONS /', 'options.json'],
    ['GET /operator/dependencies', 'dependencies.json'],
    ['GET /operator/incidents', 'incidents.json'],
    ['GET /operator/deployment', 'deployment.json'],
    ['GET /operator/stored-queries', 'stored-queries.json'],
]);

const server = createServer((request, response) => {
    const url = new URL(request.url ?? '/', BASE);
    if (request.method === 'GET' && url.pathname === '/up') {
        response.writeHead(204);
        response.end();
        return;
    }
    const fixture = answers.get(`${request.method} ${url.pathname}`);
    if (!fixture) {
        response.writeHead(404, { 'content-type': 'application/json' });
        response.end(JSON.stringify({ code: 'not-found', message: 'the stub gateway has no such read' }));
        return;
    }
    response.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' });
    response.end(readFileSync(new URL(fixture, fixtures)));
});

server.listen(Number(new URL(BASE).port), '127.0.0.1');
