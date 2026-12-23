// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Button,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    DataTable,
    DataTableFacet,
    Input,
    PageHeader,
    SettingSourceBadge,
    StatusBadge,
    useFormat,
    type DataTableColumn,
    type Tone,
} from '@ferrohealth/ui';
import { Head, router } from '@inertiajs/react';
import { ShieldCheckIcon } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import {
    consentOutcomes,
    type CallersLearn,
    type ConsentDecision,
    type ConsentDecisions,
    type ConsentOutcome,
    type Part,
    type SettingSource,
} from '@/types/view';

/** The page's filters (`handlers::consent::Filters`). */
type Filters = {
    outcome: ConsentOutcome | null;
    search: string | null;
    client: string | null;
    page: number;
};

/** The Consent page's props (`handlers::consent::index`). */
type Props = { decisions: Part<ConsentDecisions>; settings: Part<CallersLearn>; filters: Filters };

/** The badge tone of each outcome: a refusal is the gravest, an emergency pass is information. */
const tones: Record<ConsentOutcome, Tone> = { refused: 'bad', excluded: 'warn', emergency: 'info' };

/** The day's figures as one quiet line. */
function Figures({ decisions }: Readonly<{ decisions: ConsentDecisions }>) {
    const c = useConsoleMessages().consent;
    const { number } = useFormat();
    const figures = [
        fill(c.asked, { count: number(decisions.asked) }),
        fill(c.refused, { count: number(decisions.outcomes.refused) }),
        fill(c.nodesExcluded, { count: number(decisions.nodesExcluded) }),
        fill(c.emergency, { count: number(decisions.outcomes.emergency) }),
    ];
    return (
        <p className="flex flex-wrap gap-x-4 gap-y-1 text-sm text-muted-foreground">
            {figures.map((figure) => (
                <span key={figure}>{figure}</span>
            ))}
        </p>
    );
}

/** What one decision did, as a badge and the members it named. */
function DecisionCell({ row }: Readonly<{ row: ConsentDecision }>) {
    const c = useConsoleMessages().consent;
    return (
        <StatusBadge tone={tones[row.outcome]} className="h-auto text-left whitespace-normal wrap-normal sm:min-w-40">
            {fill(c.decisions[row.outcome] ?? '', { count: row.nodes.length, total: row.candidates })}
        </StatusBadge>
    );
}

/** The columns of the decisions; the members named sit behind the View menu. */
function useColumns(): DataTableColumn<ConsentDecision>[] {
    const c = useConsoleMessages().consent;
    const { moment } = useFormat();
    return [
        {
            id: 'time',
            header: c.time,
            enableSorting: false,
            meta: { oneLine: true },
            cell: ({ row }) => <span className="tabular-nums">{moment(row.original.at)}</span>,
        },
        {
            id: 'query',
            header: c.query,
            enableSorting: false,
            meta: { oneLine: true, phone: 'hide' },
            cell: ({ row }) => (
                <AppLink href={`/queries/${row.original.query}`} className="font-mono text-xs underline">
                    <span title={row.original.query}>{row.original.query.slice(0, 8)}</span>
                </AppLink>
            ),
        },
        {
            id: 'caller',
            header: c.caller,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="wrap-anywhere">{row.original.client ?? c.unknownClient}</span>,
        },
        {
            id: 'purpose',
            header: c.purpose,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="text-muted-foreground">{row.original.purposes.join(', ') || '–'}</span>,
        },
        {
            id: 'decision',
            header: c.decision,
            enableSorting: false,
            cell: ({ row }) => <DecisionCell row={row.original} />,
        },
        {
            id: 'nodes',
            header: c.nodes,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="font-mono text-xs">{row.original.nodes.join(', ')}</span>,
        },
    ];
}

/** One setting stacked for a narrow card: its name and where its value comes from, then the value. */
function SettingRow({
    label,
    source,
    children,
}: Readonly<{ label: string; source: SettingSource | undefined; children: ReactNode }>) {
    return (
        <div className="flex flex-col gap-1 border-b py-3 first:pt-0 last:border-b-0">
            <dt className="flex items-center gap-2">
                <span className="mr-auto font-medium">{label}</span>
                {source ? <SettingSourceBadge source={source} /> : null}
            </dt>
            <dd className="text-muted-foreground">{children}</dd>
        </div>
    );
}

/** The settings that decide what callers learn, read from the running configuration. */
function Settings({ settings }: Readonly<{ settings: Part<CallersLearn> }>) {
    const c = useConsoleMessages().consent;
    if (settings.state === 'failed') {
        return <FailureNote failure={settings.failure} />;
    }
    const { revision, disclose, emergency, purposes, approval } = settings.value;
    return (
        <Card className="h-fit">
            <CardHeader>
                <CardTitle>
                    <h2 className="text-base font-semibold">{c.settings}</h2>
                </CardTitle>
                <CardDescription>{revision === null ? c.fromFile : fill(c.revision, { revision })}</CardDescription>
            </CardHeader>
            <CardContent>
                <dl className="flex flex-col text-sm">
                    <SettingRow label={c.disclose} source={disclose?.source}>
                        {disclose ? (disclose.value ? c.discloseOn : c.discloseOff) : c.unknown}
                    </SettingRow>
                    <SettingRow label={c.inEmergency} source={emergency?.source}>
                        {emergency ? (c.emergencies[emergency.value] ?? emergency.value) : c.unknown}
                    </SettingRow>
                    <SettingRow label={c.purposes} source={purposes?.source}>
                        {purposes ? (
                            <span className="font-mono">{purposes.value.join(', ') || c.noPurposes}</span>
                        ) : (
                            c.unknown
                        )}
                    </SettingRow>
                </dl>
                {approval ? <p className="mt-3 text-xs text-muted-foreground">{c.approval}</p> : null}
                <AppLink
                    href="/settings?section=consent"
                    className="mt-3 inline-block text-sm font-medium underline-offset-4 hover:underline"
                >
                    {c.changeInSettings}
                </AppLink>
            </CardContent>
        </Card>
    );
}

