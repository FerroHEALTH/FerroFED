// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Button,
    buttonVariants,
    DataTable,
    DataTableFacet,
    Input,
    PageHeader,
    StatusBadge,
    useFormat,
} from '@ferrohealth/ui';
import { Head, Link, router } from '@inertiajs/react';
import { HistoryIcon, XIcon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useQueryColumns } from '@/components/QueryCells';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { percent, resultTone, unanswered } from '@/lib/queries';
import type { FrameProps } from '@/types/global';
import { queryResults, type Part, type QueryResult, type QueryRow, type QuerySummary } from '@/types/view';

/** The log's filters (`handlers::queries::Filters`). */
type Filters = { result: QueryResult | null; search: string | null; node: string | null; page: number };

/** One page of the log (`views::queries::Log`). */
type Log = { rows: QueryRow[]; total: number; summary: QuerySummary; replica: string | null };

/** The log's figures of the last day, as one line of badges. */
function Figures({ summary }: Readonly<{ summary: QuerySummary }>) {
    const t = useConsoleMessages();
    const q = t.queries;
    const { number } = useFormat();
    // A day without a query has no share of anything.
    const shares: [QueryResult, number][] =
        summary.queries === 0
            ? []
            : [
                  ['complete', summary.results.complete],
                  ['partial', summary.results.partial],
                  ['failed', unanswered(summary)],
              ];
    return (
        <div className="flex flex-wrap items-center gap-2 text-sm">
            <span className="font-medium">{fill(q.today, { count: number(summary.queries) })}</span>
            {shares.map(([result, count]) => (
                <StatusBadge key={result} tone={resultTone(result)}>
                    {fill(q.shares[result] ?? '', { percent: percent(count, summary.queries) })}
                </StatusBadge>
            ))}
        </div>
    );
}

/** The query log: every federated query this replica answered in the last day, newest first. */
export default function QueriesIndex({ log, filters }: Readonly<{ log: Part<Log>; filters: Filters }>) {
    const t = useConsoleMessages();
    const q = t.queries;
    const { number } = useFormat();
    const columns = useQueryColumns();
    const [text, setText] = useState(filters.search ?? '');

    const visit = (next: Partial<Filters>) => {
        const wanted = { ...filters, ...next };
        router.get(
            '/queries',
            {
                ...(wanted.result ? { result: wanted.result } : {}),
                ...(wanted.search ? { search: wanted.search } : {}),
                ...(wanted.node ? { node: wanted.node } : {}),
                ...(wanted.page > 1 ? { page: String(wanted.page) } : {}),
            },
            { preserveState: true },
        );
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        visit({ search: text.trim() || null, page: 1 });
    };
    const filtered = filters.result !== null || filters.search !== null || filters.node !== null;
    const replica = log.state === 'read' ? log.value.replica : null;

    return (
        <>
            <Head title={q.logTitle} />
            <PageHeader
                title={q.logTitle}
                description={replica ? fill(q.logLineReplica, { replica }) : q.logLine}
                primary={
                    <Link href="/queries/run" className={buttonVariants()}>
                        {t.overview.runQuery}
                    </Link>
                }
            >
                {log.state === 'read' ? <Figures summary={log.value.summary} /> : null}
            </PageHeader>
            {log.state === 'failed' ? (
                <FailureNote failure={log.failure} />
            ) : (
                <DataTable
                    caption={fill(q.caption, { count: number(log.value.total) })}
                    columns={columns}
                    rows={log.value.rows}
                    rowId={(row) => row.id}
                    page={{ index: filters.page - 1, size: 25, total: log.value.total }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={({ index }) => visit({ page: index + 1 })}
                    rowActions={(row) => [{ id: 'open', label: q.open, href: `/queries/${row.id}` }]}
                    empty={
                        <div className="flex flex-col items-center gap-2 py-8 text-center">
                            <HistoryIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                            <p className="font-medium">{filtered ? q.noneFound : q.empty}</p>
                            {filtered ? null : <p className="text-sm text-muted-foreground">{q.emptyLine}</p>}
                        </div>
                    }
                    filters={
                        <div className="flex flex-wrap items-center gap-2">
                            <form onSubmit={submit} className="flex items-center gap-2" role="search">
                                <Input
                                    aria-label={q.search}
                                    placeholder={q.search}
                                    value={text}
                                    onChange={(event) => setText(event.target.value)}
                                    className="w-72"
                                    autoComplete="off"
                                />
                                <Button type="submit" variant="outline" size="sm">
                                    {q.apply}
                                </Button>
                            </form>
                            <DataTableFacet
                                title={q.result}
                                options={queryResults.map((result) => ({
                                    value: result,
                                    label: t.results[result],
                                    count: log.value.summary.results[result],
                                }))}
                                selected={filters.result ? [filters.result] : []}
                                onChange={(selected) =>
                                    visit({ result: (selected.at(-1) as QueryResult | undefined) ?? null, page: 1 })
                                }
                                clearLabel={q.clear}
                            />
                            {filters.node ? (
                                <Button
                                    variant="secondary"
                                    size="sm"
                                    title={q.removeNodeFilter}
                                    onClick={() => visit({ node: null, page: 1 })}
                                >
                                    {fill(q.nodeFilter, { node: filters.node })}
                                    <XIcon aria-hidden="true" />
                                </Button>
                            ) : null}
                        </div>
                    }
                />
            )}
        </>
    );
}

QueriesIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'queryLog' }] });
