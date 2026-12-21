// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Tone } from '@ferrohealth/ui';
import type { FlowEdgeSpec, FlowGraph, FlowNodeSpec, OutlineItem } from '@ferrohealth/ui/flow';
import type { Edge, Node } from '@xyflow/react';

import type { Health, Service, Topology, TopologyCaller, TopologyNode, TopologyOrganisation } from '@/types/view';

/** The id of the gateway in the graph. */
export const GATEWAY = 'gateway';

// A part's id in the graph names its kind, so an organisation and a node of one name stay apart.
const callerId = (iss: string) => `caller:${iss}`;
const serviceId = (key: string) => `service:${key}`;
const organisationId = (id: string) => `organisation:${id}`;
const nodeId = (id: string) => `node:${id}`;

/** The handle on each side of the gateway an edge enters or leaves by. */
export const SIDE = { top: 'top', left: 'left', right: 'right' } as const;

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

// A column's heading and the space below it.
const HEADING = { height: 16, gap: 8 };

// The space between two callers, and between the callers and the gateway.
const CALLER_GAP = 24;
const CALLER_DROP = 68;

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
 * The gateway, the services it uses and the organisations it asks, for the `hub` layout: the
 * services on the left, the gateway in the centre and each organisation on the right with its nodes
 * in its card. The callers go above the gateway once this is laid out ({@link withCallers}).
 * Nothing is drawn the reports do not name.
 */
export function topologyGraph(topology: Topology, services: readonly Service[], words: TopologyWords): FlowGraph {
    const gateway: FlowNodeSpec = {
        id: GATEWAY,
        type: 'hub',
        label: `${words.gateway} ${topology.federation}`,
        data: {
            kind: words.gateway,
            title: topology.federation,
            line: topology.times
                ? `${words.time(topology.times.p50Ms)} / ${words.time(topology.times.p95Ms)}`
                : words.replica(topology.replica),
        } satisfies PartData,
        ...PART,
        partition: 1,
    };
    const used = services.map((service): FlowNodeSpec => ({
        id: serviceId(service.key),
        type: 'service',
        label: `${words.service} ${words.serviceName(service.key)}, ${words.health(service.health)}`,
        data: {
            kind: words.service,
            title: words.serviceName(service.key),
            tone: words.tone(service.health),
            state: words.health(service.health),
        } satisfies PartData,
        ...PART,
        partition: 0,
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
        partition: 2,
    }));
    return {
        nodes: [gateway, ...used, ...asked],
        edges: [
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
    };
}

// The words above a column of the graph, at the left of its first part; none over an empty column.
function heading(nodes: readonly Node[], type: string, text: string): Node[] {
    const column = nodes.filter((node) => node.type === type);
    const first = column.toSorted((a, b) => a.position.y - b.position.y)[0];
    if (first === undefined) return [];
    return [
        {
            id: `heading:${type}`,
            type: 'heading',
            data: { text },
            position: { x: first.position.x, y: first.position.y - HEADING.height - HEADING.gap },
            width: first.width ?? PART.width,
            height: HEADING.height,
            selectable: false,
            focusable: false,
            draggable: false,
        },
    ];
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
 * The laid-out graph read top to bottom: the gateway and each column lifted level, the callers
 * in a row above everything, centred on the gateway, with an edge from each down into its top. The
 * columns move down to make room for the callers. Each edge of the gateway leaves by the side its
 * part lies on, and each column is headed by what it holds.
 */
export function withCallers(
    laid: { nodes: readonly Node[]; edges: readonly Edge[] },
    callers: readonly TopologyCaller[],
    words: TopologyWords,
): { nodes: Node[]; edges: Edge[] } {
    const top = Math.min(...laid.nodes.map((node) => node.position.y));
    // How far each column rises so its first part stands level with the top of the graph.
    const lift = new Map<string | undefined, number>();
    for (const node of laid.nodes) {
        lift.set(node.type, Math.min(lift.get(node.type) ?? Infinity, node.position.y - top));
    }
    const drop = callers.length > 0 ? CALLER.height + CALLER_DROP : 0;
    const body = laid.nodes.map((node) => ({
        ...node,
        position: { x: node.position.x, y: node.position.y - (lift.get(node.type) ?? 0) + drop },
    }));
    const services = new Set(body.filter((node) => node.type === 'service').map((node) => node.id));
    const edges = laid.edges.map((edge) => ({
        ...edge,
        sourceHandle: services.has(edge.target) ? SIDE.left : SIDE.right,
    }));
    const headed = [
        ...heading(body, 'service', words.usedBy),
        ...heading(body, 'organisation', words.askedBy),
        ...body,
    ];
    const gateway = laid.nodes.find((node) => node.id === GATEWAY);
    if (gateway === undefined || callers.length === 0) return { nodes: headed, edges };
    const ordered = rowOrder(callers);
    const step = CALLER.width + CALLER_GAP;
    const middle = ordered.findIndex((caller) => caller.contactPoint);
    const centre = gateway.position.x + (gateway.width ?? PART.width) / 2;
    const left =
        middle < 0 ? centre - (ordered.length * step - CALLER_GAP) / 2 : centre - middle * step - CALLER.width / 2;
    const placed = ordered.map((caller, index): Node => ({
        id: callerId(caller.iss),
        type: 'caller',
        ariaLabel: `${words.callerKind(caller)} ${words.callerName(caller)}`,
        data: {
            kind: words.callerKind(caller),
            title: words.callerName(caller),
            line: words.callerLine(caller),
        } satisfies PartData,
        position: { x: left + index * step, y: top },
        width: CALLER.width,
        height: CALLER.height,
    }));
    const down = callers.map((caller): Edge => ({
        id: `from:${callerId(caller.iss)}`,
        source: callerId(caller.iss),
        target: GATEWAY,
        targetHandle: SIDE.top,
        type: 'state',
        data: {},
    }));
    return { nodes: [...placed, ...headed], edges: [...down, ...edges] };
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
