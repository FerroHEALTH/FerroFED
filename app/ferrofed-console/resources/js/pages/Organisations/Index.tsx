// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    DataTable,
    DataTableFacet,
    EmptyState,
    PageHeader,
    Stepper,
    useFormat,
    type DataTableColumn,
} from '@ferrohealth/ui';
import { Head } from '@inertiajs/react';
import { Building2Icon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis } from '@/lib/queries';
import type { FrameProps } from '@/types/global';
import type { Health, Members, OrganisationRow, Part } from '@/types/view';

/** The page size of the list, which the console filters in the browser. */
const SIZE = 25;

/** The organisations' props (`handlers::members::organisations`). */
type Props = { members: Part<Members> };

/** No organisation yet: what the gateway needs before it answers. */
function NoOrganisations() {
    const m = useConsoleMessages().members;
    return (
        <EmptyState icon={<Building2Icon aria-hidden="true" />} title={m.empty} description={m.emptyLine}>
            <Stepper
                label={m.empty}
                steps={m.steps.map((step, index) => ({
                    id: String(index),
                    title: step.title,
                    state: 'todo' as const,
                    detail: step.description,
                }))}
            />
        </EmptyState>
    );
}

/** The organisations in the federation, each with its nodes, its state and its slowest node. */
export default function OrganisationsIndex({ members }: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const { number } = useFormat();
    const [search, setSearch] = useState('');
    const [healths, setHealths] = useState<string[]>([]);
    const [index, setIndex] = useState(0);
    const rows = members.state === 'read' ? members.value.organisations : [];

    const shown = useMemo(() => {
        const text = search.trim().toLowerCase();
        return rows.filter(
            (row) =>
                (text === '' ||
                    row.id.toLowerCase().includes(text) ||
                    (row.name ?? '').toLowerCase().includes(text) ||
                    row.nodes.some((node) => node.toLowerCase().includes(text))) &&
                (healths.length === 0 || healths.includes(row.health)),
        );
    }, [rows, search, healths]);

    const columns: DataTableColumn<OrganisationRow>[] = [
        {
            id: 'organisation',
            header: m.organisation,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col">
                    <AppLink href={`/organisations/${row.original.id}`} className="font-medium underline">
                        {row.original.name ?? row.original.id}
                    </AppLink>
                    {row.original.name ? (
                        <span className="font-mono text-xs text-muted-foreground">{row.original.id}</span>
                    ) : null}
                </span>
            ),
        },
        {
            id: 'nodes',
            header: () => <span className="block text-right">{m.nodes}</span>,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="block text-right tabular-nums">{number(row.original.nodes.length)}</span>
            ),
        },
        {
            id: 'health',
            header: m.health,
            enableSorting: false,
            cell: ({ row }) => <HealthBadge health={row.original.health} />,
        },
        {
            id: 'p50',
            header: () => <span className="block text-right">{m.slowestP50}</span>,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="block text-right tabular-nums">
                    {row.original.slowestP50Ms === null ? '–' : millis(row.original.slowestP50Ms, number)}
                </span>
            ),
        },
    ];

    const states = [...new Set(rows.map((row) => row.health))].sort() as Health[];
    const filtered = search !== '' || healths.length > 0;

    return (
        <>
            <Head title={m.organisations} />
            <PageHeader title={m.organisations} description={m.organisationsLine} />
            {members.state === 'failed' ? (
                <FailureNote failure={members.failure} />
            ) : rows.length === 0 ? (
                <NoOrganisations />
            ) : (
                <DataTable
                    caption={fill(m.caption, { count: number(shown.length) })}
                    columns={columns}
                    rows={shown.slice(index * SIZE, (index + 1) * SIZE)}
                    rowId={(row) => row.id}
                    page={{ index, size: SIZE, total: shown.length }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={(page) => setIndex(page.index)}
                    search={{
                        value: search,
                        onChange: (value) => {
                            setSearch(value);
                            setIndex(0);
                        },
                        placeholder: m.search,
                    }}
                    filters={
                        <DataTableFacet
                            title={m.health}
                            options={states.map((state) => ({
                                value: state,
                                label: t.health[state],
                                count: rows.filter((row) => row.health === state).length,
                            }))}
                            selected={healths}
                            onChange={(selected) => {
                                setHealths(selected);
                                setIndex(0);
                            }}
                            clearLabel={t.stored.clear}
                        />
                    }
                    rowActions={(row) => [{ id: 'open', label: m.open, href: `/organisations/${row.id}` }]}
                    empty={
                        <div className="flex flex-col items-center gap-2 py-8 text-center">
                            <Building2Icon aria-hidden="true" className="size-6 text-muted-foreground" />
                            <p className="font-medium">{filtered ? m.noneFound : m.empty}</p>
                        </div>
                    }
                />
            )}
        </>
    );
}

OrganisationsIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'organisations' }] });
