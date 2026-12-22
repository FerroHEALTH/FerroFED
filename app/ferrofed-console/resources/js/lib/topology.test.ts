// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { layoutGraph, placed } from '@ferrohealth/ui/flow';
import type { Edge, Node } from '@xyflow/react';
import { describe, expect, it } from 'vite-plus/test';

import { toneOf } from './health';
import { CALLER, GATEWAY, pickedOf, topologyGraph, topologyOutline, type TopologyWords } from './topology';
import type { Service, Topology, TopologyCaller } from '@/types/view';

const words: TopologyWords = {
    gateway: 'Gateway',
    service: 'Service',
    organisation: 'Organisation',
    node: 'Node',
    noNode: 'No node yet',
    usedBy: 'Used by the gateway',
    askedBy: 'Organisations asked',
    theirNodes: 'Their nodes',
    nodeCount: (count) => (count === 1 ? '1 node' : `${count} nodes`),
    replica: (replica) => `Replica ${replica}`,
    serviceName: (key) => key,
    callerKind: (caller) => (caller.contactPoint ? 'Contact point' : 'Caller'),
    callerName: (caller) => caller.iss,
    callerLine: (caller) => `${caller.role}, ${caller.queries ?? '-'} today`,
    health: (health) => health,
    tone: toneOf,
    time: (ms) => `${ms} ms`,
};

const epd: TopologyCaller = { iss: 'https://smart.example.org', role: 'persons', contactPoint: false, queries: 700 };
const ncp: TopologyCaller = { iss: 'https://ncp.example.net', role: 'federation', contactPoint: true, queries: 85 };
const portal: TopologyCaller = {
    iss: 'https://smart.example.org/patients',
    role: 'patients',
    contactPoint: false,
    queries: null,
};

const topology: Topology = {
    federation: 'example-federation',
    callers: { state: 'read', value: [epd, ncp, portal] },
    times: { p50Ms: 412, p95Ms: 1840 },
    replica: 'replica-1',
    organisations: [
        {
            id: 'org-a',
            name: 'Example Hospital A',
            health: 'reachable',
            times: { p50Ms: 120, p95Ms: 340 },
            nodes: [{ id: 'node-a', health: 'reachable', times: { p50Ms: 120, p95Ms: 340 }, lastAnswer: null }],
        },
        {
            id: 'org-b',
            name: null,
            health: 'unreachable',
            times: null,
            nodes: [
                { id: 'node-b', health: 'reachable', times: null, lastAnswer: null },
                { id: 'node-c', health: 'unreachable', times: null, lastAnswer: null },
            ],
        },
        { id: 'org-c', name: 'Example Lab C', health: 'notProbed', times: null, nodes: [] },
    ],
};

const services: Service[] = [
    { key: 'resolver', health: 'reachable', fault: null },
    { key: 'directory', health: 'degraded', fault: 'registry-invalid' },
    { key: 'audit_repository', health: 'reachable', fault: null },
];

// The graph as the `columns` layout draws it.
async function laid(callers: readonly TopologyCaller[]): Promise<{ nodes: Node[]; edges: Edge[] }> {
    const graph = topologyGraph(topology, callers, services, words);
    return placed(graph, await layoutGraph(graph, 'columns'));
}

const centre = (node: Node | undefined) => (node?.position.x ?? 0) + (node?.width ?? 0) / 2;

