// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Button,
    buttonVariants,
    CopyButton,
    DataTable,
    DataTableDateRange,
    DataTableFacet,
    DefinitionList,
    EmptyState,
    PageHeader,
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
    StatusBadge,
    useFormat,
    type DataTableColumn,
    type DayRange,
    type Definition,
    type Tone,
} from '@ferrohealth/ui';
import { Head, Link, router } from '@inertiajs/react';
import { CalendarRangeIcon, DownloadIcon, ScrollTextIcon } from 'lucide-react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import type { ConsoleMessages } from '@/lang/en';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import {
    auditKinds,
    auditOutcomeFilters,
    type AuditKind,
    type AuditOutcome,
    type AuditOutcomeFilter,
    type AuditPurpose,
    type AuditRecordView,
    type AuditRow,
    type AuditSheet,
    type AuditTrail,
    type Failure,
    type Part,
} from '@/types/view';

/** The page's range and filters (`handlers::audit::Filters`). */
type Filters = {
    from: string | null;
    to: string | null;
    kind: AuditKind | null;
    outcome: AuditOutcomeFilter | null;
    purpose: string | null;
    page: number;
};

/** The Audit trail page's props (`handlers::audit::index`). */
type Props = { trail: Part<AuditTrail>; record: Part<AuditSheet> | null; filters: Filters; action: Failure | null };

/** The badge tone of each outcome: a failure the request caused is a warning, the others are faults. */
const tones: Record<AuditOutcome, Tone> = {
    success: 'ok',
    'minor-failure': 'warn',
    'serious-failure': 'bad',
    'major-failure': 'bad',
};

/** The query string of `filters`, with the record whose sheet is open; the first page is left out. */
function query(filters: Filters, record: string | null = null): Record<string, string> {
    return {
        ...(filters.from && filters.to ? { from: filters.from, to: filters.to } : {}),
        ...(filters.kind ? { kind: filters.kind } : {}),
        ...(filters.outcome ? { outcome: filters.outcome } : {}),
        ...(filters.purpose ? { purpose: filters.purpose } : {}),
        ...(filters.page > 1 ? { page: String(filters.page) } : {}),
        ...(record ? { record } : {}),
    };
}

/** The address of `filters`, as a link writes it. */
function address(path: string, filters: Filters, record: string | null = null): string {
    const search = new URLSearchParams(query(filters, record)).toString();
    return search ? `${path}?${search}` : path;
}

/** What a record records, in words: an operator's action by its route or revision, an access by its event. */
function actionOf(row: AuditRow, a: ConsoleMessages['audit']): string {
    if (row.kind === 'operator') {
        if (row.revision) {
            const known = a.revisionEvents[row.revision.event];
            return fill(known ?? a.revisionEvent, { id: row.revision.id, event: row.revision.event });
        }
        return (row.operation ? a.operations[row.operation] : undefined) ?? row.operation ?? row.event;
    }
    return a.events[row.eventCode] ?? row.event;
}

/** A record's outcome as a badge. */
function Outcome({ outcome }: Readonly<{ outcome: AuditOutcome }>) {
    const a = useConsoleMessages().audit;
    return <StatusBadge tone={tones[outcome]}>{a.outcomes[outcome] ?? outcome}</StatusBadge>;
}

/**
 * The columns of the trail; the nodes an access reached sit behind the View menu. A phone keeps the
 * time and the outcome as columns and writes the rest under the time.
 */
