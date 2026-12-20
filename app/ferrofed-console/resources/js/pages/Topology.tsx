// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { DefinitionList, PageHeader, buttonVariants, useFormat, type Definition } from '@ferrohealth/ui';
import {
    FlowDetailPanel,
    FlowLegend,
    FlowView,
    useElkLayout,
    type FlowEdgeSpec,
    type FlowGraph,
    type FlowNodeSpec,
} from '@ferrohealth/ui/flow';
import { Head, Link } from '@inertiajs/react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { toneOf } from '@/lib/health';
import { millis } from '@/lib/queries';
import { pickedOf, topologyGraph, GATEWAY, type Picked } from '@/lib/topology';
import type { FrameProps } from '@/types/global';
import type { Health, Part, Services, Topology as TopologyView } from '@/types/view';

/** The Topology's props (`handlers::topology::show`). */
type Props = { topology: Part<TopologyView>; services: Part<Services> };

/** The states a part of the graph can be in, in the order the legend lists them. */
const STATES: readonly Health[] = ['reachable', 'degraded', 'unreachable', 'notProbed', 'excluded'];

/** The facts and the page of the picked part of the graph. */
function Inspector({ picked, topology }: Readonly<{ picked: Picked; topology: TopologyView }>) {
    const t = useConsoleMessages();
    const g = t.topology;
    const { number, moment } = useFormat();
    const times = (value: { p50Ms: number; p95Ms: number } | null) =>
        value ? `${millis(value.p50Ms, number)} / ${millis(value.p95Ms, number)}` : g.notTimed;
    const state = (health: Health): Definition => ({
        id: 'state',
        label: g.state,
        value: <HealthBadge health={health} />,
    });
    let kind: string;
    let title: string;
    let about: string;
    let href: string;
    let facts: Definition[];
    switch (picked.kind) {
        case 'gateway': {
            const nodes = topology.organisations.reduce((sum, organisation) => sum + organisation.nodes.length, 0);
            kind = g.gateway;
            title = topology.federation;
            about = g.gatewayAbout;
            href = '/self-description';
            facts = [
                { id: 'replica', label: g.replica, value: topology.replica },
                { id: 'organisations', label: g.organisations, value: number(topology.organisations.length) },
                { id: 'nodes', label: g.nodes, value: number(nodes) },
            ];
            break;
        }
        case 'service': {
            const service = picked.service;
            kind = g.service;
            title = t.services.names[service.key] ?? service.key;
            about = t.services.purposes[service.key] ?? '';
            href = `/services/${service.key}`;
            facts = [
                state(service.health),
                ...(service.fault
                    ? [
                          {
                              id: 'fault',
                              label: t.services.fault,
                              value: t.services.faults[service.fault] ?? service.fault,
                          },
                      ]
                    : []),
            ];
            break;
        }
        case 'organisation': {
            const organisation = picked.organisation;
            kind = g.organisation;
            title = organisation.name ?? organisation.id;
            about = fill(g.organisationAbout, { count: number(organisation.nodes.length) });
            href = `/organisations/${organisation.id}`;
            facts = [
                state(organisation.health),
                { id: 'nodes', label: g.nodes, value: number(organisation.nodes.length) },
                { id: 'times', label: g.times, value: times(organisation.times) },
            ];
            break;
        }
        case 'node': {
            const node = picked.node;
            kind = g.node;
            title = node.id;
            about = fill(g.nodeAbout, { organisation: picked.organisation.name ?? picked.organisation.id });
            href = `/nodes/${node.id}`;
            facts = [
                state(node.health),
                { id: 'times', label: g.times, value: times(node.times) },
                {
                    id: 'last',
                    label: g.lastAnswer,
                    value: node.lastAnswer
                        ? fill(g.lastAnswerValue, {
                              time: moment(node.lastAnswer.at),
                              ms: millis(node.lastAnswer.latencyMs, number),
                          })
                        : g.never,
                },
            ];
            break;
        }
    }
    return (
        <FlowDetailPanel kind={kind} title={title}>
            {about ? <p className="text-sm text-muted-foreground">{about}</p> : null}
            <DefinitionList
                items={[
                    ...facts,
                    { id: 'seen', label: g.seenBy, value: fill(g.replicaValue, { replica: topology.replica }) },
                ]}
            />
            <Link href={href} className={buttonVariants({ variant: 'outline', className: 'self-start' })}>
                {g.open}
            </Link>
        </FlowDetailPanel>
    );
}

/** The federation as a graph: the gateway, the services it asks, and each organisation with its nodes. */
export default function Topology({ topology, services }: Readonly<Props>) {
    const t = useConsoleMessages();
    const g = t.topology;
    const { number } = useFormat();
    const [picked, setPicked] = useState<string>(GATEWAY);
    const read = topology.state === 'read' ? topology.value : null;
    const asked = services.state === 'read' ? services.value.services : [];
    const graph: FlowGraph = useMemo(
        () =>
            read
                ? topologyGraph(read, asked, {
                      gateway: g.gateway,
                      service: g.service,
                      organisation: g.organisation,
                      node: g.node,
                      replica: (replica) => fill(g.replicaValue, { replica }),
                      serviceName: (key) => t.services.names[key] ?? key,
                      health: (health) => t.health[health],
                      tone: toneOf,
                      time: (ms) => millis(ms, number),
                  })
                : { nodes: [] as FlowNodeSpec[], edges: [] as FlowEdgeSpec[] },
        [read, asked, g, t.services.names, t.health, number],
    );
    const layout = useElkLayout(graph, 'hub');
    const shown = read ? pickedOf(read, asked, picked) : null;
    return (
        <>
            <Head title={g.title} />
            <PageHeader title={g.title} description={read ? fill(g.line, { replica: read.replica }) : g.lineUnknown} />
            {topology.state === 'failed' ? (
                <FailureNote failure={topology.failure} />
            ) : (
                <div className="flex flex-col gap-4">
                    <FlowView
                        label={fill(g.label, { federation: topology.value.federation })}
                        mode="read"
                        ready={layout.ready}
                        nodes={layout.nodes.map((node) => (node.id === picked ? { ...node, selected: true } : node))}
                        edges={layout.edges}
                        selected={picked}
                        onSelect={(id) => setPicked(id ?? picked)}
                        onNodesChange={(changes) => {
                            // The nodes are the page's own, so a click reaches the page as a change to select.
                            const chosen = changes
                                .toArray()
                                .find((change) => change.type === 'select' && change.selected);
                            if (chosen && chosen.type === 'select') setPicked(chosen.id);
                        }}
                        legend={
                            <FlowLegend
                                label={g.legend}
                                entries={STATES.map((health) => ({ tone: toneOf(health), word: t.health[health] }))}
                            />
                        }
                        detail={shown ? <Inspector picked={shown} topology={topology.value} /> : undefined}
                    />
                    {services.state === 'failed' ? <FailureNote failure={services.failure} /> : null}
                </div>
            )}
        </>
    );
}

Topology.layout = (): FrameProps => ({ crumbs: [{ nav: 'topology' }] });
