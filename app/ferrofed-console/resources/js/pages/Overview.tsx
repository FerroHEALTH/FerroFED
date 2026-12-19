// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    buttonVariants,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    ChartCard,
    DataTable,
    DefinitionList,
    EmptyState,
    NeedsAttention,
    PageHeader,
    StatCards,
    StatusBadge,
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    useFormat,
    type AttentionItem,
    type Stat,
} from '@ferrohealth/ui';
import { Head, Link } from '@inertiajs/react';
import { NetworkIcon } from 'lucide-react';

import { FailureNote } from '@/components/FailureNote';
import { useQueryColumns } from '@/components/QueryCells';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { toneOf } from '@/lib/health';
import { millis, percent, unanswered } from '@/lib/queries';
import type { FrameProps } from '@/types/global';
import type { Deployment, Federation, FederationNode, Part, QueryFigures } from '@/types/view';

/** One open integrity incident (`views::overview::Incident`). */
type Incident = { kind: string; at: string; members: string[] };

/** The Overview's props (`views::overview::Overview`). */
type Props = {
    overview: {
        federation: Part<Federation>;
        incidents: Part<{ open: Incident[] }>;
        deployment: Part<Deployment>;
        storedQueries: Part<number>;
        queries: Part<QueryFigures>;
    };
};

/** A node's answer times as `p50 / p95 ms`, `p50 ms` while the gateway has no p95, or a dash when it measured none. */
function answerTimes(node: FederationNode, number: (value: number) => string): string {
    const timed = node.endpoints.filter((endpoint) => endpoint.latencyMsP50 !== null);
    const fastest = timed.sort((a, b) => (a.latencyMsP50 ?? 0) - (b.latencyMsP50 ?? 0))[0];
    if (!fastest || fastest.latencyMsP50 === null) return '–';
    if (fastest.latencyMsP95 === null) return `${number(fastest.latencyMsP50)} ms`;
    return `${number(fastest.latencyMsP50)} / ${number(fastest.latencyMsP95)} ms`;
}

