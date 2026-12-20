// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { AppLink, DataTable, DataTableFacet, PageHeader, useFormat, type DataTableColumn } from '@ferrohealth/ui';
import { Head } from '@inertiajs/react';
import { PlugIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Health, Part, Service, Services } from '@/types/view';

/** The page size of the list, which the console filters in the browser. */
const SIZE = 25;

/** The services' props (`handlers::services::index`). */
type Props = { services: Part<Services> };

/** Every service the gateway asks besides its nodes, with its state as the replica last observed it. */
export default function ServicesIndex({ services }: Readonly<Props>) {
    const t = useConsoleMessages();
    const s = t.services;
    const { number } = useFormat();
    const [search, setSearch] = useState('');
    const [healths, setHealths] = useState<string[]>([]);
    const [index, setIndex] = useState(0);
    const rows = services.state === 'read' ? services.value.services : [];
    const name = (key: string) => s.names[key] ?? key;

    const shown = useMemo(() => {
        const text = search.trim().toLowerCase();
        const named = (key: string) => s.names[key] ?? key;
        return [...rows]
            .sort((a, b) => named(a.key).localeCompare(named(b.key)))
            .filter(
                (row) =>
                    (text === '' ||
                        row.key.toLowerCase().includes(text) ||
                        (s.names[row.key] ?? '').toLowerCase().includes(text)) &&
                    (healths.length === 0 || healths.includes(row.health)),
            );
    }, [rows, search, healths, s.names]);

    const columns: DataTableColumn<Service>[] = [
        {
            id: 'service',
            header: s.service,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col items-start gap-1">
                    <AppLink href={`/services/${row.original.key}`} className="font-medium underline">
                        {name(row.original.key)}
                    </AppLink>
                    {s.purposes[row.original.key] ? (
                        <span className="text-xs text-muted-foreground whitespace-normal">
                            {s.purposes[row.original.key]}
                        </span>
                    ) : null}
                </span>
            ),
        },
        {
            id: 'state',
            header: s.state,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col items-start gap-1">
                    <HealthBadge health={row.original.health} />
                    {row.original.fault ? (
                        <span className="text-xs text-muted-foreground whitespace-normal">
                            {s.faults[row.original.fault] ?? row.original.fault}
                        </span>
                    ) : null}
                </span>
            ),
        },
    ];

    const states = [...new Set(rows.map((row) => row.health))].sort().map((health) => ({
        value: health,
        label: t.health[health],
        count: rows.filter((row) => row.health === health).length,
    }));
    const filtered = search !== '' || healths.length > 0;
    const replica = services.state === 'read' ? services.value.replica : null;

    return (
        <>
            <Head title={s.title} />
            <PageHeader title={s.title} description={replica ? fill(s.line, { replica }) : s.lineUnknown} />
            {services.state === 'failed' ? (
                <FailureNote failure={services.failure} />
            ) : (
                <DataTable
                    caption={fill(s.caption, { count: number(shown.length), total: number(rows.length) })}
                    columns={columns}
                    rows={shown.slice(index * SIZE, (index + 1) * SIZE)}
                    rowId={(row) => row.key}
                    page={{ index, size: SIZE, total: shown.length }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={(page) => setIndex(page.index)}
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
                        <DataTableFacet
                            title={s.state}
                            options={states.map((state) => ({ ...state, label: t.health[state.value as Health] }))}
                            selected={healths}
                            onChange={(selected) => {
                                setHealths(selected);
                                setIndex(0);
                            }}
                            clearLabel={t.stored.clear}
                        />
                    }
                    rowActions={(row) => [{ id: 'open', label: s.open, href: `/services/${row.key}` }]}
                    empty={
                        <div className="flex flex-col items-center gap-2 py-8 text-center">
                            <PlugIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                            <p className="font-medium">{filtered ? s.noneFound : s.empty}</p>
                        </div>
                    }
                />
            )}
        </>
    );
}

ServicesIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'services' }] });
