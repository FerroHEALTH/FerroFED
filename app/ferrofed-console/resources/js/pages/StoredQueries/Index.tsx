// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    buttonVariants,
    DataTable,
    DataTableFacet,
    EmptyState,
    PageHeader,
    StatusBadge,
    useFormat,
    type DataTableColumn,
} from '@ferrohealth/ui';
import { Head, Link } from '@inertiajs/react';
import { FileCodeIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Part, RegistryRow, StoredOffers, StoredOwner } from '@/types/view';

/** The page size of the registry, which the console filters in the browser. */
const SIZE = 25;

/** The registry's props (`handlers::stored_queries::index`). */
type Props = {
    registry: Part<RegistryRow[]>;
    runs: Part<Record<string, number>>;
    offers: Part<StoredOffers>;
};

/** Who holds a stored query, as a badge: only a read-only holder is marked. */
export function OwnerBadge({ owner }: Readonly<{ owner: StoredOwner }>) {
    const s = useConsoleMessages().stored;
    return <StatusBadge tone={owner === 'store' ? 'ok' : 'neutral'}>{s.owners[owner] ?? owner}</StatusBadge>;
}

/** The stored-query registry: every stored query by name, newest version first. */
export default function StoredQueriesIndex({ registry, runs, offers }: Readonly<Props>) {
    const s = useConsoleMessages().stored;
    const { number, moment } = useFormat();
    const [search, setSearch] = useState('');
    const [namespaces, setNamespaces] = useState<string[]>([]);
    const [owners, setOwners] = useState<string[]>([]);
    const [index, setIndex] = useState(0);
    const counted = runs.state === 'read' ? runs.value : null;
    const offered = offers.state === 'read' ? offers.value : null;
    const rows = registry.state === 'read' ? registry.value : [];

    const shown = useMemo(() => {
        const text = search.trim().toLowerCase();
        return rows.filter(
            (row) =>
                (text === '' || row.name.toLowerCase().includes(text)) &&
                (namespaces.length === 0 || namespaces.includes(row.namespace)) &&
                (owners.length === 0 || owners.includes(row.owner)),
        );
    }, [rows, search, namespaces, owners]);

    const columns: DataTableColumn<RegistryRow>[] = [
        {
            id: 'name',
            header: s.name,
            enableSorting: false,
            cell: ({ row }) => (
                <AppLink
                    href={`/stored-queries/${row.original.name}`}
                    className="font-mono text-sm font-medium underline wrap-anywhere"
                >
                    {row.original.name}
                </AppLink>
            ),
        },
        {
            id: 'newest',
            header: s.newest,
            enableSorting: false,
            meta: { oneLine: true, phone: 'under' },
            cell: ({ row }) => <span className="font-mono text-sm">{row.original.newest}</span>,
        },
        {
            id: 'versions',
            header: () => <span className="block text-right">{s.versions}</span>,
            enableSorting: false,
            meta: { oneLine: true, phone: 'hide' },
            cell: ({ row }) => <span className="block text-right tabular-nums">{number(row.original.versions)}</span>,
        },
        {
            id: 'owner',
            header: s.owner,
            enableSorting: false,
            meta: { oneLine: true, phone: 'under' },
            cell: ({ row }) => <OwnerBadge owner={row.original.owner} />,
        },
        {
            id: 'runs',
            header: () => <span className="block text-right">{s.runsToday}</span>,
            enableSorting: false,
            meta: { oneLine: true, phone: 'hide' },
            cell: ({ row }) => (
                <span className="block text-right tabular-nums">
                    {counted ? number(counted[row.original.name] ?? 0) : '–'}
                </span>
            ),
        },
        {
            id: 'saved',
            header: s.saved,
            enableSorting: false,
            meta: { oneLine: true, phone: 'under' },
            cell: ({ row }) => moment(row.original.saved),
        },
        {
            id: 'namespace',
            header: s.namespace,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="font-mono text-sm">{row.original.namespace}</span>,
        },
    ];

    const facet = (key: 'namespace' | 'owner', label: (value: string) => string) =>
        [...new Set(rows.map((row) => row[key]))].sort().map((value) => ({
            value,
            label: label(value),
            count: rows.filter((row) => row[key] === value).length,
        }));
    const filtered = search !== '' || namespaces.length > 0 || owners.length > 0;
    const spaces = new Set(rows.map((row) => row.namespace)).size;

    return (
        <>
            <Head title={s.title} />
            <PageHeader
                title={s.title}
                description={s.line}
                primary={
                    offered?.registry ? (
                        <Link href="/stored-queries/new" className={buttonVariants()}>
                            {s.newVersion}
                        </Link>
                    ) : undefined
                }
            />
            {registry.state === 'failed' ? (
                <FailureNote failure={registry.failure} />
            ) : offered && !offered.registry ? (
                <EmptyState
                    icon={<FileCodeIcon aria-hidden="true" />}
                    title={s.noRegistry}
                    description={s.noRegistryLine}
                />
            ) : (
                <div className="flex flex-col gap-2">
                    {runs.state === 'failed' ? <p className="text-sm text-muted-foreground">{s.runsUnread}</p> : null}
                    <DataTable
                        caption={fill(s.caption, { count: number(shown.length), namespaces: number(spaces) })}
                        columns={columns}
                        rows={shown.slice(index * SIZE, (index + 1) * SIZE)}
                        rowId={(row) => row.name}
                        page={{ index, size: SIZE, total: shown.length }}
                        sorting={[]}
                        onSortingChange={() => undefined}
                        onPageChange={(page) => setIndex(page.index)}
                        optionalColumns={['saved', 'namespace']}
                        search={{
                            kind: 'live',
                            value: search,
                            onChange: (value) => {
                                setSearch(value);
                                setIndex(0);
                            },
                            placeholder: s.search,
                        }}
                        filters={
                            <div className="flex flex-wrap items-center gap-2">
                                <DataTableFacet
                                    title={s.namespace}
                                    options={facet('namespace', (value) => value)}
                                    selected={namespaces}
                                    onChange={(selected) => {
                                        setNamespaces(selected);
                                        setIndex(0);
                                    }}
                                    clearLabel={s.clear}
                                />
                                <DataTableFacet
                                    title={s.owner}
                                    options={facet('owner', (value) => s.owners[value] ?? value)}
                                    selected={owners}
                                    onChange={(selected) => {
                                        setOwners(selected);
                                        setIndex(0);
                                    }}
                                    clearLabel={s.clear}
                                />
                            </div>
                        }
                        rowActions={(row) => [
                            { id: 'open', label: s.open, href: `/stored-queries/${row.name}` },
                            ...(row.owner === 'store'
                                ? [
                                      {
                                          id: 'new',
                                          label: s.newVersion,
                                          href: `/stored-queries/new?${new URLSearchParams({ name: row.name }).toString()}`,
                                      },
                                  ]
                                : []),
                            {
                                id: 'runs',
                                label: s.runs,
                                href: `/queries?${new URLSearchParams({ search: row.name }).toString()}`,
                            },
                        ]}
                        empty={
                            <div className="flex flex-col items-center gap-2 py-8 text-center">
                                <FileCodeIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                                <p className="font-medium">{filtered ? s.noneFound : s.empty}</p>
                                {filtered ? null : <p className="text-sm text-muted-foreground">{s.emptyLine}</p>}
                            </div>
                        }
                    />
                </div>
            )}
        </>
    );
}

StoredQueriesIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'storedQueries' }] });
