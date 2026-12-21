// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    DataTable,
    DataTableFacet,
    PageHeader,
    useFormat,
    useIsMobile,
    type DataTableColumn,
} from '@ferrohealth/ui';
import { Head } from '@inertiajs/react';
import { ServerIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge, TimesCell } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Health, Members, NodeRow, Part } from '@/types/view';

/** The page size of the list, which the console filters in the browser. */
const SIZE = 25;

/** Every node's props (`handlers::members::nodes`). */
type Props = { members: Part<Members> };

/** The columns a phone leaves out; the node cell names the organisation there. */
const PHONE_HIDES = new Set(['organisation', 'times']);

/** Every node of every organisation, worst first. */
export default function NodesIndex({ members }: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const { number } = useFormat();
    const [search, setSearch] = useState('');
    const [healths, setHealths] = useState<string[]>([]);
    const [organisations, setOrganisations] = useState<string[]>([]);
    const [index, setIndex] = useState(0);
    const mobile = useIsMobile();
    const rows = members.state === 'read' ? members.value.nodes : [];

    const shown = useMemo(() => {
        const text = search.trim().toLowerCase();
        return rows.filter(
            (row) =>
                (text === '' ||
                    row.id.toLowerCase().includes(text) ||
                    (row.systemId ?? '').toLowerCase().includes(text)) &&
                (healths.length === 0 || healths.includes(row.health)) &&
                (organisations.length === 0 || organisations.includes(row.organisation)),
        );
    }, [rows, search, healths, organisations]);

    const columns: DataTableColumn<NodeRow>[] = [
        {
            id: 'node',
            header: m.node,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col whitespace-normal">
                    <AppLink href={`/nodes/${row.original.id}`} className="font-medium underline">
                        {row.original.id}
                    </AppLink>
                    {mobile ? (
                        <span className="text-xs text-muted-foreground">
                            {row.original.organisationName ?? row.original.organisation}
                        </span>
                    ) : null}
                </span>
            ),
        },
        {
            id: 'organisation',
            header: m.organisation,
            enableSorting: false,
            cell: ({ row }) => (
                <AppLink href={`/organisations/${row.original.organisation}`} className="underline">
                    {row.original.organisationName ?? row.original.organisation}
                </AppLink>
            ),
        },
        {
            id: 'system',
            header: m.systemId,
            enableSorting: false,
            cell: ({ row }) => <span className="font-mono text-sm">{row.original.systemId ?? '–'}</span>,
        },
        {
            id: 'cdr',
            header: m.cdr,
            enableSorting: false,
            cell: ({ row }) => [row.original.product, row.original.version].filter(Boolean).join(' ') || '–',
        },
        {
            id: 'state',
            header: m.state,
            enableSorting: false,
            cell: ({ row }) => <HealthBadge health={row.original.health} />,
        },
        {
            id: 'times',
            header: () => <span className="block text-right">{m.p50p95}</span>,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="block text-right">
                    <TimesCell times={row.original.times} />
                </span>
            ),
        },
    ];
    const shownColumns = mobile ? columns.filter((column) => !PHONE_HIDES.has(column.id ?? '')) : columns;

    const facet = (values: string[], label: (value: string) => string, of: (row: NodeRow) => string) =>
        [...new Set(values)].sort().map((value) => ({
            value,
            label: label(value),
            count: rows.filter((row) => of(row) === value).length,
        }));
    const named = new Map(rows.map((row) => [row.organisation, row.organisationName ?? row.organisation]));
    const filtered = search !== '' || healths.length > 0 || organisations.length > 0;

    return (
        <>
            <Head title={m.allNodes} />
            <PageHeader title={m.allNodes} description={m.allNodesLine} />
            {members.state === 'failed' ? (
                <FailureNote failure={members.failure} />
            ) : (
                <DataTable
                    caption={fill(m.nodesCaption, {
                        count: number(shown.length),
                        total: number(rows.length),
                        organisations: number(named.size),
                    })}
                    columns={shownColumns}
                    rows={shown.slice(index * SIZE, (index + 1) * SIZE)}
                    rowId={(row) => row.id}
                    page={{ index, size: SIZE, total: shown.length }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={(page) => setIndex(page.index)}
                    optionalColumns={['system', 'cdr']}
                    search={{
                        kind: 'live',
                        value: search,
                        onChange: (value) => {
                            setSearch(value);
                            setIndex(0);
                        },
                        placeholder: m.searchNodes,
                    }}
                    filters={
                        <div className="flex flex-wrap items-center gap-2">
                            <DataTableFacet
                                title={m.state}
                                options={facet(
                                    rows.map((row) => row.health),
                                    (value) => t.health[value as Health],
                                    (row) => row.health,
                                )}
                                selected={healths}
                                onChange={(selected) => {
                                    setHealths(selected);
                                    setIndex(0);
                                }}
                                clearLabel={t.stored.clear}
                            />
                            <DataTableFacet
                                title={m.organisation}
                                options={facet(
                                    rows.map((row) => row.organisation),
                                    (value) => named.get(value) ?? value,
                                    (row) => row.organisation,
                                )}
                                selected={organisations}
                                onChange={(selected) => {
                                    setOrganisations(selected);
                                    setIndex(0);
                                }}
                                clearLabel={t.stored.clear}
                            />
                        </div>
                    }
                    rowActions={(row) => [{ id: 'open', label: m.open, href: `/nodes/${row.id}` }]}
                    empty={
                        <div className="flex flex-col items-center gap-2 py-8 text-center">
                            <ServerIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                            <p className="font-medium">{filtered ? m.noNodesFound : m.empty}</p>
                        </div>
                    }
                />
            )}
        </>
    );
}

NodesIndex.layout = (): FrameProps => ({
    crumbs: [{ nav: 'organisations', href: '/organisations' }, { nav: 'allNodes' }],
});
