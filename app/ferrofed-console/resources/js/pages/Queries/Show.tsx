// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    buttonVariants,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    ChartCard,
    EmptyState,
    JsonBlock,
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
    type Stat,
} from '@ferrohealth/ui';
import { Head, Link, setLayoutProps } from '@inertiajs/react';
import { NetworkIcon } from 'lucide-react';

import { FailureNote } from '@/components/FailureNote';
import { ResultBadge } from '@/components/QueryCells';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis, statusTone } from '@/lib/queries';
import type { NodePart, Part, QueryRow } from '@/types/view';

/** One query's record (`views::queries::Detail`). */
type Detail = {
    query: QueryRow;
    status: number;
    code: string | null;
    parameters: number;
    budgetMs: number;
    nodes: NodePart[];
    replica: string;
};

/** The members of one query and how each answered. */
export function NodeTable({ nodes }: Readonly<{ nodes: NodePart[] }>) {
    const t = useConsoleMessages();
    const q = t.queries;
    const { number } = useFormat();
    return (
        <Table>
            <TableCaption className="sr-only">{q.byNodeCaption}</TableCaption>
            <TableHeader>
                <TableRow>
                    <TableHead className="hidden sm:table-cell">{q.organisation}</TableHead>
                    <TableHead>{q.node}</TableHead>
                    <TableHead>{q.outcome}</TableHead>
                    <TableHead className="text-right">{q.rows}</TableHead>
                    <TableHead className="text-right">{q.took}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {nodes.map((node) => (
                    <TableRow key={node.endpoint}>
                        <TableCell className="hidden sm:table-cell">{node.organisation ?? '–'}</TableCell>
                        <TableCell>
                            <span className="flex flex-col">
                                <span>{node.node ?? node.endpoint}</span>
                                <span className="text-xs text-muted-foreground">{node.endpoint}</span>
                            </span>
                        </TableCell>
                        <TableCell oneLine>
                            <StatusBadge tone={statusTone(node.status)}>
                                {t.endpointStatus[node.status] ?? node.status}
                            </StatusBadge>
                        </TableCell>
                        <TableCell oneLine className="text-right tabular-nums">
                            {node.rows === null ? '–' : number(node.rows)}
                        </TableCell>
                        <TableCell oneLine className="text-right tabular-nums">
                            {node.latencyMs === null ? '–' : millis(node.latencyMs, number)}
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** One query's record: who asked, which nodes answered and how fast. */
export default function QueriesShow({ id, detail }: Readonly<{ id: string; detail: Part<Detail> }>) {
    const t = useConsoleMessages();
    const q = t.queries;
    const { number, moment } = useFormat();
    setLayoutProps({ crumbs: [{ nav: 'queryLog', href: '/queries' }, { title: id }] });

    if (detail.state === 'failed') {
        return (
            <>
                <Head title={id} />
                <PageHeader title={id} />
                <FailureNote failure={detail.failure} />
            </>
        );
    }
    const record = detail.value;
    const query = record.query;
    const name = query.stored ? `${query.stored.name} v${query.stored.version}` : q.adHoc;
    const timed = record.nodes.filter((node) => node.latencyMs !== null);
    const slowest = Math.max(0, ...timed.map((node) => node.latencyMs ?? 0));
    const stats: Stat[] = [
        {
            id: 'nodes',
            label: q.nodesAnswered,
            value: fill(q.nodesAnsweredValue, { answered: query.answered, total: query.inScope }),
        },
        { id: 'rows', label: q.rowsAnswered, value: number(query.rows), line: q.rowsLine },
        {
            id: 'time',
            label: q.took,
            value: millis(query.durationMs, number),
            line: fill(q.tookLine, { budget: millis(record.budgetMs, number) }),
        },
        {
            id: 'status',
            label: q.status,
            value: String(record.status),
            line: record.code ? fill(q.statusLine, { code: record.code }) : q.statusOk,
        },
    ];
    const runAgain = query.stored
        ? `/queries/run?${new URLSearchParams({ name: query.stored.name, version: query.stored.version }).toString()}`
        : '/queries/run';

    return (
        <>
            <Head title={id} />
            <PageHeader
                title={id}
                description={fill(q.detailLine, {
                    query: name,
                    caller: query.client ?? q.unknownClient,
                    purpose: query.purposes.join(', ') || '–',
                    time: moment(query.at),
                })}
                primary={
                    <Link href={runAgain} className={buttonVariants()}>
                        {q.runAgain}
                    </Link>
                }
            >
                <ResultBadge result={query.result} />
            </PageHeader>
            <div className="flex flex-col gap-4">
                <StatCards stats={stats} />
                {timed.length > 0 ? (
                    <ChartCard
                        title={q.timing}
                        kind="stacked-bars"
                        data={timed.map((node) => ({ node: node.node ?? node.endpoint, ms: node.latencyMs ?? 0 }))}
                        xKey="node"
                        series={[{ key: 'ms', label: q.took }]}
                        summary={fill(q.timingSummary, {
                            slowest: millis(slowest, number),
                            budget: millis(record.budgetMs, number),
                        })}
                    />
                ) : null}
                <Card>
                    <CardHeader>
                        <CardTitle>{q.byNode}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        {record.nodes.length === 0 ? (
                            <EmptyState
                                icon={<NetworkIcon aria-hidden="true" />}
                                title={q.noNodes}
                                description={q.noNodesLine}
                            />
                        ) : (
                            <NodeTable nodes={record.nodes} />
                        )}
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>{q.aql}</CardTitle>
                    </CardHeader>
                    <CardContent className="flex flex-col gap-2">
                        {query.aql ? (
                            <JsonBlock label={q.aql} text={query.aql} />
                        ) : (
                            <p className="text-sm text-muted-foreground">{q.aqlNotKept}</p>
                        )}
                        <p className="text-sm text-muted-foreground">
                            {fill(q.parameters, { count: number(record.parameters) })}
                        </p>
                    </CardContent>
                </Card>
            </div>
        </>
    );
}