describe('the topology graph', () => {
    it('puts the callers on top, the gateway in the centre, the services left and the organisations right, and nothing else', () => {
        const graph = topologyGraph(topology, [epd], services, words);
        expect(graph.nodes.map((node) => [node.id, node.place])).toEqual([
            ['caller:https://smart.example.org', 'top'],
            [GATEWAY, 'centre'],
            ['service:resolver', 'left'],
            ['service:directory', 'left'],
            ['service:audit_repository', 'left'],
            ['organisation:org-a', 'right'],
            ['node:node-a', 'outer'],
            ['organisation:org-b', 'right'],
            ['node:node-b', 'outer'],
            ['node:node-c', 'outer'],
            ['organisation:org-c', 'right'],
        ]);
        expect(graph.nodes.filter((node) => node.place === 'outer').map((node) => node.of)).toEqual([
            'organisation:org-a',
            'organisation:org-b',
            'organisation:org-b',
        ]);
        expect(graph.edges.map((edge) => `${edge.source} > ${edge.target}`)).toEqual([
            'caller:https://smart.example.org > gateway',
            'gateway > service:resolver',
            'gateway > service:directory',
            'gateway > service:audit_repository',
            'gateway > organisation:org-a',
            'gateway > organisation:org-b',
            'gateway > organisation:org-c',
            'organisation:org-a > node:node-a',
            'organisation:org-b > node:node-b',
            'organisation:org-b > node:node-c',
        ]);
        expect(graph.headings).toEqual({
            left: 'Used by the gateway',
            right: 'Organisations asked',
            outer: 'Their nodes',
        });
    });

    it('marks the path to a part in trouble with its tone and dashes the audit edge', () => {
        const graph = topologyGraph(topology, [], services, words);
        const to = (target: string) => graph.edges.find((edge) => edge.target === target)?.data;
        expect(to('service:directory')).toEqual({ tone: 'warn' });
        expect(to('organisation:org-b')).toEqual({ tone: 'bad' });
        expect(to('organisation:org-a')).toEqual({});
        expect(to('service:resolver')).toEqual({});
        expect(to('service:audit_repository')).toEqual({ reached: false });
        expect(to('node:node-a')).toEqual({});
        expect(to('node:node-c')).toEqual({ tone: 'bad' });
    });

    it('draws each node as its own card, a node in trouble by its state, and an organisation by its count of nodes', () => {
        const graph = topologyGraph(topology, [], services, words);
        const card = (id: string) => graph.nodes.find((node) => node.id === id);
        expect(card('organisation:org-a')?.data).toEqual({
            kind: 'Organisation',
            title: 'Example Hospital A',
            line: '1 node',
        });
        expect(card('organisation:org-b')?.data).toMatchObject({ title: 'org-b', line: '2 nodes' });
        expect(card('organisation:org-c')?.data).toMatchObject({ line: 'No node yet' });
        expect(card('node:node-a')?.data).toEqual({ title: 'node-a', tone: 'ok', line: '120 ms' });
        expect(card('node:node-b')?.data).toEqual({ title: 'node-b', tone: 'ok', line: 'reachable' });
        expect(card('node:node-c')?.data).toEqual({ title: 'node-c', tone: 'bad', line: 'unreachable' });
        expect(card('node:node-c')?.label).toBe('Node node-c, unreachable');
    });

    it('draws the gateway with its answer times, or its replica when none are timed', () => {
        const gateway = (value: Topology) => topologyGraph(value, [], services, words).nodes[0]?.data;
        expect(gateway(topology)).toMatchObject({ title: 'example-federation', line: '412 ms / 1840 ms' });
        expect(gateway({ ...topology, times: null })).toMatchObject({ line: 'Replica replica-1' });
    });
});

