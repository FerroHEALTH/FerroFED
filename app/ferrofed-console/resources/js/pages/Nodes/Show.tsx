// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    AppLink,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    DefinitionList,
    PageHeader,
    Spinner,
    SwitchField,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    toast,
    useFormat,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps, usePage } from '@inertiajs/react';
import { CircleAlertIcon, InfoIcon } from 'lucide-react';
import { useEffect, useState } from 'react';

import { CredentialsCell, useCredentialsSheet } from '@/components/CredentialsSheet';
import { FailureNote } from '@/components/FailureNote';
import { AnswerTimes, HealthBadge, LastAnswerCell, NotFound, TimesCell } from '@/components/MemberParts';
import { AskNodeDialog } from '@/components/OrganisationChanges';
import { useSavedToast } from '@/components/SavedToast';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { millis } from '@/lib/queries';
import type { Credentials, Failure, NodeRow, Ownership, Part, Probed, Saved } from '@/types/view';

/** The node's props (`handlers::members::node`). */
type Props = {
    id: string;
    node: Part<NodeRow | null>;
    ownership: Part<Ownership>;
    credentials: Part<Credentials[]>;
    probed: Probed | null;
    action: Failure | null;
    saved: Saved | null;
};

/** What a probe showed, in the words of its toast. */
function useProbedWords(probed: Probed | null): string | null {
    const m = useConsoleMessages().members;
    const { number } = useFormat();
    if (!probed) return null;
    switch (probed.health) {
        case 'reachable':
        case 'notProbed':
        case 'excluded':
            return fill(m.probedReachable, {
                node: probed.node,
                ms: millis(probed.latencyMs ?? 0, number),
            });
        case 'degraded':
            return probed.status === null
                ? fill(m.probedFailing, { node: probed.node })
                : fill(m.probedDegraded, { node: probed.node, status: probed.status });
        case 'unreachable':
            return fill(m.probedUnreachable, { node: probed.node });
    }
}

