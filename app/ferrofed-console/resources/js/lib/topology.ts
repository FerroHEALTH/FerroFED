// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Tone } from '@ferrohealth/ui';
import type { FlowEdgeSpec, FlowGraph, FlowNodeSpec, OutlineItem } from '@ferrohealth/ui/flow';

import type { Health, Service, Topology, TopologyCaller, TopologyNode, TopologyOrganisation } from '@/types/view';

/** The id of the gateway in the graph. */
export const GATEWAY = 'gateway';

// A part's id in the graph names its kind, so an organisation and a node of one name stay apart.
const callerId = (iss: string) => `caller:${iss}`;
const serviceId = (key: string) => `service:${key}`;
const organisationId = (id: string) => `organisation:${id}`;
const nodeId = (id: string) => `node:${id}`;

/** The words and marks the graph is drawn with, in the page's language. */
export type TopologyWords = {
    gateway: string;
    service: string;
    organisation: string;
    node: string;
    noNode: string;
    usedBy: string;
    askedBy: string;
    replica: (replica: string) => string;
    serviceName: (key: string) => string;
    callerKind: (caller: TopologyCaller) => string;
    callerName: (caller: TopologyCaller) => string;
    callerLine: (caller: TopologyCaller) => string;
    health: (health: Health) => string;
    tone: (health: Health) => Tone;
    time: (ms: number) => string;
};

/** The data of a caller, the gateway or a service as the topology draws it. */
export type PartData = { kind: string; title: string; line?: string; tone?: Tone; state?: string };

/**
 * One node of an organisation as its card lists it: its answer time when it is reachable and timed,
 * else its state, so a node in trouble is named in words and not by its dot alone.
 */
export type MemberChip = { id: string; tone: Tone; note: string };

/** The data of an organisation: its card with a line per node, or a line saying it has none. */
export type OrganisationData = PartData & { nodes: MemberChip[]; empty: string };

/** The size of a caller. */
export const CALLER = { width: 180, height: 70 };

/** The size of the gateway and of a service. */
export const PART = { width: 200, height: 70 };

// An organisation's card: its head, a line per node and the space below the last.
const CARD = { width: 240, head: 52, line: 22, foot: 8 };

/** The height of an organisation's card listing `nodes` nodes; one with no node keeps a line to say so. */
export function cardHeight(nodes: number): number {
    return CARD.head + CARD.line * Math.max(nodes, 1) + CARD.foot;
}

// An edge to a part in trouble carries the part's tone, so the path reads without colour alone.
function edgeTo(id: string, target: string, health: Health, words: TopologyWords): FlowEdgeSpec {
    const tone = words.tone(health);
    return { id, source: GATEWAY, target, data: tone === 'warn' || tone === 'bad' ? { tone } : {} };
}

// The gateway sends its audit records and waits for no answer, so a healthy audit edge is dashed.
function serviceEdge(service: Service, words: TopologyWords): FlowEdgeSpec {
    const edge = edgeTo(`to:${serviceId(service.key)}`, serviceId(service.key), service.health, words);
    return service.key.startsWith('audit') && !edge.data?.tone ? { ...edge, data: { reached: false } } : edge;
}

/**
 * The federation for the `columns` layout, read top to bottom: the callers in a row above the
 * gateway, the services it uses in a column on its left and each organisation with its nodes in its
 * card in a column on its right, each column headed by what it holds. Nothing is drawn the reports
 * do not name.
 */
