// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Button,
    DataTable,
    DataTableFacet,
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
    PageHeader,
    useFormat,
    type DataTableColumn,
} from '@ferrohealth/ui';
import { Head, router } from '@inertiajs/react';
import { BoxesIcon, PlusIcon } from 'lucide-react';
import { useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useSavedToast } from '@/components/SavedToast';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { filteredResources, noteOf, type ResourceFilters } from '@/lib/resources';
import type { FrameProps } from '@/types/global';
import type { Part, ResourceList, ResourceRow, Saved } from '@/types/view';

type Props = { resources: Part<ResourceList>; saved: Saved | null };

/** The binding sections, by the names their pages take (`BindingSection`). */
const sections = ['pixm', 'pdqm', 'xcpd', 'nl_gf', 'localization', 'consent'] as const;

/** The menu that adds a binding section nobody provides yet. */
function AddBinding({ rows }: Readonly<{ rows: ResourceRow[] }>) {
    const b = useConsoleMessages().binding;
    const held = new Set(rows.filter((row) => row.kind === 'binding').map((row) => row.href));
    const absent = sections.filter((section) => !held.has(`/resources/bindings/${section}`));
    if (absent.length === 0) return null;
    return (
        <DropdownMenu>
            <DropdownMenuTrigger render={<Button variant="outline" />}>
                <PlusIcon aria-hidden="true" />
                {b.add}
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
                {absent.map((section) => (
                    <DropdownMenuItem key={section} onClick={() => router.visit(`/resources/bindings/${section}`)}>
                        {b.names[section]}
                    </DropdownMenuItem>
                ))}
            </DropdownMenuContent>
        </DropdownMenu>
    );
}

/** The rows a page of the table holds. */
const PAGE = 25;

/** The table's columns: the resource, its kind, its owner and a note on where it stands. */
function useColumns(): DataTableColumn<ResourceRow>[] {
    const t = useConsoleMessages().resources;
    return [
        {
            id: 'name',
            header: t.resource,
            enableSorting: false,
            cell: ({ row }) =>
                row.original.href ? (
                    <AppLink
                        href={row.original.href}
                        className="font-mono text-sm wrap-anywhere underline-offset-4 hover:underline"
                    >
                        {row.original.name}
                    </AppLink>
                ) : (
                    <span className="font-mono text-sm wrap-anywhere">{row.original.name}</span>
                ),
        },
        {
            id: 'kind',
            header: t.kind,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => t.kinds[row.original.kind],
        },
        {
            id: 'owner',
            header: t.owner,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => t.owners[row.original.owner],
        },
        {
            id: 'note',
            header: t.note,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => (
                <span className="text-muted-foreground">
                    {[t.notes[noteOf(row.original)], row.original.approval ? t.approval : null]
                        .filter(Boolean)
                        .join(' · ')}
                </span>
            ),
        },
    ];
}

/** Who owns each member, onward credential, binding section and stored query. */
export default function ResourcesIndex({ resources, saved }: Readonly<Props>) {
    useSavedToast(saved);
    const t = useConsoleMessages().resources;
    const { number } = useFormat();
    const columns = useColumns();
    const [filters, setFilters] = useState<ResourceFilters>({ text: '', kinds: [], owners: [] });
    const [index, setIndex] = useState(0);
    const filter = (next: Partial<ResourceFilters>) => {
        setFilters({ ...filters, ...next });
        setIndex(0);
    };
    const all = resources.state === 'read' ? resources.value.rows : [];
    const rows = filteredResources(all, filters);
    const filtered = filters.text !== '' || filters.kinds.length > 0 || filters.owners.length > 0;
    const count = (field: 'kind' | 'owner', value: string) => all.filter((row) => row[field] === value).length;

    return (
        <>
            <Head title={t.title} />
            <PageHeader
                title={t.title}
                description={t.line}
                secondary={resources.state === 'read' ? <AddBinding rows={resources.value.rows} /> : undefined}
            />
            {resources.state === 'failed' ? (
                <FailureNote failure={resources.failure} />
            ) : (
                <DataTable
                    caption={fill(t.caption, { count: number(rows.length) })}
                    columns={columns}
                    rows={rows.slice(index * PAGE, (index + 1) * PAGE)}
                    rowId={(row) => `${row.kind}-${row.name}`}
                    page={{ index, size: PAGE, total: rows.length }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={({ index: next }) => setIndex(next)}
                    optionalColumns={['note']}
                    search={{
                        kind: 'live',
                        value: filters.text,
                        onChange: (text) => filter({ text }),
                        placeholder: t.search,
                    }}
                    filters={
                        <div className="flex flex-wrap items-center gap-2">
                            <DataTableFacet
                                title={t.kind}
                                options={(['member', 'credentials', 'binding', 'storedQuery'] as const).map((kind) => ({
                                    value: kind,
                                    label: t.kinds[kind] ?? kind,
                                    count: count('kind', kind),
                                }))}
                                selected={filters.kinds}
                                onChange={(kinds) => filter({ kinds })}
                                clearLabel={t.clear}
                            />
                            <DataTableFacet
                                title={t.owner}
                                options={(['file', 'directory', 'console', 'gateway', 'store'] as const).map(
                                    (owner) => ({
                                        value: owner,
                                        label: t.owners[owner] ?? owner,
                                        count: count('owner', owner),
                                    }),
                                )}
                                selected={filters.owners}
                                onChange={(owners) => filter({ owners })}
                                clearLabel={t.clear}
                            />
                        </div>
                    }
                    empty={
                        <div className="flex flex-col items-center gap-2 py-8 text-center">
                            <BoxesIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                            <p className="font-medium">{filtered ? t.noneFound : t.empty}</p>
                        </div>
                    }
                />
            )}
        </>
    );
}

ResourcesIndex.layout = (): FrameProps => ({
    crumbs: [{ nav: 'configuration', href: '/revisions' }, { nav: 'resources' }],
});