/** The node's endpoints, each with its state, its last answer, its times and its credentials. */
function EndpointsTable({
    node,
    credentials,
}: Readonly<{ node: NodeRow; credentials: ReturnType<typeof useCredentialsSheet> }>) {
    const t = useConsoleMessages();
    const m = t.members;
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{m.endpoint}</TableHead>
                    <TableHead>{m.state}</TableHead>
                    <TableHead className="hidden sm:table-cell">{m.lastAnswer}</TableHead>
                    <TableHead className="hidden text-right md:table-cell">{m.p50p95}</TableHead>
                    <TableHead>{t.credentials.column}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {node.endpoints.map((endpoint) => (
                    <TableRow key={endpoint.id}>
                        <TableCell className="font-mono text-sm">{endpoint.id}</TableCell>
                        <TableCell oneLine>
                            <HealthBadge health={endpoint.health} />
                        </TableCell>
                        <TableCell className="hidden sm:table-cell">
                            <LastAnswerCell answer={endpoint.lastAnswer} />
                        </TableCell>
                        <TableCell oneLine className="hidden text-right md:table-cell">
                            <TimesCell times={endpoint.times} />
                        </TableCell>
                        <TableCell oneLine>
                            <CredentialsCell
                                endpoint={endpoint.id}
                                held={credentials.heldOf(endpoint.id)}
                                readable={credentials.readable}
                                onOpen={credentials.open}
                            />
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** One node: its state, its answer times, its facts, its endpoints and Probe now. */
export default function NodesShow({ id, node, ownership, credentials, probed, action, saved }: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const c = t.change;
    useSavedToast(saved);
    const { url } = usePage();
    const sheet = useCredentialsSheet(credentials, url);
    const held = ownership.state === 'read' ? ownership.value.nodes.find((owned) => owned.node === id) : undefined;
    const [asking, setAsking] = useState<boolean | null>(null);
    const { number, moment } = useFormat();
    const [probing, setProbing] = useState(false);
    const words = useProbedWords(probed);
    useEffect(() => {
        if (words) toast(words);
    }, [words]);
    setLayoutProps({ crumbs: [{ nav: 'allNodes', href: '/nodes' }, { title: id }] });

    if (node.state === 'failed' || !node.value) {
        return (
            <>
                <Head title={id} />
                <PageHeader title={id} />
                {node.state === 'failed' ? <FailureNote failure={node.failure} /> : <NotFound />}
            </>
        );
    }
    const row = node.value;
    const organisation = row.organisationName ?? row.organisation;
    const product = [row.product, row.version].filter(Boolean).join(' ');
    const answered = row.series.reduce((sum, hour) => sum + hour.answered, 0);
    const unanswered = row.series.reduce((sum, hour) => sum + hour.unanswered, 0);
    const probe = () =>
        router.post(
            `/nodes/${row.id}/probe`,
            {},
            { onStart: () => setProbing(true), onFinish: () => setProbing(false) },
        );

    return (
        <>
            <Head title={row.id} />
            <PageHeader
                title={row.id}
                description={[fill(m.nodeLine, { organisation }), product].filter(Boolean).join(' · ')}
                primary={
                    <Button onClick={probe} disabled={probing}>
                        {probing ? <Spinner aria-hidden="true" /> : null}
                        {probing ? m.probing : m.probe}
                    </Button>
                }
                secondary={
                    <>
                        {held?.owner === 'console' ? (
                            <Link href={`/nodes/${row.id}/edit`} className={buttonVariants({ variant: 'outline' })}>
                                {t.nodeForm.edit}
                            </Link>
                        ) : null}
                        <Link href={`/queries?node=${row.id}`} className={buttonVariants({ variant: 'outline' })}>
                            {c.affectedQueries}
                        </Link>
                    </>
                }
            >
                <HealthBadge health={row.health} />
            </PageHeader>
            <div className="flex flex-col gap-4">
                {action ? (
                    action.kind === 'noAdmin' ? (
                        <Alert>
                            <CircleAlertIcon aria-hidden="true" />
                            <AlertTitle>{m.probeFailed}</AlertTitle>
                            <AlertDescription>{m.noAdminProbe}</AlertDescription>
                        </Alert>
                    ) : (
                        <FailureNote failure={action} />
                    )
                ) : null}
                {row.health === 'unreachable' ? (
                    <Alert variant="destructive">
                        <CircleAlertIcon aria-hidden="true" />
                        <AlertTitle>
                            {row.lastAnswer ? fill(m.down, { time: moment(row.lastAnswer.at) }) : m.downNever}
                        </AlertTitle>
                        <AlertDescription>{m.downLine}</AlertDescription>
                    </Alert>
                ) : null}
                <div className="grid gap-4 lg:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
                    <AnswerTimes series={row.series} />
                    <Card>
                        <CardHeader>
                            <CardTitle>{m.facts}</CardTitle>
                        </CardHeader>
                        <CardContent>
                            <DefinitionList
                                items={[
                                    {
                                        id: 'organisation',
                                        label: m.organisation,
                                        value: (
                                            <AppLink href={`/organisations/${row.organisation}`} className="underline">
                                                {organisation}
                                            </AppLink>
                                        ),
                                    },
                                    {
                                        id: 'system',
                                        label: m.systemId,
                                        value: <span className="font-mono text-sm">{row.systemId ?? '–'}</span>,
                                    },
                                    { id: 'times', label: m.p50p95, value: <TimesCell times={row.times} /> },
                                    { id: 'answered', label: m.answersToday, value: number(answered) },
                                    { id: 'unanswered', label: m.unansweredToday, value: number(unanswered) },
                                    {
                                        id: 'last',
                                        label: m.lastAnswer,
                                        value: <LastAnswerCell answer={row.lastAnswer} />,
                                    },
                                    {
                                        id: 'owner',
                                        label: c.owner,
                                        value: held ? c.owners[held.owner] : c.ownerUnknown,
                                    },
                                ]}
                            />
                        </CardContent>
                    </Card>
                </div>
                <Card>
                    <CardContent className="flex flex-col gap-3">
                        {held?.owner === 'console' ? (
                            <SwitchField
                                label={c.askNode}
                                description={c.askNodeLine}
                                name="ask-node"
                                checked={held.membership !== 'suspended'}
                                onChange={(checked) => setAsking(checked)}
                            />
                        ) : (
                            <>
                                <p className="font-medium">{c.askNode}</p>
                                <p className="flex items-start gap-2 text-sm text-muted-foreground">
                                    <InfoIcon aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
                                    {ownership.state === 'failed'
                                        ? c.ownershipFailed
                                        : fill(c.readOnly, {
                                              owner: (held ? c.owners[held.owner] : c.ownerUnknown).toLowerCase(),
                                          })}
                                </p>
                            </>
                        )}
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>{m.endpoints}</CardTitle>
                    </CardHeader>
                    <CardContent>
                        <EndpointsTable node={row} credentials={sheet} />
                    </CardContent>
                </Card>
            </div>
            {held?.owner === 'console' ? (
                <AskNodeDialog
                    open={asking !== null}
                    onOpenChange={(open) => (open ? undefined : setAsking(null))}
                    node={row.id}
                    asked={asking ?? true}
                />
            ) : null}
            {sheet.sheet}
        </>
    );
}
