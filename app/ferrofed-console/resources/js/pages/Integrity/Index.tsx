// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    Button,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    ConfirmDialog,
    Item,
    ItemActions,
    ItemContent,
    ItemDescription,
    ItemGroup,
    ItemTitle,
    PageHeader,
    Progress,
    StatusBadge,
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    buttonVariants,
    toast,
    useFormat,
    useLocale,
} from '@ferrohealth/ui';
import { Head, Link, router, usePage } from '@inertiajs/react';
import { CircleAlertIcon } from 'lucide-react';
import { useEffect, useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { ReasonField } from '@/components/OrganisationChanges';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Cleared, Clearer, Failure, Incident, Integrity, Part } from '@/types/view';

/** The Integrity page's props (`handlers::integrity::index`). */
type Props = { integrity: Part<Integrity>; cleared: Cleared | null; action: Failure | null };

/** The members an incident names, nodes first. */
function membersOf(incident: Incident): string[] {
    return [...incident.nodes, ...incident.endpoints];
}

/** The incident the address asks to clear, `?clear=<sequence>`, as a row's Clear does. */
function askedClear(url: string): number | null {
    const asked = Number(new URLSearchParams(url.split('?')[1] ?? '').get('clear'));
    return Number.isInteger(asked) && asked > 0 ? asked : null;
}

/** What a clear the operator just made forgot, in the words of its toast. */
function useClearedWords(cleared: Cleared | null): string | null {
    const i = useConsoleMessages().integrity;
    if (!cleared) return null;
    return cleared.held === 'nothing'
        ? fill(i.clearedNothing, { sequence: cleared.sequence })
        : fill(i.cleared, { sequence: cleared.sequence, members: cleared.claimants.join(', ') });
}

/** One open incident: what it is, the members it names, when, and the action that deals with it. */
function OpenIncident({ incident, onClear }: Readonly<{ incident: Incident; onClear: () => void }>) {
    const t = useConsoleMessages();
    const i = t.integrity;
    const { moment } = useFormat();
    const node = incident.nodes[0];
    const meta = [
        fill(i.incidentNumber, { sequence: incident.sequence }),
        incident.detection ? (i.detection[incident.detection] ?? incident.detection) : null,
        incident.creatingSystemId ? fill(i.creatingSystem, { system: incident.creatingSystemId }) : null,
        moment(incident.at),
    ].filter((part) => part !== null);
    return (
        <Item role="listitem" variant="outline" className="items-start sm:items-center">
            <ItemContent className="gap-2">
                <ItemTitle className="flex flex-wrap items-center gap-2">
                    <StatusBadge tone="warn" className="h-auto max-w-full whitespace-normal text-left">
                        {t.incidents[incident.kind] ?? incident.kind}
                    </StatusBadge>
                </ItemTitle>
                {i.explain[incident.kind] ? (
                    <ItemDescription className="line-clamp-none">{i.explain[incident.kind]}</ItemDescription>
                ) : null}
                <span className="flex flex-wrap items-center gap-2">
                    {membersOf(incident).map((member) => (
                        <span key={member} className="rounded-md border px-2 py-0.5 font-mono text-xs">
                            {member}
                        </span>
                    ))}
                </span>
                <span className="text-xs text-muted-foreground">{meta.join(' · ')}</span>
            </ItemContent>
            <ItemActions>
                {incident.clearable ? (
                    <Button variant="outline" onClick={onClear}>
                        {i.clear}
                    </Button>
                ) : node ? (
                    <Link href={`/nodes/${node}`} className={buttonVariants({ variant: 'outline' })}>
                        {i.openNode}
                    </Link>
                ) : null}
            </ItemActions>
        </Item>
    );
}

/** Who made a clear, in words. */
function useClearerName(by: Clearer): string {
    const i = useConsoleMessages().integrity;
    switch (by.kind) {
        case 'operator':
            return by.subject;
        case 'loopback':
            return i.loopback;
        case 'other':
            return i.someone;
    }
}