function useColumns(filters: Filters): DataTableColumn<AuditRow>[] {
    const a = useConsoleMessages().audit;
    const { moment } = useFormat();
    return [
        {
            id: 'time',
            header: a.time,
            enableSorting: false,
            meta: { oneLine: true },
            cell: ({ row }) => <span className="tabular-nums">{moment(row.original.recorded)}</span>,
        },
        {
            id: 'action',
            header: a.action,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => actionOf(row.original, a),
        },
        {
            id: 'actor',
            header: a.actor,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="wrap-anywhere">{row.original.actor ?? a.unknownActor}</span>,
        },
        {
            id: 'purpose',
            header: a.purpose,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => (
                <span className="inline-flex flex-wrap items-center gap-2 text-muted-foreground">
                    {row.original.purposes.join(', ') || '–'}
                    {row.original.emergency ? <StatusBadge tone="warn">{a.emergency}</StatusBadge> : null}
                </span>
            ),
        },
        {
            id: 'outcome',
            header: a.outcome,
            enableSorting: false,
            meta: { oneLine: true },
            cell: ({ row }) => <Outcome outcome={row.original.outcome} />,
        },
        {
            id: 'record',
            header: a.record,
            enableSorting: false,
            meta: { oneLine: true, phone: 'under' },
            cell: ({ row }) => (
                <AppLink
                    href={address('/audit', filters, row.original.id)}
                    className="font-mono text-xs underline-offset-4 hover:underline"
                >
                    {row.original.id}
                </AppLink>
            ),
        },
        {
            id: 'nodes',
            header: a.nodes,
            enableSorting: false,
            meta: { phone: 'under' },
            cell: ({ row }) => <span className="font-mono text-xs">{row.original.nodes.join(', ') || '–'}</span>,
        },
    ];
}

/** The range and the facets, above the table or above the state that asks for a narrower range. */
function Toolbar({
    filters,
    purposes,
    visit,
}: Readonly<{ filters: Filters; purposes: AuditPurpose[]; visit: (next: Partial<Filters>) => void }>) {
    const a = useConsoleMessages().audit;
    const range: DayRange | null = filters.from && filters.to ? { from: filters.from, to: filters.to } : null;
    const offered =
        filters.purpose && !purposes.some((purpose) => purpose.code === filters.purpose)
            ? [...purposes, { code: filters.purpose, label: filters.purpose }]
            : purposes;
    return (
        <div className="flex flex-wrap items-center gap-2">
            <DataTableDateRange
                title={range ? a.range : a.lastDay}
                value={range}
                onChange={(chosen) => visit({ from: chosen?.from ?? null, to: chosen?.to ?? null, page: 1 })}
                clearLabel={a.clear}
            />
            <DataTableFacet
                title={a.kind}
                options={auditKinds.map((kind) => ({ value: kind, label: a.kinds[kind] ?? kind }))}
                selected={filters.kind ? [filters.kind] : []}
                onChange={(selected) => visit({ kind: (selected.at(-1) as AuditKind | undefined) ?? null, page: 1 })}
                clearLabel={a.clear}
            />
            <DataTableFacet
                title={a.outcome}
                options={auditOutcomeFilters.map((outcome) => ({
                    value: outcome,
                    label: a.outcomeFilters[outcome] ?? outcome,
                }))}
                selected={filters.outcome ? [filters.outcome] : []}
                onChange={(selected) =>
                    visit({ outcome: (selected.at(-1) as AuditOutcomeFilter | undefined) ?? null, page: 1 })
                }
                clearLabel={a.clear}
            />
            {offered.length > 0 ? (
                <DataTableFacet
                    title={a.purpose}
                    options={offered.map((purpose) => ({ value: purpose.code, label: purpose.label }))}
                    selected={filters.purpose ? [filters.purpose] : []}
                    onChange={(selected) => visit({ purpose: selected.at(-1) ?? null, page: 1 })}
                    clearLabel={a.clear}
                />
            ) : null}
        </div>
    );
}

