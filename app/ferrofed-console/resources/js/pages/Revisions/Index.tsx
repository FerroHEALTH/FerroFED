// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    ConfirmDialog,
    DataTable,
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
    Field,
    FieldDescription,
    FieldLabel,
    FileDropzone,
    Input,
    PageHeader,
    StatusBadge,
    useFormat,
    useIsMobile,
    type DataTableColumn,
    type Tone,
} from '@ferrohealth/ui';
import { Head, Link, router } from '@inertiajs/react';
import { DownloadIcon, HistoryIcon, TriangleAlertIcon, UploadIcon } from 'lucide-react';
import { useEffect, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type {
    Failure,
    OpenedRevision,
    Part,
    RevisionHistory,
    RevisionRow,
    RevisionStanding,
    RevisionState,
    Saver,
} from '@/types/view';

type Props = {
    standing: Part<RevisionStanding>;
    history: Part<RevisionHistory>;
    opened: Part<OpenedRevision> | null;
    page: number;
    action: Failure | null;
};

/** The most bytes of TOML the gateway imports. */
const IMPORT_LIMIT = 1_048_576;

/** The tone each state is drawn in. */
const stateTones: Record<RevisionState, Tone> = {
    awaiting: 'warn',
    running: 'ok',
    notApplied: 'info',
    earlier: 'neutral',
};

/** Who saved a revision, in words. */
function useSaver(): (saver: Saver) => string {
    const r = useConsoleMessages().revisions;
    return (saver) => (saver.kind === 'operator' ? saver.subject : (r.authors[saver.kind] ?? saver.kind));
}

/** Where a revision came from, in words, naming the revision a rollback restores. */
function useOrigin(): (row: RevisionRow) => string {
    const r = useConsoleMessages().revisions;
    return (row) =>
        row.restores === null ? (r.origins[row.origin] ?? row.origin) : fill(r.restores, { revision: row.restores });
}

/** The seconds left to confirm, counted down once a second from the read. */
function useCountdown(seconds: number): number {
    const [left, setLeft] = useState(seconds);
    useEffect(() => {
        setLeft(seconds);
        const timer = window.setInterval(() => setLeft((now) => Math.max(0, now - 1)), 1000);
        return () => window.clearInterval(timer);
    }, [seconds]);
    return left;
}

/** `seconds` as minutes and seconds, `1:26`. */
function clock(seconds: number): string {
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
}

/** The running revision waiting for its confirmation, with Confirm and Roll back. */
function Awaiting({
    standing,
    onRollBack,
}: Readonly<{
    standing: RevisionStanding & { awaiting: NonNullable<RevisionStanding['awaiting']> };
    onRollBack: () => void;
}>) {
    const r = useConsoleMessages().revisions;
    const left = useCountdown(standing.awaiting.secondsLeft);
    const [busy, setBusy] = useState(false);
    const resources = standing.awaiting.resources.join(', ');
    return (
        <Alert>
            <TriangleAlertIcon aria-hidden="true" />
            <AlertTitle>{fill(r.awaitingTitle, { revision: standing.current ?? '' })}</AlertTitle>
            <AlertDescription className="flex flex-col gap-3">
                <span>
                    {left > 0
                        ? fill(r.awaitingLine, { resources, left: clock(left) })
                        : fill(r.awaitingPast, { resources })}
                </span>
                <span className="flex flex-wrap gap-2">
                    <Button
                        disabled={busy}
                        onClick={() =>
                            router.post(
                                `/revisions/${standing.current}/confirm`,
                                {},
                                { onStart: () => setBusy(true), onFinish: () => setBusy(false) },
                            )
                        }
                    >
                        {r.confirm}
                    </Button>
                    {standing.previous === null ? null : (
                        <Button variant="outline" disabled={busy} onClick={onRollBack}>
                            {r.rollBack}
                        </Button>
                    )}
                </span>
            </AlertDescription>
        </Alert>
    );
}

/** The newest revision, saved and not applied, with what it needs and Apply. */
function NotApplied({ review }: Readonly<{ review: NonNullable<RevisionStanding['review']> }>) {
    const r = useConsoleMessages().revisions;
    const [busy, setBusy] = useState(false);
    const post = (action: 'apply' | 'approve') =>
        router.post(
            `/revisions/${review.revision}/${action}`,
            {},
            { onStart: () => setBusy(true), onFinish: () => setBusy(false) },
        );
    const waits = review.approval.length > 0 && !review.approved;
    return (
        <Alert>
            <HistoryIcon aria-hidden="true" />
            <AlertTitle>{fill(r.notAppliedTitle, { revision: review.revision })}</AlertTitle>
            <AlertDescription className="flex flex-col gap-3">
                <span>{r.notAppliedLine}</span>
                {review.approval.length > 0 ? (
                    <span>
                        {review.approved ? r.approved : fill(r.needsApproval, { sections: review.approval.join(', ') })}
                    </span>
                ) : null}
                {review.confirms.length > 0 ? (
                    <span>{fill(r.confirmsAfter, { resources: review.confirms.join(', ') })}</span>
                ) : null}
                <span className="flex flex-wrap gap-2">
                    <Button disabled={busy || waits} onClick={() => post('apply')}>
                        {r.apply}
                    </Button>
                    {waits ? (
                        <Button variant="outline" disabled={busy} onClick={() => post('approve')}>
                            {r.approve}
                        </Button>
                    ) : null}
                </span>
            </AlertDescription>
        </Alert>
    );
}

/** What the replica's own standing adds: a refused revision, a lag, and keys that wait for a start. */
function ReplicaNotes({ standing }: Readonly<{ standing: RevisionStanding }>) {
    const r = useConsoleMessages().revisions;
    const notes = [
        standing.refused === null ? null : fill(r.refused, { revision: standing.refused }),
        standing.inStep ? null : r.notInStep,
        standing.needsRestart.length === 0 ? null : fill(r.needsRestart, { keys: standing.needsRestart.join(', ') }),
    ].filter((note): note is string => note !== null);
    if (notes.length === 0) return null;
    return (
        <ul className="flex flex-col gap-1 text-sm text-muted-foreground">
            {notes.map((note) => (
                <li key={note}>{note}</li>
            ))}
        </ul>
    );
}

/**
 * The history's columns: number, origin, reason, author and state. On a phone the origin is written
 * under the reason, so the state and the row menu fit the screen.
 */
function useColumns(page: number): DataTableColumn<RevisionRow>[] {
    const r = useConsoleMessages().revisions;
    const saver = useSaver();
    const origin = useOrigin();
    const mobile = useIsMobile();
    const columns: DataTableColumn<RevisionRow>[] = [
        {
            id: 'id',
            header: r.revision,
            enableSorting: false,
            cell: ({ row }) => (
                <Link
                    href={`/revisions?revision=${row.original.id}${page > 1 ? `&page=${page}` : ''}`}
                    className="font-mono underline-offset-4 hover:underline"
                    preserveScroll
                >
                    {row.original.id}
                </Link>
            ),
        },
        { id: 'origin', header: r.origin, enableSorting: false, cell: ({ row }) => origin(row.original) },
        {
            id: 'reason',
            header: r.reason,
            enableSorting: false,
            cell: ({ row }) => (
                <span className="flex min-w-24 flex-col whitespace-normal">
                    <span className="line-clamp-2">{row.original.reason}</span>
                    {mobile ? <span className="text-xs text-muted-foreground">{origin(row.original)}</span> : null}
                </span>
            ),
        },
        {
            id: 'author',
            header: r.author,
            enableSorting: false,
            cell: ({ row }) => <span className="text-muted-foreground">{saver(row.original.author)}</span>,
        },
        {
            id: 'state',
            header: r.state,
            enableSorting: false,
            cell: ({ row }) => (
                <StatusBadge tone={stateTones[row.original.state]} className="h-auto whitespace-normal text-left">
                    {r.states[row.original.state] ?? row.original.state}
                </StatusBadge>
            ),
        },
    ];
    return mobile ? columns.filter((column) => column.id !== 'origin') : columns;
}

/** The opened revision: who saved it, when and why, the keys it changes, and its TOML. */
function OpenedCard({
    opened,
    standing,
    onRollBack,
}: Readonly<{ opened: OpenedRevision; standing: RevisionStanding | null; onRollBack: () => void }>) {
    const r = useConsoleMessages().revisions;
    const { moment } = useFormat();
    const saver = useSaver();
    const origin = useOrigin();
    const { revision, changes } = opened;
    const canRollBack =
        standing !== null && standing.current === revision.id && standing.previous !== null && !standing.awaiting;
    return (
        <Card className="h-fit">
            <CardHeader>
                <CardTitle>
                    <h2 className="text-base font-semibold">
                        {revision.base === null
                            ? fill(r.openedFirst, { revision: revision.id })
                            : fill(r.openedTitle, { revision: revision.id, base: revision.base })}
                    </h2>
                </CardTitle>
                <CardDescription>
                    {[moment(revision.at), saver(revision.author), origin(revision)].join(' · ')}
                </CardDescription>
            </CardHeader>
            <CardContent className="flex flex-col gap-4">
                <p className="text-sm">{revision.reason}</p>
                {revision.base === null ? (
                    <p className="text-sm text-muted-foreground">{r.firstChanges}</p>
                ) : changes.length === 0 ? (
                    <p className="text-sm text-muted-foreground">{r.noChanges}</p>
                ) : (
                    <ul className="flex flex-col gap-1 rounded-md bg-muted p-3 font-mono text-xs break-all">
                        {changes.map((change) => (
                            <li key={change.key} className="flex flex-col gap-0.5">
                                {change.from === null ? null : (
                                    <span className="text-bad">
                                        - {change.key} = {change.from}
                                    </span>
                                )}
                                {change.to === null ? null : (
                                    <span className="text-ok">
                                        + {change.key} = {change.to}
                                    </span>
                                )}
                            </li>
                        ))}
                    </ul>
                )}
                <div className="flex flex-wrap gap-2">
                    <a
                        href={`/revisions/${revision.id}/export`}
                        download
                        className={buttonVariants({ variant: 'outline' })}
                    >
                        <DownloadIcon aria-hidden="true" />
                        {r.downloadToml}
                    </a>
                    {canRollBack ? (
                        <Button variant="outline" onClick={onRollBack}>
                            {r.rollBack}
                        </Button>
                    ) : null}
                </div>
            </CardContent>
        </Card>
    );
}

/** The rollback of the running revision to the one before it, with the operator's reason. */
function RollBackDialog({
    open,
    onOpenChange,
    standing,
}: Readonly<{ open: boolean; onOpenChange: (open: boolean) => void; standing: RevisionStanding }>) {
    const r = useConsoleMessages().revisions;
    const [reason, setReason] = useState('');
    const [busy, setBusy] = useState(false);
    return (
        <ConfirmDialog
            open={open}
            onOpenChange={onOpenChange}
            destructive
            processing={busy}
            title={fill(r.rollBackTitle, { revision: standing.previous ?? '' })}
            description={fill(r.rollBackLine, { revision: standing.previous ?? '', current: standing.current ?? '' })}
            confirmLabel={r.rollBack}
            onConfirm={() => {
                if (reason.trim() === '') return;
                router.post(
                    '/revisions/rollback',
                    { current: standing.current, reason: reason.trim() },
                    {
                        onStart: () => setBusy(true),
                        onFinish: () => setBusy(false),
                        onSuccess: () => onOpenChange(false),
                    },
                );
            }}
        >
            <Field>
                <FieldLabel htmlFor="rollback-reason">{r.rollBackReason}</FieldLabel>
                <Input
                    id="rollback-reason"
                    value={reason}
                    maxLength={1000}
                    required
                    autoComplete="off"
                    onChange={(event) => setReason(event.target.value)}
                />
                <FieldDescription>{r.rollBackHint}</FieldDescription>
            </Field>
        </ConfirmDialog>
    );
}

/** The import of a TOML file as a revision on the newest one, not applied. */
function ImportDialog({
    open,
    onOpenChange,
    base,
}: Readonly<{ open: boolean; onOpenChange: (open: boolean) => void; base: number | null }>) {
    const r = useConsoleMessages().revisions;
    const [file, setFile] = useState<File | null>(null);
    const [reason, setReason] = useState('');
    const [busy, setBusy] = useState(false);
    const tooLarge = file !== null && file.size > IMPORT_LIMIT;
    const save = async () => {
        if (file === null || tooLarge || reason.trim() === '') return;
        const toml = await file.text();
        router.post(
            '/revisions/import',
            { base, reason: reason.trim(), toml },
            {
                onStart: () => setBusy(true),
                onFinish: () => setBusy(false),
                onSuccess: () => {
                    setFile(null);
                    setReason('');
                    onOpenChange(false);
                },
            },
        );
    };
    return (
        <Dialog open={open} onOpenChange={onOpenChange}>
            <DialogContent>
                <DialogHeader>
                    <DialogTitle>{r.importTitle}</DialogTitle>
                    <DialogDescription>
                        {base === null ? r.importLineFirst : fill(r.importLine, { base })}
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="flex flex-col gap-4"
                    onSubmit={(event) => {
                        event.preventDefault();
                        void save();
                    }}
                >
                    <FileDropzone
                        label={r.importFile}
                        description={r.importDrop}
                        accept=".toml,application/toml,text/plain"
                        file={file}
                        onChange={setFile}
                        error={tooLarge ? r.importTooLarge : undefined}
                    />
                    <Field>
                        <FieldLabel htmlFor="import-reason">{r.importReason}</FieldLabel>
                        <Input
                            id="import-reason"
                            value={reason}
                            maxLength={1000}
                            required
                            autoComplete="off"
                            onChange={(event) => setReason(event.target.value)}
                        />
                        <FieldDescription>{r.importNext}</FieldDescription>
                    </Field>
                    <DialogFooter>
                        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                            {r.cancel}
                        </Button>
                        <Button type="submit" disabled={busy || file === null || tooLarge || reason.trim() === ''}>
                            {r.importSave}
                        </Button>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    );
}

/** The configuration revisions: where the running one stands, the history and the opened revision. */
export default function RevisionsIndex({ standing, history, opened, page, action }: Readonly<Props>) {
    const r = useConsoleMessages().revisions;
    const { number } = useFormat();
    const columns = useColumns(page);
    const [rollingBack, setRollingBack] = useState(false);
    const [importing, setImporting] = useState(false);
    const read = standing.state === 'read' ? standing.value : null;

    return (
        <>
            <Head title={r.title} />
            <PageHeader
                title={r.title}
                description={r.line}
                secondary={
                    read === null ? null : (
                        <Button variant="outline" onClick={() => setImporting(true)}>
                            <UploadIcon aria-hidden="true" />
                            {r.import}
                        </Button>
                    )
                }
            />
            {action ? <FailureNote failure={action} /> : null}
            {standing.state === 'failed' ? <FailureNote failure={standing.failure} /> : null}
            {read?.awaiting ? (
                <Awaiting standing={{ ...read, awaiting: read.awaiting }} onRollBack={() => setRollingBack(true)} />
            ) : null}
            {read?.review ? <NotApplied review={read.review} /> : null}
            {read ? <ReplicaNotes standing={read} /> : null}
            <div className="grid gap-6 lg:grid-cols-[minmax(0,3fr)_minmax(18rem,2fr)]">
                <section className="flex min-w-0 flex-col gap-4" aria-label={r.history}>
                    {history.state === 'failed' ? (
                        <FailureNote failure={history.failure} />
                    ) : (
                        <DataTable
                            caption={fill(r.historyCaption, { count: number(history.value.total) })}
                            columns={columns}
                            rows={history.value.rows}
                            rowId={(row) => String(row.id)}
                            page={{ index: page - 1, size: 25, total: history.value.total }}
                            sorting={[]}
                            onSortingChange={() => undefined}
                            onPageChange={({ index }) =>
                                router.get('/revisions', index > 0 ? { page: String(index + 1) } : {}, {
                                    preserveState: true,
                                })
                            }
                            optionalColumns={['author']}
                            rowActions={(row) => [
                                {
                                    id: 'open',
                                    label: r.open,
                                    href: `/revisions?revision=${row.id}${page > 1 ? `&page=${page}` : ''}`,
                                },
                                { id: 'download', label: r.downloadToml, href: `/revisions/${row.id}/export` },
                            ]}
                            empty={
                                <div className="flex flex-col items-center gap-2 py-8 text-center">
                                    <HistoryIcon aria-hidden="true" className="size-6 text-muted-foreground" />
                                    <p className="font-medium">{r.empty}</p>
                                    <p className="text-sm text-muted-foreground">{r.emptyLine}</p>
                                </div>
                            }
                        />
                    )}
                </section>
                {opened === null ? null : opened.state === 'failed' ? (
                    <FailureNote failure={opened.failure} />
                ) : (
                    <OpenedCard opened={opened.value} standing={read} onRollBack={() => setRollingBack(true)} />
                )}
            </div>
            {read ? <RollBackDialog open={rollingBack} onOpenChange={setRollingBack} standing={read} /> : null}
            {read ? <ImportDialog open={importing} onOpenChange={setImporting} base={read.head} /> : null}
        </>
    );
}

RevisionsIndex.layout = (): FrameProps => ({
    crumbs: [{ nav: 'configuration', href: '/revisions' }, { nav: 'revisions' }],
});