describe('the callers above the gateway', () => {
    it('centres one caller above the gateway, with an edge into its top', async () => {
        const drawn = await laid([epd]);
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        const caller = drawn.nodes.find((node) => node.id === 'caller:https://smart.example.org');
        expect(centre(caller)).toBe(centre(gateway));
        expect((caller?.position.y ?? 0) + (caller?.height ?? 0)).toBeLessThan(gateway?.position.y ?? 0);
        expect(drawn.edges[0]).toMatchObject({
            source: 'caller:https://smart.example.org',
            target: GATEWAY,
            sourceHandle: 'bottom',
            targetHandle: 'top',
        });
    });

    it('lays several callers in one row, in order, centred on the gateway without overlapping', async () => {
        const drawn = await laid([epd, ncp, portal]);
        const row = drawn.nodes.filter((node) => node.id.startsWith('caller:'));
        expect(row.map((node) => node.id)).toEqual([
            'caller:https://smart.example.org',
            'caller:https://ncp.example.net',
            'caller:https://smart.example.org/patients',
        ]);
        expect(new Set(row.map((node) => node.position.y)).size).toBe(1);
        row.slice(1).forEach((right, index) => {
            expect((row[index]?.position.x ?? 0) + CALLER.width).toBeLessThan(right.position.x);
        });
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        expect(centre(row[1])).toBe(centre(gateway));
        expect(drawn.edges.filter((edge) => edge.target === GATEWAY)).toHaveLength(3);
        expect(row[1]?.data).toMatchObject({ kind: 'Contact point', line: 'federation, 85 today' });
    });

    it('centres the contact point over the gateway, with the other callers beside it, wherever the trust list puts it', async () => {
        const drawn = await laid([epd, portal, ncp]);
        const row = drawn.nodes.filter((node) => node.id.startsWith('caller:'));
        expect(row.map((node) => node.id)).toEqual([
            'caller:https://smart.example.org',
            'caller:https://ncp.example.net',
            'caller:https://smart.example.org/patients',
        ]);
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        expect(centre(row[1])).toBe(centre(gateway));
    });

    it('centres the row on the gateway when no caller is a contact point', async () => {
        const drawn = await laid([epd, portal]);
        const row = drawn.nodes.filter((node) => node.id.startsWith('caller:'));
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        expect(((row[0]?.position.x ?? 0) + (row[1]?.position.x ?? 0) + CALLER.width) / 2).toBe(centre(gateway));
    });

    it('draws no caller and no bus when no issuer calls it', async () => {
        const drawn = await laid([]);
        expect(drawn.nodes.some((node) => node.id.startsWith('caller:'))).toBe(false);
        expect(drawn.edges.some((edge) => (edge.data as { bus?: unknown }).bus !== undefined)).toBe(false);
    });

    it('places the callers above every column, and centres the columns on the gateway', async () => {
        const drawn = await laid([epd, ncp, portal]);
        const lowest = Math.max(
            ...drawn.nodes
                .filter((node) => node.id.startsWith('caller:'))
                .map((node) => node.position.y + (node.height ?? 0)),
        );
        const columns = drawn.nodes.filter((node) => !node.id.startsWith('caller:'));
        expect(Math.min(...columns.map((node) => node.position.y))).toBeGreaterThan(lowest);
        const box = (id: string) => drawn.nodes.find((node) => node.id === id);
        const middle = (first: string, last: string) =>
            ((box(first)?.position.y ?? 0) + (box(last)?.position.y ?? 0) + (box(last)?.height ?? 0)) / 2;
        const gateway = (box(GATEWAY)?.position.y ?? 0) + (box(GATEWAY)?.height ?? 0) / 2;
        expect(middle('service:resolver', 'service:audit_repository')).toBe(gateway);
        // The right block is the organisations with their nodes, centred on the gateway as one.
        const right = drawn.nodes.filter((node) => node.id.startsWith('organisation:') || node.id.startsWith('node:'));
        const top = Math.min(...right.map((node) => node.position.y));
        const bottom = Math.max(...right.map((node) => node.position.y + (node.height ?? 0)));
        expect((top + bottom) / 2).toBe(gateway);
    });

    it('runs every caller edge along one bus into the gateway, side by side', async () => {
        const drawn = await laid([epd, ncp, portal]);
        const buses = drawn.edges
            .filter((edge) => edge.target === GATEWAY)
            .map((edge) => (edge.data as { bus?: { y: number; shift: number } }).bus);
        expect(new Set(buses.map((bus) => bus?.y)).size).toBe(1);
        expect(buses.map((bus) => bus?.shift).toSorted((a, b) => (a ?? 0) - (b ?? 0))).toEqual([-16, 0, 16]);
    });

    it('stands each node beside its organisation, the edge between them leaving its right side', async () => {
        const drawn = await laid([epd]);
        const box = (id: string) => drawn.nodes.find((node) => node.id === id);
        const organisation = box('organisation:org-b');
        for (const id of ['node:node-b', 'node:node-c']) {
            expect(box(id)?.position.x).toBeGreaterThan((organisation?.position.x ?? 0) + (organisation?.width ?? 0));
        }
        expect(drawn.edges.find((edge) => edge.target === 'node:node-c')).toMatchObject({
            source: 'organisation:org-b',
            sourceHandle: 'right',
            targetHandle: 'left',
        });
    });

    it('sends each gateway edge out by the side its part lies on', async () => {
        const drawn = await laid([epd]);
        const out = (target: string) => drawn.edges.find((edge) => edge.target === target);
        expect(out('service:resolver')).toMatchObject({ sourceHandle: 'left', targetHandle: 'right' });
        expect(out('organisation:org-a')).toMatchObject({ sourceHandle: 'right', targetHandle: 'left' });
    });

    it('heads the services, the organisations and their nodes, each above its first part', async () => {
        const drawn = await laid([epd]);
        const at = (id: string) => drawn.nodes.find((node) => node.id === id);
        expect(at('heading:left')?.data).toEqual({ heading: 'Used by the gateway' });
        expect(at('heading:left')?.position.y).toBeLessThan(at('service:resolver')?.position.y ?? 0);
        expect(at('heading:right')?.data).toEqual({ heading: 'Organisations asked' });
        expect(at('heading:right')?.selectable).toBe(false);
        expect(at('heading:outer')?.data).toEqual({ heading: 'Their nodes' });
        expect(at('heading:outer')?.position.y).toBe(at('heading:right')?.position.y);
    });
});

describe('the list view', () => {
    it('reads the callers, the gateway, the services, then each organisation with its nodes', () => {
        const outline = topologyOutline(topology, [epd, ncp], services, words);
        expect(outline.map((item) => item.id)).toEqual([
            'caller:https://smart.example.org',
            'caller:https://ncp.example.net',
            GATEWAY,
            'service:resolver',
            'service:directory',
            'service:audit_repository',
            'organisation:org-a',
            'organisation:org-b',
            'organisation:org-c',
        ]);
        expect(outline[0]?.label).toBe('Caller https://smart.example.org, persons, 700 today');
        expect(outline[7]?.children.map((item) => item.label)).toEqual([
            'Node node-b, reachable',
            'Node node-c, unreachable',
        ]);
        expect(outline[8]?.children).toEqual([]);
    });

    it('starts at the gateway when no issuer calls it', () => {
        expect(topologyOutline(topology, [], services, words)[0]?.id).toBe(GATEWAY);
    });
});

describe('the picked part', () => {
    it('finds the picked part, and none for an id the reports do not hold', () => {
        const callers = [epd, ncp];
        expect(pickedOf(topology, callers, services, GATEWAY)).toEqual({ kind: 'gateway' });
        expect(pickedOf(topology, callers, services, 'caller:https://ncp.example.net')).toEqual({
            kind: 'caller',
            caller: ncp,
        });
        expect(pickedOf(topology, callers, services, 'service:directory')).toMatchObject({ kind: 'service' });
        expect(pickedOf(topology, callers, services, 'organisation:org-b')).toMatchObject({ kind: 'organisation' });
        expect(pickedOf(topology, callers, services, 'node:node-c')).toMatchObject({
            kind: 'node',
            organisation: { id: 'org-b' },
        });
        expect(pickedOf(topology, callers, services, 'node:node-x')).toBeNull();
    });
});