/** The federation as the replica sees it: what needs attention, the figures, the network and the gateway. */
export default function Overview({ overview }: Readonly<Props>) {
    const t = useConsoleMessages();
    const o = t.overview;
    const { number, moment, time } = useFormat();
    const recentColumns = useQueryColumns(false);
    const figures = overview.queries.state === 'read' ? overview.queries.value : null;
    const summary = figures?.summary ?? null;
    const federation = overview.federation.state === 'read' ? overview.federation.value : null;
    const incidents = overview.incidents.state === 'read' ? overview.incidents.value.open : null;
    const nodes = federation?.organisations.flatMap((organisation) => organisation.nodes) ?? [];
    const count = (health: FederationNode['health']) => nodes.filter((node) => node.health === health).length;
    const replica =
        federation?.replica ?? (overview.deployment.state === 'read' ? overview.deployment.value.replica : null);

    const attention: AttentionItem[] = nodes
        .filter((node) => node.health === 'unreachable' || node.health === 'degraded')
        .map((node) => ({
            id: `node-${node.id}`,
            title: fill(o.node, { node: node.id }),
            meta: node.systemId ?? undefined,
            tone: toneOf(node.health),
            state: t.health[node.health],
            href: '#network',
        }))
        .concat(
            (incidents ?? []).map((incident) => ({
                id: `incident-${incident.kind}-${incident.at}`,
                title: t.incidents[incident.kind] ?? incident.kind,
                meta: `${incident.members.join(', ')} · ${moment(incident.at)}`,
                tone: 'warn' as const,
                state: o.incident,
                href: '#incidents',
            })),
        );

    const stats: Stat[] = [
        {
            id: 'nodes',
            label: o.nodesReachable,
            value: federation ? fill(o.nodesOf, { reachable: count('reachable'), total: nodes.length }) : '–',
            line: federation
                ? fill(o.nodesLine, { unreachable: count('unreachable'), excluded: count('excluded') })
                : undefined,
        },
        {
            id: 'queries',
            label: o.queriesToday,
            value: summary ? number(summary.queries) : '–',
            line: o.queriesTodayLine,
        },
        {
            id: 'median',
            label: o.medianAnswer,
            value: summary?.medianMs == null ? '–' : millis(summary.medianMs, number),
            line: summary?.p95Ms == null ? undefined : fill(o.medianLine, { p95: millis(summary.p95Ms, number) }),
        },
        {
            id: 'complete',
            label: o.completeAnswers,
            value: summary ? percent(summary.results.complete, summary.queries) : '–',
            line: summary
                ? fill(o.completeLine, { partial: number(summary.results.partial), other: number(unanswered(summary)) })
                : undefined,
        },
    ];

    return (
        <>
            <Head title={o.title} />
            <PageHeader
                title={o.title}
                description={replica ? fill(o.line, { replica }) : o.lineUnknown}
                primary={
                    <Link href="/queries/run" className={buttonVariants()}>
                        {o.runQuery}
                    </Link>
                }
            />
            <div className="flex flex-col gap-4">
                {overview.federation.state === 'failed' ? (
                    <FailureNote failure={overview.federation.failure} />
                ) : (
                    <NeedsAttention title={o.attention} items={attention} />
                )}
                <StatCards stats={stats} />
                {overview.incidents.state === 'failed' ? <FailureNote failure={overview.incidents.failure} /> : null}
                {overview.queries.state === 'failed' ? <FailureNote failure={overview.queries.failure} /> : null}
                {incidents && incidents.length > 0 ? (
                    <Card id="incidents">
                        <CardHeader>
                            <CardTitle>{o.incidentsOpen}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <ul className="flex flex-col gap-2">
                                {incidents.map((incident) => (
                                    <li
                                        key={`${incident.kind}-${incident.at}`}
                                        className="flex flex-wrap items-center gap-2"
                                    >
                                        <StatusBadge tone="warn">
                                            {t.incidents[incident.kind] ?? incident.kind}
                                        </StatusBadge>
                                        <span className="text-sm">{incident.members.join(', ')}</span>
                                        <span className="text-sm text-muted-foreground">{moment(incident.at)}</span>
                                    </li>
                                ))}
                            </ul>
                        </CardContent>
                    </Card>
                ) : null}
                <div className="grid gap-4 lg:grid-cols-3">
                    <Card id="network" className="lg:col-span-2">
                        <CardHeader>
                            <CardTitle>{o.network}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            {federation === null ? null : federation.organisations.length === 0 ? (
                                <EmptyState
                                    icon={<NetworkIcon aria-hidden="true" />}
                                    title={o.noOrganisations}
                                    description={o.noOrganisationsLine}
                                />
                            ) : (
                                <Table>
                                    <TableCaption className="sr-only">{o.networkCaption}</TableCaption>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead className="hidden sm:table-cell">{o.organisation}</TableHead>
                                            <TableHead>{o.nodes}</TableHead>
                                            <TableHead>{o.state}</TableHead>
                                            <TableHead className="hidden text-right sm:table-cell">
                                                {o.answer}
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {federation.organisations.flatMap((organisation) =>
                                            organisation.nodes.map((node, index) => (
                                                <TableRow key={`${organisation.id}-${node.id}`}>
                                                    <TableCell className="hidden font-medium sm:table-cell">
                                                        {index === 0 ? organisation.id : ''}
                                                    </TableCell>
                                                    <TableCell>
                                                        <span className="flex flex-col">
                                                            <span>{node.id}</span>
                                                            <span className="text-xs text-muted-foreground sm:hidden">
                                                                {organisation.id}
                                                            </span>
                                                            {node.systemId ? (
                                                                <span className="text-xs text-muted-foreground">
                                                                    {node.systemId}
                                                                </span>
                                                            ) : null}
                                                        </span>
                                                    </TableCell>
                                                    <TableCell className="whitespace-nowrap">
                                                        <StatusBadge tone={toneOf(node.health)}>
                                                            {t.health[node.health]}
                                                        </StatusBadge>
                                                    </TableCell>
                                                    <TableCell className="hidden text-right tabular-nums sm:table-cell">
                                                        {answerTimes(node, number)}
                                                    </TableCell>
                                                </TableRow>
                                            )),
                                        )}
                                    </TableBody>
                                </Table>
                            )}
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader>
                            <CardTitle>{o.running}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            {overview.deployment.state === 'failed' ? (
                                <FailureNote failure={overview.deployment.failure} />
                            ) : (
                                <DefinitionList
                                    items={[
                                        { id: 'version', label: o.version, value: overview.deployment.value.version },
                                        { id: 'replica', label: o.replica, value: overview.deployment.value.replica },
                                        {
                                            id: 'profile',
                                            label: o.profile,
                                            value: overview.deployment.value.production ? o.production : o.development,
                                        },
                                        {
                                            id: 'stored',
                                            label: o.storedQueries,
                                            value:
                                                overview.storedQueries.state === 'read'
                                                    ? fill(o.storedCount, {
                                                          count: number(overview.storedQueries.value),
                                                      })
                                                    : '–',
                                        },
                                    ]}
                                />
                            )}
                        </CardContent>
                    </Card>
                </div>
                {figures ? (
                    <div className="grid gap-4 lg:grid-cols-3">
                        <div className="lg:col-span-1">
                            <ChartCard
                                title={o.perHour}
                                data={figures.summary.hourly}
                                xKey="hour"
                                series={[{ key: 'queries', label: o.queries }]}
                                summary={fill(o.perHourSummary, {
                                    count: number(figures.summary.queries),
                                    peak: number(Math.max(0, ...figures.summary.hourly.map((hour) => hour.queries))),
                                })}
                                formatX={(hour) => time(hour).replace(/(\d{1,2}:\d{2}):\d{2}/, '$1')}
                            />
                        </div>
                        <Card className="lg:col-span-2">
                            <CardHeader className="flex flex-row items-center justify-between">
                                <CardTitle>{o.recent}</CardTitle>
                                <Link href="/queries" className={buttonVariants({ variant: 'outline', size: 'sm' })}>
                                    {o.viewAll}
                                </Link>
                            </CardHeader>
                            <CardContent>
                                <DataTable
                                    caption={o.recentCaption}
                                    columns={recentColumns}
                                    rows={figures.recent}
                                    rowId={(row) => row.id}
                                    page={{ index: 0, size: 25, total: figures.recent.length }}
                                    sorting={[]}
                                    onSortingChange={() => undefined}
                                    onPageChange={() => undefined}
                                    empty={
                                        <p className="py-6 text-center text-sm text-muted-foreground">{o.noQueries}</p>
                                    }
                                />
                            </CardContent>
                        </Card>
                    </div>
                ) : null}
                {federation && federation.services.length > 0 ? (
                    <Card>
                        <CardHeader>
                            <CardTitle>{o.services}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <DefinitionList
                                items={federation.services.map((service) => ({
                                    id: service.key,
                                    label: o.services_[service.key] ?? service.key,
                                    value: (
                                        <span className="flex flex-wrap items-center gap-2">
                                            <StatusBadge tone={toneOf(service.health)}>
                                                {t.health[service.health]}
                                            </StatusBadge>
                                            {service.fault ? (
                                                <span className="text-xs text-muted-foreground">{service.fault}</span>
                                            ) : null}
                                        </span>
                                    ),
                                }))}
                            />
                        </CardContent>
                    </Card>
                ) : null}
            </div>
        </>
    );
}

Overview.layout = (): FrameProps => ({ crumbs: [{ nav: 'dashboard' }] });