/** One cleared collision as a row of the Resolved table. */
function ResolvedRow({ resolution }: Readonly<{ resolution: Integrity['resolved'][number] }>) {
    const t = useConsoleMessages();
    const i = t.integrity;
    const { moment } = useFormat();
    const who = useClearerName(resolution.by);
    return (
        <TableRow>
            <TableCell className="font-mono text-sm">
                {resolution.incidents.map((sequence) => `#${sequence}`).join(', ') || '–'}
            </TableCell>
            <TableCell className="hidden sm:table-cell">
                {resolution.kinds.map((kind) => t.incidents[kind] ?? kind).join(', ') || '–'}
            </TableCell>
            <TableCell oneLine className="hidden text-muted-foreground md:table-cell">
                {moment(resolution.at)}
            </TableCell>
            <TableCell>
                <span className="flex flex-col gap-0.5">
                    <span>{fill(i.clearedBy, { who })}</span>
                    <span className="text-xs text-muted-foreground">{resolution.reason}</span>
                    <span className="text-xs text-muted-foreground md:hidden">{moment(resolution.at)}</span>
                </span>
            </TableCell>
        </TableRow>
    );
}

/** The confirmation that clears a collision on the replica that answers, with its reason. */
function ClearDialog({
    incident,
    replica,
    onOpenChange,
}: Readonly<{ incident: Incident | null; replica: string; onOpenChange: (open: boolean) => void }>) {
    const i = useConsoleMessages().integrity;
    const locale = useLocale();
    const [reason, setReason] = useState('');
    const [clearing, setClearing] = useState(false);
    const clear = () => {
        if (!incident || reason.trim() === '') return;
        router.post(
            `/integrity/${incident.sequence}/clear`,
            { reason },
            {
                onStart: () => setClearing(true),
                onFinish: () => setClearing(false),
                onSuccess: () => onOpenChange(false),
            },
        );
    };
    return (
        <ConfirmDialog
            open={incident !== null}
            onOpenChange={onOpenChange}
            title={fill(i.clearTitle, { sequence: incident?.sequence ?? '' })}
            description={fill(i.clearLine, {
                members: incident
                    ? new Intl.ListFormat(locale, { type: 'conjunction' }).format(membersOf(incident))
                    : '',
                replica,
            })}
            confirmLabel={i.clearConfirm}
            onConfirm={clear}
            processing={clearing || reason.trim() === ''}
        >
            <ReasonField id="clear-incident-reason" value={reason} onChange={setReason} hint={i.reasonHint} />
            <p className="text-sm text-muted-foreground">{fill(i.clearReplica, { replica })}</p>
        </ConfirmDialog>
    );
}

