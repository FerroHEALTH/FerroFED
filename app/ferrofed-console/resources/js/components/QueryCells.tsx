// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { AppLink, StatusBadge, useFormat, type DataTableColumn } from '@ferrohealth/ui';

import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis, resultTone } from '@/lib/queries';
import type { QueryResult, QueryRow } from '@/types/view';

/** A query by its stored name and version, or by the AQL the gateway kept. */
export function QueryName({ row }: Readonly<{ row: QueryRow }>) {
    const q = useConsoleMessages().queries;
    if (row.stored) {
        return (
            <span className="inline-flex flex-col">
                <span className="font-mono text-sm wrap-anywhere">{row.stored.name}</span>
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

/**
 * The columns every list of queries shows; `full` adds the caller's purpose. A phone writes the
 * query, the caller and the nodes that answered under the time.
 */
export function useQueryColumns(full: boolean): DataTableColumn<QueryRow>[] {
    const q = useConsoleMessages().queries;
    const { moment, number } = useFormat();
    const columns: DataTableColumn<QueryRow>[] = [
        {
            id: 'time',
            header: q.time,
            enableSorting: false,
            cell: ({ row }) => (
                <AppLink href={`/queries/${row.original.id}`} className="whitespace-nowrap underline">
                    {moment(row.original.at)}
                </AppLink>
            ),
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
            cell: ({ row }) => <span className="wrap-anywhere">{row.original.client ?? q.unknownClient}</span>,
        },
    ];
    if (full) {
        columns.push({
            id: 'purpose',
            header: q.purpose,
            enableSorting: false,
            meta: { phone: 'hide' },
            cell: ({ row }) => row.original.purposes.join(', ') || '–',
        });
    }
    columns.push(
        {
            id: 'answered',
            header: q.answered,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) =>
                row.original.inScope === 0
                    ? '–'
                    : fill(q.answeredOf, { answered: row.original.answered, total: row.original.inScope }),
        },
        {
            id: 'duration',
            header: q.duration,
            enableSorting: false,
            meta: { phone: 'hide' },
            cell: ({ row }) => <span className="tabular-nums">{millis(row.original.durationMs, number)}</span>,
        },
        {
            id: 'result',
            header: q.result,
            enableSorting: false,
            cell: ({ row }) => <ResultBadge result={row.original.result} />,
        },
    );
    return columns;
}