/** The facts of one record, each only when the record names it. */
function useFacts(record: AuditRecordView): Definition[] {
    const a = useConsoleMessages().audit;
    const { number } = useFormat();
    const facts: (Definition | null)[] = [
        {
            id: 'event',
            label: a.event,
            value: record.eventType === record.event ? record.event : `${record.eventType}, ${record.event}`,
        },
        {
            id: 'outcome',
            label: a.outcome,
            value: (
                <span className="flex flex-col items-start gap-1">
                    <Outcome outcome={record.outcome} />
                    {record.outcomeDescription ? (
                        <span className="font-normal text-muted-foreground">{record.outcomeDescription}</span>
                    ) : null}
                </span>
            ),
        },
        record.kind === 'operator' && record.actor
            ? {
                  id: 'operator',
                  label: a.operator,
                  value: record.issuer ? `${record.actor} (${record.issuer})` : record.actor,
              }
            : null,
        record.client ? { id: 'caller', label: a.caller, value: record.client } : null,
        record.roles.length > 0 ? { id: 'roles', label: a.roles, value: record.roles.join(', ') } : null,
        record.organisation ? { id: 'organisation', label: a.organisation, value: record.organisation } : null,
        {
            id: 'purposes',
            label: a.purposes,
            value: (
                <span className="flex flex-wrap items-center gap-2">
                    {record.purposes.join(', ') || a.noPurpose}
                    {record.emergency ? <StatusBadge tone="warn">{a.emergency}</StatusBadge> : null}
                </span>
            ),
        },
        record.storedQuery
            ? { id: 'stored', label: a.storedQuery, value: <code className="text-xs">{record.storedQuery}</code> }
            : null,
        record.delivered === null
            ? null
            : { id: 'delivered', label: a.delivered, value: fill(a.rows, { count: number(record.delivered) }) },
        record.nodes.length > 0
            ? { id: 'nodes', label: a.reached, value: <code className="text-xs">{record.nodes.join(', ')}</code> }
            : null,
        record.operation
            ? { id: 'operation', label: a.operation, value: <code className="text-xs">{record.operation}</code> }
            : null,
        record.site ? { id: 'site', label: a.site, value: record.site } : null,
        record.requestId
            ? { id: 'request', label: a.requestId, value: <code className="text-xs">{record.requestId}</code> }
            : null,
        { id: 'record', label: a.recordId, value: <code className="text-xs">{record.id}</code> },
    ];
    return facts.filter((fact) => fact !== null);
}

/** One record's facts, its query and its JSON. */
function RecordBody({ record, onClose }: Readonly<{ record: AuditRecordView; onClose: () => void }>) {
    const a = useConsoleMessages().audit;
    const { moment } = useFormat();
    const facts = useFacts(record);
    return (
        <>
            <SheetHeader>
                <SheetTitle>
                    {fill(a.sheetTitle, { action: actionOf(record, a), actor: record.actor ?? a.unknownActor })}
                </SheetTitle>
                <SheetDescription>{moment(record.recorded)}</SheetDescription>
            </SheetHeader>
            <div
                role="region"
                aria-label={a.sheetFacts}
                tabIndex={0}
                className="flex flex-col gap-4 overflow-y-auto px-4"
            >
                <DefinitionList items={facts} />
                <p className="text-xs text-muted-foreground">{a.letOut}</p>
            </div>
            <SheetFooter className="flex-row flex-wrap">
                {record.kind === 'access' && record.requestId ? (
                    <Link href={`/queries/${record.requestId}`} className={buttonVariants({ variant: 'outline' })}>
                        {a.openQuery}
                    </Link>
                ) : null}
                <CopyButton text={record.json} label={a.copyJson} />
                <Button variant="ghost" className="ml-auto" onClick={onClose}>
                    {a.close}
                </Button>
            </SheetFooter>
        </>
    );
}