/** The integrity incidents the replica keeps: the open ones with their action, the resolved ones and each kind's count. */
export default function IntegrityIndex({ integrity, cleared, action }: Readonly<Props>) {
    const t = useConsoleMessages();
    const i = t.integrity;
    const { number, moment } = useFormat();
    const { url } = usePage();
    const words = useClearedWords(cleared);
    useEffect(() => {
        if (words) toast.success(words);
    }, [words]);
    const value = integrity.state === 'read' ? integrity.value : null;
    const [clearing, setClearing] = useState<number | null>(() => askedClear(url));
    const asked = value?.open.find((incident) => incident.clearable && incident.sequence === clearing) ?? null;
    const replica = value?.replica ?? null;
    const since = value?.started ? moment(value.started) : null;
    const line = replica ? fill(since ? i.lineSince : i.line, { replica, since: since ?? '' }) : i.lineUnknown;
    const most = Math.max(1, ...(value?.counts.map((count) => count.count) ?? []));

    return (
        <>
            <Head title={i.title} />
            <PageHeader title={i.title} description={line} />
            {action ? (
                action.kind === 'noAdmin' ? (
                    <Alert className="mb-4">
                        <CircleAlertIcon aria-hidden="true" />
                        <AlertTitle>{i.clearFailed}</AlertTitle>
                        <AlertDescription>{i.noAdminClear}</AlertDescription>
                    </Alert>
                ) : (
                    <div className="mb-4">
                        <FailureNote failure={action} />
                    </div>
                )
            ) : null}
            {integrity.state === 'failed' ? (
                <FailureNote failure={integrity.failure} />
            ) : (
                <div className="grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
                    <section className="flex min-w-0 flex-col gap-4" aria-labelledby="integrity-open">
                        <h2 id="integrity-open" className="text-base font-semibold">
                            {i.open}
                        </h2>
                        {integrity.value.unlisted.length > 0 ? (
                            <Alert>
                                <CircleAlertIcon aria-hidden="true" />
                                <AlertTitle>{i.unlisted}</AlertTitle>
                                <AlertDescription>
                                    <p>{i.unlistedLine}</p>
                                    <ul className="list-disc pl-5">
                                        {integrity.value.unlisted.map((counted) => (
                                            <li key={counted.kind}>
                                                {fill(i.unlistedKind, {
                                                    kind: t.incidents[counted.kind] ?? counted.kind,
                                                    count: number(counted.count),
                                                })}
                                            </li>
                                        ))}
                                    </ul>
                                </AlertDescription>
                            </Alert>
                        ) : null}
                        {integrity.value.open.length === 0 ? (
                            <p className="text-sm text-muted-foreground">{i.noneOpen}</p>
                        ) : (
                            <ItemGroup className="gap-3">
                                {integrity.value.open.map((incident) => (
                                    <OpenIncident
                                        key={incident.sequence}
                                        incident={incident}
                                        onClear={() => setClearing(incident.sequence)}
                                    />
                                ))}
                            </ItemGroup>
                        )}
                        <h2 className="text-base font-semibold">{i.resolved}</h2>
                        <Card>
                            <CardContent>
                                {integrity.value.resolved.length === 0 ? (
                                    <p className="text-sm text-muted-foreground">{i.noneResolved}</p>
                                ) : (
                                    <Table>
                                        <TableCaption className="sr-only">{i.resolvedCaption}</TableCaption>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>{i.incident}</TableHead>
                                                <TableHead className="hidden sm:table-cell">{i.kind}</TableHead>
                                                <TableHead className="hidden md:table-cell">{i.resolvedAt}</TableHead>
                                                <TableHead>{i.how}</TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {integrity.value.resolved.map((resolution) => (
                                                <ResolvedRow
                                                    key={`${resolution.at}-${resolution.incidents.join('-')}`}
                                                    resolution={resolution}
                                                />
                                            ))}
                                        </TableBody>
                                    </Table>
                                )}
                            </CardContent>
                        </Card>
                    </section>
                    <Card className="h-fit">
                        <CardHeader>
                            <CardTitle>
                                <h2 className="text-base font-semibold">{i.counts}</h2>
                            </CardTitle>
                        </CardHeader>
                        <CardContent className="flex flex-col gap-4">
                            {integrity.value.counts.every((count) => count.count === 0) ? (
                                <p className="text-sm text-muted-foreground">{i.noCounts}</p>
                            ) : (
                                integrity.value.counts.map((count) => {
                                    const label = t.incidents[count.kind] ?? count.kind;
                                    return (
                                        <div key={count.kind} className="flex flex-col gap-1.5">
                                            <span className="flex gap-2 text-sm">
                                                <span>{label}</span>
                                                <span className="ml-auto font-medium tabular-nums">
                                                    {number(count.count)}
                                                </span>
                                            </span>
                                            <Progress value={(count.count / most) * 100} aria-label={label} />
                                        </div>
                                    );
                                })
                            )}
                        </CardContent>
                    </Card>
                </div>
            )}
            <ClearDialog
                incident={asked}
                replica={replica ?? '–'}
                onOpenChange={(open) => (open ? undefined : setClearing(null))}
            />
        </>
    );
}

IntegrityIndex.layout = (): FrameProps => ({ crumbs: [{ nav: 'integrity' }] });
