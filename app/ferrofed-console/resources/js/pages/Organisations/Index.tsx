// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AppLink,
    buttonVariants,
    DataTable,
    DataTableFacet,
    EmptyState,
    PageHeader,
    Stepper,
    StatusBadge,
    useFormat,
    useIsMobile,
    type DataTableColumn,
    type MenuAction,
} from '@ferrohealth/ui';
import { Head, Link } from '@inertiajs/react';
import { Building2Icon, CircleAlertIcon, PlusIcon } from 'lucide-react';
import { useMemo, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { useSavedToast } from '@/components/SavedToast';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { consoleOwns, ownerOf, waiting } from '@/lib/ownership';
import { millis } from '@/lib/queries';
import type { FrameProps } from '@/types/global';
import type { Health, Members, OrganisationRow, Owner, Ownership, Part, Saved } from '@/types/view';

/** The page size of the list, which the console filters in the browser. */
const SIZE = 25;

/** The organisations' props (`handlers::members::organisations`). */
type Props = { members: Part<Members>; ownership: Part<Ownership>; saved: Saved | null };

/** How an organisation takes part: its membership, or waiting for the revision that adds it. */
type Standing = OrganisationRow['membership'] | 'pending';

/** One row of the list: an organisation the gateway runs or one a revision adds. */
type Row = OrganisationRow & { owner: Owner | null; standing: Standing };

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

/** The columns a phone leaves out; the organisation cell names the owner and the membership there. */
const PHONE_HIDES = new Set(['p50', 'owner', 'membership']);

/** The organisations in the federation, each with its nodes, its state, its answer time and who owns it. */
export default function OrganisationsIndex({ members, ownership, saved }: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const c = t.change;
    const { number } = useFormat();
    useSavedToast(saved);
    const [search, setSearch] = useState('');
    const [healths, setHealths] = useState<string[]>([]);
    const [owners, setOwners] = useState<string[]>([]);
    const [standings, setStandings] = useState<string[]>([]);
    const [index, setIndex] = useState(0);
    const mobile = useIsMobile();
    const owned = ownership.state === 'read' ? ownership.value : null;

    const rows: Row[] = useMemo(() => {
        const running = members.state === 'read' ? members.value.organisations : [];
        const added = [
            ...waiting(
                owned,
                running.map((row) => row.id),
            ),
        ].map(([id, nodes]): Row => ({
            id,
            name: nodes[0]?.organisationName ?? null,
            health: 'notProbed',
            nodes: nodes.map((node) => node.node),
            times: null,
            membership: 'active',
            series: [],
            owner: 'console',
            standing: 'pending',
        }));
        return [
            ...running.map((row): Row => ({ ...row, owner: ownerOf(owned, row.id), standing: row.membership })),
            ...added,
        ];
    }, [members, owned]);

    const shown = useMemo(() => {
        const text = search.trim().toLowerCase();
        return rows.filter(
            (row) =>
                (text === '' ||
                    row.id.toLowerCase().includes(text) ||
                    (row.name ?? '').toLowerCase().includes(text) ||
                    row.nodes.some((node) => node.toLowerCase().includes(text))) &&
                (healths.length === 0 || healths.includes(row.health)) &&
                (owners.length === 0 || (row.owner !== null && owners.includes(row.owner))) &&
                (standings.length === 0 || standings.includes(row.standing)),
        );
    }, [rows, search, healths, owners, standings]);

    const columns: DataTableColumn<Row>[] = [
        {
            id: 'organisation',
            header: m.organisation,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex flex-col whitespace-normal">
                    <AppLink href={`/organisations/${row.original.id}`} className="font-medium underline">
                        {row.original.name ?? row.original.id}
                    </AppLink>
                    {row.original.name ? (
                        <span className="font-mono text-xs text-muted-foreground">{row.original.id}</span>
                    ) : null}
                    {mobile ? (
                        <span className="text-xs text-muted-foreground">
                            {[
                                row.original.owner === null ? c.ownerUnknown : c.owners[row.original.owner],
                                c.memberships[row.original.standing],
                            ].join(' · ')}
                        </span>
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
            header: () => <span className="block text-right">{m.p50}</span>,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="block text-right tabular-nums">
                    {row.original.times === null ? '–' : millis(row.original.times.p50Ms, number)}
                </span>
            ),
        },
        {
            id: 'owner',
            header: c.owner,
            enableSorting: false,
            cell: ({ row }) =>
                row.original.owner === null ? (
                    <span className="text-muted-foreground">{c.ownerUnknown}</span>
                ) : (
                    c.owners[row.original.owner]
                ),
        },
        {
            id: 'membership',
            header: c.membership,
            enableSorting: false,
            cell: ({ row }) =>
                row.original.standing === 'active' ? (
                    c.memberships.active
                ) : (
                    <StatusBadge tone={row.original.standing === 'pending' ? 'info' : 'neutral'}>
                        {c.memberships[row.original.standing]}
                    </StatusBadge>
                ),
        },
    ];
    const shownColumns = mobile ? columns.filter((column) => !PHONE_HIDES.has(column.id ?? '')) : columns;

    const actions = (row: Row): MenuAction[] => {
        const mine = consoleOwns(owned, row.id);
        const open: MenuAction = { id: 'open', label: m.open, href: `/organisations/${row.id}` };
        if (!mine) return [open];
        return [
            open,
            { id: 'edit', label: c.edit, href: `/organisations/${row.id}?edit=1` },
            { id: 'add-node', label: c.addNode, href: `/organisations/new?organisation=${row.id}` },
            { id: 'remove', label: c.remove, href: `/organisations/${row.id}?remove=1`, destructive: true },
        ];
    };

    const facet = <T extends string>(
        title: string,
        values: readonly T[],
        label: (value: T) => string,
        count: (value: T) => number,
        selected: string[],
        choose: (selected: string[]) => void,
    ) => (
        <DataTableFacet
            title={title}
            options={values.map((value) => ({ value, label: label(value), count: count(value) }))}
            selected={selected}
            onChange={(next) => {
                choose(next);
                setIndex(0);
            }}
            clearLabel={t.stored.clear}
        />
    );
    const states = [...new Set(rows.map((row) => row.health))].sort() as Health[];
    const ownerValues = [...new Set(rows.flatMap((row) => (row.owner ? [row.owner] : [])))].sort();
    const standingValues = [...new Set(rows.map((row) => row.standing))].sort();
    const filtered = search !== '' || healths.length + owners.length + standings.length > 0;

    return (
        <>
            <Head title={m.organisations} />
            <PageHeader
                title={m.organisations}
                description={m.organisationsLine}
                primary={
                    <Link href="/organisations/new" className={buttonVariants()}>
                        <PlusIcon aria-hidden="true" />
                        {c.addOrganisation}
                    </Link>
                }
                secondary={
                    <Link href="/nodes" className={buttonVariants({ variant: 'outline' })}>
                        {m.allNodes}
                    </Link>
                }
            />
            {ownership.state === 'failed' ? (
                <Alert className="mb-4">
                    <CircleAlertIcon aria-hidden="true" />
                    <AlertDescription>{c.ownershipFailed}</AlertDescription>
                </Alert>
            ) : null}
            {members.state === 'failed' ? (
                <FailureNote failure={members.failure} />
            ) : rows.length === 0 ? (
                <NoOrganisations />
            ) : (
                <DataTable
                    caption={fill(m.caption, { count: number(shown.length) })}
                    columns={shownColumns}
                    rows={shown.slice(index * SIZE, (index + 1) * SIZE)}
                    rowId={(row) => row.id}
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
                        placeholder: m.search,
                    }}
                    filters={
                        <>
                            {facet(
                                m.health,
                                states,
                                (state) => t.health[state],
                                (state) => rows.filter((row) => row.health === state).length,
                                healths,
                                setHealths,
                            )}
                            {facet(
                                c.owner,
                                ownerValues,
                                (owner) => c.owners[owner],
                                (owner) => rows.filter((row) => row.owner === owner).length,
                                owners,
                                setOwners,
                            )}
                            {facet(
                                c.membership,
                                standingValues,
                                (standing) => c.memberships[standing],
                                (standing) => rows.filter((row) => row.standing === standing).length,
                                standings,
                                setStandings,
                            )}
                        </>
                    }
                    rowActions={actions}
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