/** The sheet of the record the address names, read on the server, or why it could not be read. */
function RecordSheet({ record, onClose }: Readonly<{ record: Part<AuditSheet> | null; onClose: () => void }>) {
    const a = useConsoleMessages().audit;
    return (
        <Sheet open={record !== null} onOpenChange={(open) => (open ? undefined : onClose())}>
            <SheetContent side="right" size="md">
                {record === null ? null : record.state === 'failed' ? (
                    <>
                        <SheetHeader>
                            <SheetTitle>{a.recordFailed}</SheetTitle>
                        </SheetHeader>
                        <div className="px-4">
                            <FailureNote failure={record.failure} />
                        </div>
                    </>
                ) : record.value.state === 'not-kept' ? (
                    <SheetHeader>
                        <SheetTitle>{a.notKept}</SheetTitle>
                        <SheetDescription>
                            {record.value.destination === 'log' ? a.notKeptLog : a.notKeptOff}
                        </SheetDescription>
                    </SheetHeader>
                ) : (
                    <RecordBody record={record.value.record} onClose={onClose} />
                )}
            </SheetContent>
        </Sheet>
    );
}

/** The trail the gateway reads back from its audit record repository, newest first, with one record's sheet. */
export default function AuditIndex({ trail, record, filters, action }: Readonly<Props>) {
    const a = useConsoleMessages().audit;
    const { number } = useFormat();
    const columns = useColumns(filters);

    const visit = (next: Partial<Filters>) => {
        router.get('/audit', query({ ...filters, ...next }), { preserveState: true });
    };
    const close = () => router.get('/audit', query(filters), { preserveState: true, preserveScroll: true });
    const filtered = filters.kind !== null || filters.outcome !== null || filters.purpose !== null;
    const kept = trail.state === 'read' && trail.value.state === 'kept' ? trail.value : null;

    return (
        <>
            <Head title={a.title} />
            <PageHeader
                title={a.title}
                description={a.line}
                primary={
                    kept && kept.total > 0 ? (
                        <a
                            href={address('/audit/export', { ...filters, page: 1 })}
                            download
                            className={buttonVariants()}
                        >
                            <DownloadIcon aria-hidden="true" />
                            {a.export}
                        </a>
                    ) : undefined
                }
            />
            {action ? (
                <section aria-label={a.exportFailed} className="flex flex-col gap-2">
                    <p className="text-sm font-medium">{a.exportFailed}</p>
                    <FailureNote failure={action} />
                </section>
            ) : null}
            {trail.state === 'failed' ? (
                <FailureNote failure={trail.failure} />
            ) : trail.value.state === 'not-kept' ? (
                <EmptyState
                    icon={<ScrollTextIcon aria-hidden="true" />}
                    title={a.notKept}
                    description={trail.value.destination === 'log' ? a.notKeptLog : a.notKeptOff}
                />
            ) : trail.value.state === 'too-many' ? (
                <div className="flex flex-col gap-4">
                    <Toolbar filters={filters} purposes={[]} visit={visit} />
                    <EmptyState
                        icon={<CalendarRangeIcon aria-hidden="true" />}
                        title={fill(a.tooMany, { limit: number(trail.value.limit) })}
                        description={a.tooManyLine}
                    />
                </div>
            ) : (
                <DataTable
                    caption={fill(a.caption, { count: number(trail.value.total) })}
                    columns={columns}
                    rows={trail.value.rows}
                    rowId={(row) => row.id}
                    page={{ index: filters.page - 1, size: 25, total: trail.value.total }}
                    sorting={[]}
                    onSortingChange={() => undefined}
                    onPageChange={({ index }) => visit({ page: index + 1 })}
                    optionalColumns={['nodes']}
                    rowActions={(row) => [
                        { id: 'open', label: a.openRecord, href: address('/audit', filters, row.id) },
                    ]}
                    empty={
                        <EmptyState
                            icon={<ScrollTextIcon aria-hidden="true" />}
                            title={filtered ? a.noneFound : a.empty}
                            description={filtered ? undefined : a.emptyLine}
                        />
                    }
                    filters={<Toolbar filters={filters} purposes={trail.value.purposes} visit={visit} />}
                />
            )}
            <RecordSheet record={record} onClose={close} />
        </>
    );
}

AuditIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'audit' }] });
