// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { AppLink, StatusBadge, useFormat, type DataTableColumn } from '@ferrohealth/ui';

import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis, resultTone } from '@/lib/queries';
import type { QueryResult, QueryRow } from '@/types/view';
/** A query by its stored name and version, or by the AQL the gateway kept; on a phone on one line. */
export function QueryName({ row }: Readonly<{ row: QueryRow }>) {
    const q = useConsoleMessages().queries;
    if (row.stored) {
        return (
            <span className="sm:inline-flex sm:flex-col">
                <span className="font-mono text-sm wrap-anywhere">{row.stored.name}</span>{' '}
                <span className="text-xs text-muted-foreground">v{row.stored.version}</span>
            </span>
        );
    }
    if (row.aql) {
        return (
            <span className="inline-block max-w-48 truncate align-bottom font-mono text-xs sm:max-w-xs" title={row.aql}>
                {row.aql}
            </span>
        );
    }
    return <span className="text-sm text-muted-foreground">{q.notKept}</span>;
}

/** How a query ended, as a badge. */
export function ResultBadge({ result }: Readonly<{ result: QueryResult }>) {
    const t = useConsoleMessages();
    return <StatusBadge tone={resultTone(result)}>{t.results[result]}</StatusBadge>;
}

/** When a query arrived, as the link to its record. */
function QueryTime({ row }: Readonly<{ row: QueryRow }>) {
    const { moment } = useFormat();
    return (
        <AppLink href={`/queries/${row.id}`} className="whitespace-nowrap underline">
            {moment(row.at)}
        </AppLink>
    );
}

/** Who asked, or that the gateway did not record it. */
function Caller({ row }: Readonly<{ row: QueryRow }>) {
    const q = useConsoleMessages().queries;
    return <span className="wrap-anywhere">{row.client ?? q.unknownClient}</span>;
}

/** How many of the nodes in scope answered. */
function answeredOf(row: QueryRow, template: string): string {
    return row.inScope === 0 ? '–' : fill(template, { answered: row.answered, total: row.inScope });
}

/** The result column every list of queries ends with. */
function useResultColumn(): DataTableColumn<QueryRow> {
    const q = useConsoleMessages().queries;
    return {
        id: 'result',
        header: q.result,
        enableSorting: false,
        meta: { oneLine: true },
        cell: ({ row }) => <ResultBadge result={row.original.result} />,
    };
}

/**
 * The query log's columns. A phone writes the query, the caller and the nodes that answered under
 * the time, and leaves the purpose and the duration to the query's page.
 */
export function useQueryColumns(): DataTableColumn<QueryRow>[] {
    const q = useConsoleMessages().queries;
    const { number } = useFormat();
    return [
        {
            id: 'time',
            header: q.time,
            enableSorting: false,
            meta: { oneLine: true },
            cell: ({ row }) => <QueryTime row={row.original} />,
        },
        {
            id: 'query',
            header: q.query,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <QueryName row={row.original} />,
        },
        {
            id: 'caller',
            header: q.caller,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <Caller row={row.original} />,
        },
        {
            id: 'purpose',
            header: q.purpose,
            enableSorting: false,
            meta: { phone: 'hide' },
            cell: ({ row }) => row.original.purposes.join(', ') || '–',
        },
        {
            id: 'answered',
            header: q.answered,
            enableSorting: false,
            meta: { oneLine: true, phone: 'under' },
            cell: ({ row }) => answeredOf(row.original, q.answeredOf),
        },
        {
            id: 'duration',
            header: q.duration,
            enableSorting: false,
            meta: { oneLine: true, phone: 'hide' },
            cell: ({ row }) => <span className="tabular-nums">{millis(row.original.durationMs, number)}</span>,
        },
        useResultColumn(),
    ];
}

/**
 * The overview's recent queries, sized for its half-width card: each query with its time, its caller
 * and the nodes that answered, and how it ended. The query log has every column.
 */
export function useRecentColumns(): DataTableColumn<QueryRow>[] {
    const q = useConsoleMessages().queries;
    return [
        {
            id: 'query',
            header: q.query,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col gap-0.5">
                    <QueryTime row={row.original} />
                    <QueryName row={row.original} />
                    <span className="text-xs text-muted-foreground">
                        <Caller row={row.original} /> · {answeredOf(row.original, q.answeredOf)}
                    </span>
                </span>
            ),
        },
        useResultColumn(),
    ];
}
