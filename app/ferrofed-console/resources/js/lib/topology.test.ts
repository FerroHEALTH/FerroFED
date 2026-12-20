// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { toneOf } from './health';
import { GATEWAY, pickedOf, topologyGraph, type TopologyWords } from './topology';
import type { Service, Topology } from '@/types/view';

const words: TopologyWords = {
    gateway: 'Gateway',
    service: 'Service',
    organisation: 'Organisation',
    node: 'Node',
    replica: (replica) => `Replica ${replica}`,
    serviceName: (key) => key,
    health: (health) => health,
    tone: toneOf,
    time: (ms) => `${ms} ms`,
};

const topology: Topology = {
    federation: 'example-federation',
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
    ],
};

const services: Service[] = [
    { key: 'resolver', health: 'reachable', fault: null },
    { key: 'directory', health: 'degraded', fault: 'registry-invalid' },
];

describe('topology', () => {
    it('draws the gateway, every service, every organisation and every node, and nothing else', () => {
        const graph = topologyGraph(topology, services, words);
        expect(graph.nodes.map((node) => node.id)).toEqual([
            GATEWAY,
            'service:resolver',
            'service:directory',
            'organisation:org-a',
            'node:node-a',
            'organisation:org-b',
            'node:node-b',
            'node:node-c',
        ]);
        expect(graph.edges.map((edge) => `${edge.source} > ${edge.target}`)).toEqual([
            'gateway > service:resolver',
            'gateway > service:directory',
            'gateway > organisation:org-a',
            'organisation:org-a > node:node-a',
            'gateway > organisation:org-b',
            'organisation:org-b > node:node-b',
            'organisation:org-b > node:node-c',
        ]);
        expect(graph.nodes.map((node) => node.partition)).toEqual([0, 1, 1, 1, 2, 1, 2, 2]);
    });

    it('marks the path to a part in trouble with its tone', () => {
        const graph = topologyGraph(topology, services, words);
        const to = (target: string) => graph.edges.find((edge) => edge.target === target)?.data;
        expect(to('service:directory')).toEqual({ tone: 'warn' });
        expect(to('organisation:org-b')).toEqual({ tone: 'bad' });
        expect(to('organisation:org-a')).toEqual({});
    });

    it('names a node with its answer time and an organisation without a name by its id', () => {
        const graph = topologyGraph(topology, services, words);
        expect(graph.nodes.find((node) => node.id === 'node:node-a')?.data).toMatchObject({ kind: 'Node · 120 ms' });
        expect(graph.nodes.find((node) => node.id === 'organisation:org-b')?.data).toMatchObject({ title: 'org-b' });
    });

    it('finds the picked part, and none for an id the reports do not hold', () => {
        expect(pickedOf(topology, services, GATEWAY)).toEqual({ kind: 'gateway' });
        expect(pickedOf(topology, services, 'service:directory')).toMatchObject({ kind: 'service' });
        expect(pickedOf(topology, services, 'organisation:org-b')).toMatchObject({ kind: 'organisation' });
        expect(pickedOf(topology, services, 'node:node-c')).toMatchObject({
            kind: 'node',
            organisation: { id: 'org-b' },
        });
        expect(pickedOf(topology, services, 'node:node-x')).toBeNull();
    });
});
