// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Edge, Node } from '@xyflow/react';
import { describe, expect, it } from 'vite-plus/test';

import { toneOf } from './health';
import {
    CALLER,
    GATEWAY,
    PART,
    SIDE,
    cardHeight,
    pickedOf,
    topologyGraph,
    topologyOutline,
    withCallers,
    type TopologyWords,
} from './topology';
import type { Service, Topology, TopologyCaller } from '@/types/view';

const words: TopologyWords = {
    gateway: 'Gateway',
    service: 'Service',
    organisation: 'Organisation',
    node: 'Node',
    noNode: 'No node yet',
    usedBy: 'Used by the gateway',
    askedBy: 'Asked by the gateway',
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

// The graph as the hub layout lays it out: the services in a column on the left, the gateway in
// the centre and the organisations in a column on the right.
function laid(): { nodes: Node[]; edges: Edge[] } {
    const graph = topologyGraph(topology, services, words);
    const column: Record<number, number> = { 0: 0, 1: 260, 2: 520 };
    const rows = new Map<number, number>();
    const nodes = graph.nodes.map((node): Node => {
        const partition = node.partition ?? 1;
        const y = rows.get(partition) ?? 0;
        rows.set(partition, y + (node.height ?? PART.height) + 16);
        return {
            id: node.id,
            type: node.type,
            data: node.data,
            position: { x: column[partition] ?? 0, y: partition === 1 ? 80 : y },
            width: node.width,
            height: node.height,
        };
    });
    const edges = graph.edges.map((edge): Edge => ({ ...edge, type: 'state', data: edge.data ?? {} }));
    return { nodes, edges };
}

const centre = (node: Node | undefined) => (node?.position.x ?? 0) + (node?.width ?? 0) / 2;

describe('the topology graph', () => {
    it('puts the services left of the gateway and the organisations right of it, and nothing else', () => {
        const graph = topologyGraph(topology, services, words);
        expect(graph.nodes.map((node) => [node.id, node.partition])).toEqual([
            [GATEWAY, 1],
            ['service:resolver', 0],
            ['service:directory', 0],
            ['service:audit_repository', 0],
            ['organisation:org-a', 2],
            ['organisation:org-b', 2],
            ['organisation:org-c', 2],
        ]);
        expect(graph.edges.map((edge) => `${edge.source} > ${edge.target}`)).toEqual([
            'gateway > service:resolver',
            'gateway > service:directory',
            'gateway > service:audit_repository',
            'gateway > organisation:org-a',
            'gateway > organisation:org-b',
            'gateway > organisation:org-c',
        ]);
    });

    it('marks the path to a part in trouble with its tone and dashes the audit edge', () => {
        const graph = topologyGraph(topology, services, words);
        const to = (target: string) => graph.edges.find((edge) => edge.target === target)?.data;
        expect(to('service:directory')).toEqual({ tone: 'warn' });
        expect(to('organisation:org-b')).toEqual({ tone: 'bad' });
        expect(to('organisation:org-a')).toEqual({});
        expect(to('service:resolver')).toEqual({});
        expect(to('service:audit_repository')).toEqual({ reached: false });
    });

    it('lists each node in its organisation, a node in trouble by its state, and an organisation with no node says so', () => {
        const graph = topologyGraph(topology, services, words);
        const card = (id: string) => graph.nodes.find((node) => node.id === id);
        expect(card('organisation:org-a')?.data).toMatchObject({
            title: 'Example Hospital A',
            nodes: [{ id: 'node-a', tone: 'ok', note: '120 ms' }],
        });
        expect(card('organisation:org-b')?.data).toMatchObject({
            title: 'org-b',
            nodes: [
                { id: 'node-b', note: 'reachable' },
                { id: 'node-c', tone: 'bad', note: 'unreachable' },
            ],
        });
        expect(card('organisation:org-c')?.data).toMatchObject({ nodes: [], empty: 'No node yet' });
        expect(card('organisation:org-b')?.height).toBe(cardHeight(2));
        expect(card('organisation:org-c')?.height).toBe(cardHeight(1));
        expect(cardHeight(2)).toBeGreaterThan(cardHeight(1));
    });

    it('draws the gateway with its answer times, or its replica when none are timed', () => {
        const gateway = (value: Topology) => topologyGraph(value, services, words).nodes[0]?.data;
        expect(gateway(topology)).toMatchObject({ title: 'example-federation', line: '412 ms / 1840 ms' });
        expect(gateway({ ...topology, times: null })).toMatchObject({ line: 'Replica replica-1' });
    });
});

describe('the callers above the gateway', () => {
    it('centres one caller above the gateway and moves the rest down to make room', () => {
        const before = laid();
        const drawn = withCallers(before, [epd], words);
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        const caller = drawn.nodes.find((node) => node.id === 'caller:https://smart.example.org');
        expect(centre(caller)).toBe(centre(gateway));
        expect((caller?.position.y ?? 0) + CALLER.height).toBeLessThan(gateway?.position.y ?? 0);
        const was = before.nodes.find((node) => node.id === 'service:resolver')?.position.y ?? 0;
        expect(drawn.nodes.find((node) => node.id === 'service:resolver')?.position.y).toBeGreaterThan(was);
        expect(drawn.edges[0]).toMatchObject({
            source: 'caller:https://smart.example.org',
            target: GATEWAY,
            targetHandle: SIDE.top,
        });
    });

    it('lays several callers in one row, in order, centred on the gateway without overlapping', () => {
        const drawn = withCallers(laid(), [epd, ncp, portal], words);
        const row = drawn.nodes.filter((node) => node.type === 'caller');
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

    it('centres the contact point over the gateway, with the other callers beside it, wherever the trust list puts it', () => {
        const drawn = withCallers(laid(), [epd, portal, ncp], words);
        const row = drawn.nodes.filter((node) => node.type === 'caller');
        expect(row.map((node) => node.id)).toEqual([
            'caller:https://smart.example.org',
            'caller:https://ncp.example.net',
            'caller:https://smart.example.org/patients',
        ]);
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        expect(centre(row[1])).toBe(centre(gateway));
    });

    it('centres the row on the gateway when no caller is a contact point', () => {
        const drawn = withCallers(laid(), [epd, portal], words);
        const row = drawn.nodes.filter((node) => node.type === 'caller');
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        expect(((row[0]?.position.x ?? 0) + (row[1]?.position.x ?? 0) + CALLER.width) / 2).toBe(centre(gateway));
    });

    it('lifts the gateway to the top of its columns and moves nothing else when no issuer calls it', () => {
        const before = laid();
        const drawn = withCallers(before, [], words);
        const body = drawn.nodes.filter((node) => !node.id.startsWith('heading:'));
        expect(body.map((node) => [node.id, node.position])).toEqual(
            before.nodes.map((node) => [node.id, node.id === GATEWAY ? { x: node.position.x, y: 0 } : node.position]),
        );
        expect(drawn.nodes.some((node) => node.type === 'caller')).toBe(false);
    });

    it('places the callers above every column, however tall the columns are', () => {
        const drawn = withCallers(laid(), [epd, ncp, portal], words);
        const lowest = Math.max(
            ...drawn.nodes.filter((node) => node.type === 'caller').map((node) => node.position.y + CALLER.height),
        );
        const columns = drawn.nodes.filter((node) => node.type !== 'caller');
        expect(Math.min(...columns.map((node) => node.position.y))).toBeGreaterThan(lowest);
        const gateway = drawn.nodes.find((node) => node.id === GATEWAY);
        const first = drawn.nodes.find((node) => node.id === 'service:resolver');
        expect(gateway?.position.y).toBe(first?.position.y);
    });

    it('lifts a column the layout centred until its first part is level with the gateway', () => {
        const before = laid();
        const centred = before.nodes.map((node) =>
            node.type === 'organisation'
                ? { ...node, position: { x: node.position.x, y: node.position.y + 300 } }
                : node,
        );
        const drawn = withCallers({ nodes: centred, edges: before.edges }, [epd], words);
        const at = (id: string) => drawn.nodes.find((node) => node.id === id)?.position.y;
        expect(at('organisation:org-a')).toBe(at(GATEWAY));
        expect((at('organisation:org-b') ?? 0) - (at('organisation:org-a') ?? 0)).toBe(
            (before.nodes.find((node) => node.id === 'organisation:org-b')?.position.y ?? 0) -
                (before.nodes.find((node) => node.id === 'organisation:org-a')?.position.y ?? 0),
        );
    });

    it('sends each gateway edge out by the side its part lies on', () => {
        const drawn = withCallers(laid(), [epd], words);
        const out = (target: string) => drawn.edges.find((edge) => edge.target === target)?.sourceHandle;
        expect(out('service:resolver')).toBe(SIDE.left);
        expect(out('organisation:org-a')).toBe(SIDE.right);
    });

    it('heads the services and the organisations, each above its first part', () => {
        const drawn = withCallers(laid(), [epd], words);
        const at = (id: string) => drawn.nodes.find((node) => node.id === id);
        expect(at('heading:service')?.data).toEqual({ text: 'Used by the gateway' });
        expect(at('heading:service')?.position.y).toBeLessThan(at('service:resolver')?.position.y ?? 0);
        expect(at('heading:organisation')?.data).toEqual({ text: 'Asked by the gateway' });
        expect(at('heading:organisation')?.selectable).toBe(false);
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
