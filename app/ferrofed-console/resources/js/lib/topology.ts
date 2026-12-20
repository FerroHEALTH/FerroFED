// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Tone } from '@ferrohealth/ui';
import type { FlowEdgeSpec, FlowGraph, FlowNodeSpec } from '@ferrohealth/ui/flow';

import type { Health, Service, Topology, TopologyNode, TopologyOrganisation } from '@/types/view';

/** The id of the gateway in the graph. */
export const GATEWAY = 'gateway';

// A part's id in the graph names its kind, so an organisation and a node of one name stay apart.
const serviceId = (key: string) => `service:${key}`;
const organisationId = (id: string) => `organisation:${id}`;
const nodeId = (id: string) => `node:${id}`;

/** The words and marks the graph is drawn with, in the page's language. */
export type TopologyWords = {
    gateway: string;
    service: string;
    organisation: string;
    node: string;
    replica: (replica: string) => string;
    serviceName: (key: string) => string;
    health: (health: Health) => string;
    tone: (health: Health) => Tone;
    time: (ms: number) => string;
};

// Each part's box: wide enough for a node id and its answer time.
const NODE = { width: 168, height: 68 };

// An edge to a part in trouble carries the part's tone, so the path reads without colour alone.
function edgeTo(source: string, id: string, target: string, health: Health, words: TopologyWords): FlowEdgeSpec {
    const tone = words.tone(health);
    return {
        id,
        source,
        target,
        data: tone === 'warn' || tone === 'bad' ? { tone } : {},
    };
}

/**
 * The graph of a topology and the services the gateway asks, in three columns: the gateway; each
 * service and each organisation; and the nodes of each organisation. Nothing is drawn the reports do
 * not name.
 */
export function topologyGraph(topology: Topology, services: readonly Service[], words: TopologyWords): FlowGraph {
    const nodes: FlowNodeSpec[] = [
        {
            id: GATEWAY,
            type: 'status',
            label: `${words.gateway} ${topology.federation}`,
            data: { kind: words.gateway, title: topology.federation, line: words.replica(topology.replica) },
            ...NODE,
            partition: 0,
        },
    ];
    const edges: FlowEdgeSpec[] = [];
    for (const service of services) {
        const id = serviceId(service.key);
        const name = words.serviceName(service.key);
        nodes.push({
            id,
            type: 'status',
            label: `${words.service} ${name}, ${words.health(service.health)}`,
            data: {
                kind: words.service,
                title: name,
                tone: words.tone(service.health),
                state: words.health(service.health),
            },
            ...NODE,
            partition: 1,
        });
        edges.push(edgeTo(GATEWAY, `to:${id}`, id, service.health, words));
    }
    for (const organisation of topology.organisations) {
        const id = organisationId(organisation.id);
        const name = organisation.name ?? organisation.id;
        nodes.push({
            id,
            type: 'status',
            label: `${words.organisation} ${name}, ${words.health(organisation.health)}`,
            data: {
                kind: words.organisation,
                title: name,
                tone: words.tone(organisation.health),
                state: words.health(organisation.health),
            },
            ...NODE,
            partition: 1,
        });
        edges.push(edgeTo(GATEWAY, `to:${id}`, id, organisation.health, words));
        for (const node of organisation.nodes) {
            const time = node.times ? words.time(node.times.p50Ms) : null;
            nodes.push({
                id: nodeId(node.id),
                type: 'status',
                label: [`${words.node} ${node.id}`, words.health(node.health), time].filter(Boolean).join(', '),
                data: {
                    kind: time ? `${words.node} · ${time}` : words.node,
                    title: node.id,
                    tone: words.tone(node.health),
                    state: words.health(node.health),
                },
                ...NODE,
                partition: 2,
            });
            edges.push(edgeTo(id, `to:${nodeId(node.id)}`, nodeId(node.id), node.health, words));
        }
    }
    return { nodes, edges };
}

/** The part of the graph the operator picked, with what the inspector needs of it. */
export type Picked =
    | { kind: 'gateway' }
    | { kind: 'service'; service: Service }
    | { kind: 'organisation'; organisation: TopologyOrganisation }
    | { kind: 'node'; node: TopologyNode; organisation: TopologyOrganisation };

/** The part a graph id names, `null` for one the reports do not hold. */
export function pickedOf(topology: Topology, services: readonly Service[], id: string): Picked | null {
    if (id === GATEWAY) return { kind: 'gateway' };
    const service = services.find((each) => serviceId(each.key) === id);
    if (service) return { kind: 'service', service };
    for (const organisation of topology.organisations) {
        if (organisationId(organisation.id) === id) return { kind: 'organisation', organisation };
        const node = organisation.nodes.find((each) => nodeId(each.id) === id);
        if (node) return { kind: 'node', node, organisation };
    }
    return null;
}