export function topologyGraph(
    topology: Topology,
    callers: readonly TopologyCaller[],
    services: readonly Service[],
    words: TopologyWords,
): FlowGraph {
    const row = rowOrder(callers).map((caller): FlowNodeSpec => ({
        id: callerId(caller.iss),
        type: 'status',
        label: `${words.callerKind(caller)} ${words.callerName(caller)}`,
        data: {
            kind: words.callerKind(caller),
            title: words.callerName(caller),
            line: words.callerLine(caller),
        } satisfies PartData,
        ...CALLER,
        place: 'top',
    }));
    const gateway: FlowNodeSpec = {
        id: GATEWAY,
        type: 'status',
        label: `${words.gateway} ${topology.federation}`,
        data: {
            kind: words.gateway,
            title: topology.federation,
            line: topology.times
                ? `${words.time(topology.times.p50Ms)} / ${words.time(topology.times.p95Ms)}`
                : words.replica(topology.replica),
        } satisfies PartData,
        ...PART,
        place: 'centre',
    };
    const used = services.map((service): FlowNodeSpec => ({
        id: serviceId(service.key),
        type: 'status',
        label: `${words.service} ${words.serviceName(service.key)}, ${words.health(service.health)}`,
        data: {
            kind: words.service,
            title: words.serviceName(service.key),
            tone: words.tone(service.health),
            state: words.health(service.health),
        } satisfies PartData,
        ...PART,
        place: 'left',
    }));
    const asked = topology.organisations.map((organisation): FlowNodeSpec => ({
        id: organisationId(organisation.id),
        type: 'organisation',
        label: `${words.organisation} ${organisation.name ?? organisation.id}, ${words.health(organisation.health)}`,
        data: {
            kind: words.organisation,
            title: organisation.name ?? organisation.id,
            tone: words.tone(organisation.health),
            state: words.health(organisation.health),
            empty: words.noNode,
            nodes: organisation.nodes.map((node) => ({
                id: node.id,
                tone: words.tone(node.health),
                note:
                    node.health === 'reachable' && node.times
                        ? words.time(node.times.p50Ms)
                        : words.health(node.health),
            })),
        } satisfies OrganisationData,
        width: CARD.width,
        height: cardHeight(organisation.nodes.length),
        place: 'right',
    }));
    return {
        nodes: [...row, gateway, ...used, ...asked],
        edges: [
            ...callers.map((caller): FlowEdgeSpec => ({
                id: `from:${callerId(caller.iss)}`,
                source: callerId(caller.iss),
                target: GATEWAY,
            })),
            ...services.map((service) => serviceEdge(service, words)),
            ...topology.organisations.map((organisation) =>
                edgeTo(
                    `to:${organisationId(organisation.id)}`,
                    organisationId(organisation.id),
                    organisation.health,
                    words,
                ),
            ),
        ],
        headings: { left: words.usedBy, right: words.askedBy },
    };
}

/**
 * The callers in the order of their row: the contact points in the middle, so the first stands
 * centred over the gateway, and the other callers in their own order on either side of them.
 */
function rowOrder(callers: readonly TopologyCaller[]): TopologyCaller[] {
    const points = callers.filter((caller) => caller.contactPoint);
    const others = callers.filter((caller) => !caller.contactPoint);
    const half = Math.ceil(others.length / 2);
    return [...others.slice(0, half), ...points, ...others.slice(half)];
}

/**
 * The text alternative of the graph in its reading order: the callers, the gateway, the services,
 * then each organisation holding its nodes.
 */
export function topologyOutline(
    topology: Topology,
    callers: readonly TopologyCaller[],
    services: readonly Service[],
    words: TopologyWords,
): OutlineItem[] {
    const leaf = (id: string, label: string): OutlineItem => ({ id, label, children: [] });
    return [
        ...callers.map((caller) =>
            leaf(
                callerId(caller.iss),
                `${words.callerKind(caller)} ${words.callerName(caller)}, ${words.callerLine(caller)}`,
            ),
        ),
        leaf(GATEWAY, `${words.gateway} ${topology.federation}`),
        ...services.map((service) =>
            leaf(
                serviceId(service.key),
                `${words.service} ${words.serviceName(service.key)}, ${words.health(service.health)}`,
            ),
        ),
        ...topology.organisations.map((organisation) => ({
            id: organisationId(organisation.id),
            label: `${words.organisation} ${organisation.name ?? organisation.id}, ${words.health(organisation.health)}`,
            children: organisation.nodes.map((node) =>
                leaf(
                    nodeId(node.id),
                    [
                        `${words.node} ${node.id}`,
                        words.health(node.health),
                        node.times ? words.time(node.times.p50Ms) : null,
                    ]
                        .filter(Boolean)
                        .join(', '),
                ),
            ),
        })),
    ];
}

/** The part of the graph the operator picked, with what the inspector needs of it. */
export type Picked =
    | { kind: 'gateway' }
    | { kind: 'caller'; caller: TopologyCaller }
    | { kind: 'service'; service: Service }
    | { kind: 'organisation'; organisation: TopologyOrganisation }
    | { kind: 'node'; node: TopologyNode; organisation: TopologyOrganisation };

/** The part a graph id names, `null` for one the reports do not hold. */
export function pickedOf(
    topology: Topology,
    callers: readonly TopologyCaller[],
    services: readonly Service[],
    id: string,
): Picked | null {
    if (id === GATEWAY) return { kind: 'gateway' };
    const caller = callers.find((each) => callerId(each.iss) === id);
    if (caller) return { kind: 'caller', caller };
    const service = services.find((each) => serviceId(each.key) === id);
    if (service) return { kind: 'service', service };
    for (const organisation of topology.organisations) {
        if (organisationId(organisation.id) === id) return { kind: 'organisation', organisation };
        const node = organisation.nodes.find((each) => nodeId(each.id) === id);
        if (node) return { kind: 'node', node, organisation };
    }
    return null;
}
