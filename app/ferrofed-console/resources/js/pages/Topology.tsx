// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    DefinitionList,
    PageHeader,
    Skeleton,
    ToggleGroup,
    ToggleGroupItem,
    buttonVariants,
    useFormat,
    type Definition,
} from '@ferrohealth/ui';
import {
    FlowCanvas,
    FlowDetailPanel,
    FlowLegend,
    FlowOutline,
    useElkLayout,
    type FlowEdgeSpec,
    type FlowGraph,
    type FlowNodeSpec,
} from '@ferrohealth/ui/flow';
import { Head, Link } from '@inertiajs/react';
import { ReactFlowProvider } from '@xyflow/react';
import { ListTreeIcon, WorkflowIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { topologyNodeTypes } from '@/components/TopologyParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { toneOf } from '@/lib/health';
import { millis } from '@/lib/queries';
import {
    GATEWAY,
    pickedOf,
    topologyGraph,
    topologyOutline,
    withCallers,
    type Picked,
    type TopologyWords,
} from '@/lib/topology';
import { issuerAnchor } from '@/lib/trust';
import type { FrameProps } from '@/types/global';
import type { Health, Part, Services, Topology as TopologyView, TopologyCaller } from '@/types/view';

/** The Topology's props (`handlers::topology::show`). */
type Props = { topology: Part<TopologyView>; services: Part<Services> };

/** The states a part of the graph can be in, in the order the legend lists them. */
const STATES: readonly Health[] = ['reachable', 'degraded', 'unreachable', 'notProbed', 'excluded'];

// An issuer by its host and path, short enough for a part of the graph; its full `iss` is in the inspector.
function issuerName(iss: string): string {
    try {
        const url = new URL(iss);
        return `${url.host}${url.pathname.replace(/\/$/, '')}`;
    } catch {
        return iss;
    }
}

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
        case 'caller': {
            const caller = picked.caller;
            kind = caller.contactPoint ? g.contactPoint : g.caller;
            title = issuerName(caller.iss);
            about = caller.contactPoint ? g.contactPointAbout : g.callerAbout[caller.role];
            href = `/trust#${issuerAnchor(caller.iss)}`;
            facts = [
                { id: 'issuer', label: g.issuer, value: <span className="font-mono break-all">{caller.iss}</span> },
                { id: 'tokens', label: g.tokens, value: t.trust.roles[caller.role] },
                {
                    id: 'queries',
                    label: g.queriesToday,
                    value: caller.queries === null ? g.notCounted : number(caller.queries),
                },
            ];
            break;
        }
        case 'gateway': {
            const nodes = topology.organisations.reduce((sum, organisation) => sum + organisation.nodes.length, 0);
            kind = g.gateway;
            title = topology.federation;
            about = g.gatewayAbout;
            href = '/self-description';
            facts = [
                { id: 'replica', label: g.replica, value: topology.replica },
                { id: 'times', label: g.gatewayTimes, value: times(topology.times) },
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

/**
 * The federation read top to bottom: the callers above the gateway, the services it uses on its
 * left and each organisation with its nodes on its right, as a graph or as a list in that order.
 */
export default function Topology({ topology, services }: Readonly<Props>) {
    const t = useConsoleMessages();
    const g = t.topology;
    const { number } = useFormat();
    const [picked, setPicked] = useState<string>(GATEWAY);
    const [view, setView] = useState<'graph' | 'list'>('graph');
    const read = topology.state === 'read' ? topology.value : null;
    const asked = services.state === 'read' ? services.value.services : [];
    const callers: TopologyCaller[] = read?.callers.state === 'read' ? read.callers.value : [];
    const words: TopologyWords = useMemo(
        () => ({
            gateway: g.gateway,
            service: g.service,
            organisation: g.organisation,
            node: g.node,
            noNode: g.noNode,
            usedBy: g.usedBy,
            askedBy: g.askedBy,
            replica: (replica) => fill(g.replicaValue, { replica }),
            serviceName: (key) => t.services.names[key] ?? key,
            callerKind: (caller) => (caller.contactPoint ? g.contactPoint : g.caller),
            callerName: (caller) => issuerName(caller.iss),
            callerLine: (caller) =>
                caller.queries === null
                    ? fill(g.callerUncounted, { role: t.trust.roles[caller.role] })
                    : fill(g.callerLine, { role: t.trust.roles[caller.role], count: number(caller.queries) }),
            health: (health) => t.health[health],
            tone: toneOf,
            time: (ms) => millis(ms, number),
        }),
        [g, t.services.names, t.trust.roles, t.health, number],
    );
    const graph: FlowGraph = useMemo(
        () => (read ? topologyGraph(read, asked, words) : { nodes: [] as FlowNodeSpec[], edges: [] as FlowEdgeSpec[] }),
        [read, asked, words],
    );
    const layout = useElkLayout(graph, 'hub');
    const drawn = useMemo(() => withCallers(layout, callers, words), [layout, callers, words]);
    const outline = useMemo(
        () => (read ? topologyOutline(read, callers, asked, words) : []),
        [read, callers, asked, words],
    );
    const shown = read ? pickedOf(read, callers, asked, picked) : null;
    return (
        <>
            <Head title={g.title} />
            <PageHeader title={g.title} description={read ? fill(g.line, { replica: read.replica }) : g.lineUnknown} />
            {topology.state === 'failed' ? (
                <FailureNote failure={topology.failure} />
            ) : (
                <div className="flex flex-col gap-4">
                    <div className="flex flex-wrap items-center gap-3">
                        <FlowLegend
                            label={g.legend}
                            entries={STATES.map((health) => ({ tone: toneOf(health), word: t.health[health] }))}
                        />
                        <ToggleGroup
                            aria-label={g.view}
                            variant="outline"
                            size="sm"
                            spacing={0}
                            className="ml-auto hidden sm:flex"
                            value={[view]}
                            onValueChange={(value: string[]) => setView(value[0] === 'list' ? 'list' : 'graph')}
                        >
                            <ToggleGroupItem value="graph">
                                <WorkflowIcon aria-hidden="true" />
                                {g.graph}
                            </ToggleGroupItem>
                            <ToggleGroupItem value="list">
                                <ListTreeIcon aria-hidden="true" />
                                {g.list}
                            </ToggleGroupItem>
                        </ToggleGroup>
                    </div>
                    <div className="flex flex-wrap items-stretch gap-4">
                        <div className="flex min-w-0 flex-[3_1_600px] flex-col">
                            {view === 'graph' ? (
                                <div className="hidden h-[40rem] overflow-hidden rounded-xl border bg-card shadow-xs sm:block">
                                    {layout.ready ? (
                                        <ReactFlowProvider>
                                            <FlowCanvas
                                                label={fill(g.label, { federation: topology.value.federation })}
                                                mode="read"
                                                nodes={drawn.nodes.map((node) =>
                                                    node.id === picked ? { ...node, selected: true } : node,
                                                )}
                                                edges={drawn.edges}
                                                nodeTypes={topologyNodeTypes}
                                                onSelect={(id) => setPicked(id ?? picked)}
                                            />
                                        </ReactFlowProvider>
                                    ) : (
                                        <Skeleton aria-label={g.laying} className="size-full" />
                                    )}
                                </div>
                            ) : null}
                            <div className={view === 'graph' ? 'sm:hidden' : undefined}>
                                <FlowOutline
                                    label={fill(g.label, { federation: topology.value.federation })}
                                    items={outline}
                                    selected={picked}
                                    onSelect={setPicked}
                                />
                            </div>
                        </div>
                        {shown ? (
                            <div className="flex min-w-0 flex-[1_1_280px] flex-col">
                                <Inspector picked={shown} topology={topology.value} />
                            </div>
                        ) : null}
                    </div>
                    {topology.value.callers.state === 'failed' ? (
                        <FailureNote failure={topology.value.callers.failure} />
                    ) : null}
                    {services.state === 'failed' ? <FailureNote failure={services.failure} /> : null}
                </div>
            )}
        </>
    );
}

Topology.layout = (): FrameProps => ({ crumbs: [{ nav: 'topology' }] });
