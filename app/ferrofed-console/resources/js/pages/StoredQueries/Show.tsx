// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    ConfirmDialog,
    CopyButton,
    EmptyState,
    PageHeader,
    StatusBadge,
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    useFormat,
    type MenuAction,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps } from '@inertiajs/react';
import { FileCodeIcon, TriangleAlertIcon } from 'lucide-react';
import { useState } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis } from '@/lib/queries';
import { parametersOf } from '@/lib/stored';
import type { Failure, Part, StoredCopies, StoredCopy, StoredDetail, StoredOffers } from '@/types/view';

/** A stored query's props (`handlers::stored_queries::show`). */
type Props = {
    name: string;
    detail: Part<StoredDetail | null>;
    shown: string | null;
    copies: Part<StoredCopies> | null;
    offers: Part<StoredOffers>;
    action: Failure | null;
};

/** Whether a member holds the version as the registry does. */
const holds = (copy: StoredCopy) => copy.status === 'active';

/** Each member's copy of the version shown. */
function Distribution({ copies, version }: Readonly<{ copies: StoredCopies; version: string }>) {
    const t = useConsoleMessages();
    const s = t.stored;
    const { number } = useFormat();
    return (
        <Table>
            <TableCaption className="sr-only">{fill(s.distributionLine, { version })}</TableCaption>
            <TableHeader>
                <TableRow>
                    <TableHead>{s.endpoint}</TableHead>
                    <TableHead className="hidden sm:table-cell">{s.organisation}</TableHead>
                    <TableHead>{fill(s.holds, { version })}</TableHead>
                    <TableHead className="text-right">{s.answered}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {copies.members.map((copy) => (
                    <TableRow key={copy.endpoint}>
                        <TableCell className="font-mono text-sm">{copy.endpoint}</TableCell>
                        <TableCell className="hidden sm:table-cell">{copy.organisation ?? '–'}</TableCell>
                        <TableCell oneLine>
                            <StatusBadge tone={holds(copy) ? 'ok' : 'bad'}>
                                {(holds(copy) ? s.copyStates.active : s.copyStates[copy.code ?? '']) ??
                                    t.endpointStatus[copy.status] ??
                                    copy.status}
                            </StatusBadge>
                        </TableCell>
                        <TableCell oneLine className="text-right tabular-nums">
                            {copy.latencyMs === null ? '–' : millis(copy.latencyMs, number)}
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** One stored query: the AQL of a version, every version, and each member's copy. */
export default function StoredQueriesShow({ name, detail, shown, copies, offers, action }: Readonly<Props>) {
    const t = useConsoleMessages();
    const s = t.stored;
    const { moment } = useFormat();
    const [confirming, setConfirming] = useState(false);
    const [sending, setSending] = useState(false);
    setLayoutProps({ crumbs: [{ nav: 'storedQueries', href: '/stored-queries' }, { title: name }] });

    if (detail.state === 'failed' || detail.value === null) {
        return (
            <>
                <Head title={name} />
                <PageHeader title={name} />
                {detail.state === 'failed' ? (
                    <FailureNote failure={detail.failure} />
                ) : (
                    <EmptyState icon={<FileCodeIcon aria-hidden="true" />} title={s.unknown} />
                )}
            </>
        );
    }
    const query = detail.value;
    const version = query.versions.find((held) => held.version === shown) ?? query.versions[0];
    if (!version) return null;
    const offered = offers.state === 'read' ? offers.value : null;
    const missing = copies?.state === 'read' ? copies.value.members.filter((copy) => !holds(copy)) : [];
    const parameters = parametersOf(version.aql);
    const sendAgain = () => {
        router.post(
            `/stored-queries/${query.name}/${version.version}/send-again`,
            {},
            { onStart: () => setSending(true), onFinish: () => setSending(false) },
        );
        setConfirming(false);
    };
    const runHref = `/queries/run?${new URLSearchParams({ name: query.name, version: version.version }).toString()}`;
    const more: MenuAction[] = [
        ...(query.owner === 'store'
            ? [
                  {
                      id: 'new',
                      label: s.newVersion,
                      href: `/stored-queries/new?${new URLSearchParams({ name: query.name }).toString()}`,
                  },
              ]
            : []),
        { id: 'runs', label: s.runs, href: `/queries?${new URLSearchParams({ search: query.name }).toString()}` },
    ];

    return (
        <>
            <Head title={query.name} />
            <PageHeader
                title={query.name}
                description={fill(s.showLine, {
                    version: version.version,
                    count: query.versions.length,
                    owner: s.ownerLines[query.owner] ?? query.owner,
                })}
                primary={
                    <Link href={runHref} className={buttonVariants()}>
                        {s.run}
                    </Link>
                }
                secondary={
                    offered?.fanOut ? (
                        <Button
                            variant="outline"
                            disabled={!offered.admin || sending}
                            title={offered.admin ? undefined : s.sendAgainNoAdmin}
                            onClick={() => setConfirming(true)}
                        >
                            {s.sendAgain}
                        </Button>
                    ) : undefined
                }
                more={more}
            />
            <div className="flex flex-col gap-4">
                {action ? <FailureNote failure={action} /> : null}
                {missing.length > 0 ? (
                    <Card>
                        <CardContent>
                            <div className="flex flex-row items-start gap-3">
                                <TriangleAlertIcon
                                    aria-hidden="true"
                                    className="mt-0.5 size-4 shrink-0 text-muted-foreground"
                                />
                                <div className="flex min-w-0 flex-col gap-1 text-sm">
                                    <p className="font-medium">
                                        {fill(s.missingOn, {
                                            count: missing.length,
                                            total: copies?.state === 'read' ? copies.value.members.length : 0,
                                            version: version.version,
                                        })}
                                    </p>
                                    <p className="text-muted-foreground">
                                        {missing.map((copy) => copy.endpoint).join(', ')}. {s.missingOnLine}
                                    </p>
                                </div>
                            </div>
                        </CardContent>
                    </Card>
                ) : null}
                <div className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_18rem]">
                    <Card>
                        <CardHeader className="flex flex-row items-center justify-between gap-2">
                            <CardTitle>{fill(s.aqlOf, { version: version.version })}</CardTitle>
                            <CopyButton text={version.aql} label={s.copy} />
                        </CardHeader>
                        <CardContent className="flex flex-col gap-3">
                            <pre
                                tabIndex={0}
                                aria-label={fill(s.aqlOf, { version: version.version })}
                                className="overflow-x-auto rounded-md bg-muted p-3 font-mono text-sm whitespace-pre-wrap"
                            >
                                {version.aql}
                            </pre>
                            <p className="text-sm text-muted-foreground">
                                {parameters.length > 0
                                    ? fill(s.parametersFound, { names: parameters.join(', ') })
                                    : s.noParameters}
                            </p>
                        </CardContent>
                    </Card>
                    <Card>
                        <CardHeader>
                            <CardTitle>{s.versionList}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <nav aria-label={s.versionList} className="flex flex-col gap-2">
                                {query.versions.map((held, index) => (
                                    <AppLink
                                        key={held.version}
                                        href={`/stored-queries/${query.name}?version=${held.version}`}
                                        aria-current={held.version === version.version ? 'page' : undefined}
                                        className={`grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-0.5 rounded-md border px-3 py-2 text-sm ${
                                            held.version === version.version ? 'border-foreground bg-muted' : ''
                                        }`}
                                    >
                                        <span className="font-mono font-medium">{held.version}</span>
                                        {index === 0 ? (
                                            <StatusBadge tone="neutral" className="justify-self-end">
                                                {s.newestBadge}
                                            </StatusBadge>
                                        ) : (
                                            <span />
                                        )}
                                        <span className="col-span-2 whitespace-nowrap text-muted-foreground">
                                            {moment(held.saved)}
                                        </span>
                                    </AppLink>
                                ))}
                            </nav>
                        </CardContent>
                    </Card>
                </div>
                <Card>
                    <CardHeader>
                        <CardTitle>{s.distribution}</CardTitle>
                        <CardDescription>
                            {offered?.fanOut
                                ? fill(s.distributionLine, { version: version.version })
                                : s.distributionOff}
                        </CardDescription>
                    </CardHeader>
                    {copies ? (
                        <CardContent>
                            {copies.state === 'failed' ? (
                                <FailureNote failure={copies.failure} />
                            ) : (
                                <Distribution copies={copies.value} version={version.version} />
                            )}
                        </CardContent>
                    ) : null}
                </Card>
            </div>
            <ConfirmDialog
                open={confirming}
                onOpenChange={setConfirming}
                title={fill(s.sendAgainTitle, { version: version.version })}
                description={s.sendAgainLine}
                confirmLabel={s.sendAgain}
                onConfirm={sendAgain}
                processing={sending}
            />
        </>
    );
}
