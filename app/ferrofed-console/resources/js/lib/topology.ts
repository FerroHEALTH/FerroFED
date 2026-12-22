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
    theirNodes: string;
    nodeCount: (count: number) => string;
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
 * The data of a federation node: its id with its state's dot, then its answer time when it is
 * reachable and timed, else its state, so a node in trouble is named in words and not by its dot.
 */
export type MemberData = { title: string; tone: Tone; line: string };

/** The width of a caller. The library gives each card the height its rows need. */
export const CALLER = { width: 180 };

/** The width of the gateway and of a service. */
export const PART = { width: 200 };

/** The width of an organisation. */
export const ORGANISATION = { width: 190 };

/** The width of a federation node. */
export const MEMBER = { width: 200 };

// An edge to a part in trouble carries the part's tone, so the path reads without colour alone.
function edgeTo(id: string, target: string, health: Health, words: TopologyWords): FlowEdgeSpec {
    const tone = words.tone(health);
    return { id, source: GATEWAY, target, data: tone === 'warn' || tone === 'bad' ? { tone } : {} };
}

// An organisation's edge to one of its nodes reads as the node: dashed in its tone when it is slow
// or does not answer, and dashed and faded when it is excluded or not probed.
function memberEdge(organisation: TopologyOrganisation, node: TopologyNode, words: TopologyWords): FlowEdgeSpec {
    const tone = words.tone(node.health);
    return {
        id: `holds:${nodeId(node.id)}`,
        source: organisationId(organisation.id),
        target: nodeId(node.id),
        data: tone === 'warn' || tone === 'bad' ? { tone } : tone === 'neutral' ? { reached: false } : {},
    };
}

// The gateway sends its audit records and waits for no answer, so a healthy audit edge is dashed.
function serviceEdge(service: Service, words: TopologyWords): FlowEdgeSpec {
    const edge = edgeTo(`to:${serviceId(service.key)}`, serviceId(service.key), service.health, words);
    return service.key.startsWith('audit') && !edge.data?.tone ? { ...edge, data: { reached: false } } : edge;
}

/**
 * The federation for the `columns` layout, read top to bottom: the callers in a row above the
 * gateway, the services it uses in a column on its left, the organisations it asks on its right and
 * each organisation's nodes beside it, each column headed by what it holds. Nothing is drawn the reports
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
    const asked = topology.organisations.flatMap((organisation): FlowNodeSpec[] => [
        {
            id: organisationId(organisation.id),
            type: 'status',
            label: `${words.organisation} ${organisation.name ?? organisation.id}, ${words.nodeCount(organisation.nodes.length)}`,
            data: {
                kind: words.organisation,
                title: organisation.name ?? organisation.id,
                line: organisation.nodes.length > 0 ? words.nodeCount(organisation.nodes.length) : words.noNode,
            } satisfies PartData,
            ...ORGANISATION,
            place: 'right',
        },
        ...organisation.nodes.map((node): FlowNodeSpec => {
            const line =
                node.health === 'reachable' && node.times ? words.time(node.times.p50Ms) : words.health(node.health);
            return {
                id: nodeId(node.id),
                type: 'status',
                label: `${words.node} ${node.id}, ${words.health(node.health)}${node.times ? `, ${words.time(node.times.p50Ms)}` : ''}`,
                data: { title: node.id, tone: words.tone(node.health), line } satisfies MemberData,
                ...MEMBER,
                place: 'outer',
                of: organisationId(organisation.id),
            };
        }),
    ]);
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
            ...topology.organisations.flatMap((organisation) =>
                organisation.nodes.map((node) => memberEdge(organisation, node, words)),
            ),
        ],
        headings: { left: words.usedBy, right: words.askedBy, outer: words.theirNodes },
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
            label: `${words.organisation} ${organisation.name ?? organisation.id}, ${words.nodeCount(organisation.nodes.length)}`,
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