/** The consent pre-filter's decisions of the last day, newest first, and what callers learn of them. */
export default function ConsentIndex({ decisions, settings, filters }: Readonly<Props>) {
    const c = useConsoleMessages().consent;
    const { number } = useFormat();
    const columns = useColumns();
    const [text, setText] = useState(filters.search ?? '');

    const visit = (next: Partial<Filters>) => {
        const wanted = { ...filters, ...next };
        router.get(
            '/consent',
            {
                ...(wanted.outcome ? { outcome: wanted.outcome } : {}),
                ...(wanted.search ? { search: wanted.search } : {}),
                ...(wanted.client ? { client: wanted.client } : {}),
                ...(wanted.page > 1 ? { page: String(wanted.page) } : {}),
            },
            { preserveState: true },
        );
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        visit({ search: text.trim() || null, page: 1 });
    };
    const filtered = filters.outcome !== null || filters.search !== null || filters.client !== null;
    // A caller the address names stays in the list, also once the record keeps none of its decisions.
    const callers = Object.entries({
        ...(filters.client ? { [filters.client]: 0 } : {}),
        ...(decisions.state === 'read' ? decisions.value.clients : {}),
    }).sort(([one], [other]) => one.localeCompare(other));
    const replica = decisions.state === 'read' ? decisions.value.replica : null;

    return (
        <>
            <Head title={c.title} />
            <PageHeader title={c.title} description={replica ? fill(c.lineReplica, { replica }) : c.line} />
            <div className="grid gap-6 lg:grid-cols-[minmax(0,3fr)_minmax(16rem,1fr)]">
                <section className="flex min-w-0 flex-col gap-4" aria-label={c.title}>
                    {decisions.state === 'failed' ? (
                        <FailureNote failure={decisions.failure} />
                    ) : (
                        <>
                            <Figures decisions={decisions.value} />
                            <DataTable
                                caption={fill(c.caption, { count: number(decisions.value.total) })}
                                columns={columns}
                                rows={decisions.value.rows}
                                rowId={(row) => `${row.query}-${row.at}`}
                                page={{ index: filters.page - 1, size: 25, total: decisions.value.total }}
                                sorting={[]}
                                onSortingChange={() => undefined}
                                onPageChange={({ index }) => visit({ page: index + 1 })}
                                optionalColumns={['nodes']}
                                rowActions={(row) => [
                                    { id: 'open', label: c.openQuery, href: `/queries/${row.query}` },
                                    ...(row.client && row.client !== filters.client
                                        ? [
                                              {
                                                  id: 'caller',
                                                  label: c.onlyCaller,
                                                  onSelect: () => visit({ client: row.client, page: 1 }),
                                              },
                                          ]
                                        : []),
                                ]}
                                empty={
                                    <div className="flex flex-col items-center gap-2 py-8 text-center">
                                        <ShieldCheckIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                                        <p className="font-medium">{filtered ? c.noneFound : c.empty}</p>
                                        {filtered ? null : (
                                            <p className="text-sm text-muted-foreground">{c.emptyLine}</p>
                                        )}
                                    </div>
                                }
                                filters={
                                    <div className="flex flex-wrap items-center gap-2">
                                        <form onSubmit={submit} className="flex items-center gap-2" role="search">
                                            <Input
                                                aria-label={c.search}
                                                placeholder={c.search}
                                                value={text}
                                                onChange={(event) => setText(event.target.value)}
                                                className="w-60"
                                                autoComplete="off"
                                            />
                                            <Button type="submit" variant="outline" size="sm">
                                                {c.apply}
                                            </Button>
                                        </form>
                                        <DataTableFacet
                                            title={c.decision}
                                            options={consentOutcomes.map((outcome) => ({
                                                value: outcome,
                                                label: c.outcomes[outcome] ?? outcome,
                                                count: decisions.value.outcomes[outcome],
                                            }))}
                                            selected={filters.outcome ? [filters.outcome] : []}
                                            onChange={(selected) =>
                                                visit({
                                                    outcome: (selected.at(-1) as ConsentOutcome | undefined) ?? null,
                                                    page: 1,
                                                })
                                            }
                                            clearLabel={c.clear}
                                        />
                                        <DataTableFacet
                                            title={c.caller}
                                            options={callers.map(([client, count]) => ({
                                                value: client,
                                                label: client,
                                                count,
                                            }))}
                                            selected={filters.client ? [filters.client] : []}
                                            onChange={(selected) => visit({ client: selected.at(-1) ?? null, page: 1 })}
                                            clearLabel={c.clear}
                                        />
                                    </div>
                                }
                            />
                        </>
                    )}
                </section>
                <Settings settings={settings} />
            </div>
        </>
    );
}

ConsentIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'consent' }] });
