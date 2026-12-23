// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AppLink,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    DefinitionList,
    PageHeader,
    StatusBadge,
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    Tabs,
    TabsContent,
    TabsList,
    TabsTrigger,
    useFormat,
    type MenuAction,
} from '@ferrohealth/ui';
import { Head, Link, setLayoutProps, usePage } from '@inertiajs/react';
import { InfoIcon, PlusIcon } from 'lucide-react';
import { useState } from 'react';

import { CredentialsCell, useCredentialsSheet } from '@/components/CredentialsSheet';
import { FailureNote } from '@/components/FailureNote';
import { AnswerTimes, HealthBadge, LastAnswerCell, NotFound, TimesCell } from '@/components/MemberParts';
import { EditOrganisationSheet, RemoveOrganisationDialog } from '@/components/OrganisationChanges';
import { useSavedToast } from '@/components/SavedToast';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { consoleOwns, membershipOf, nodesOf, ownerOf } from '@/lib/ownership';
import type { Credentials, Failure, NodeRow, OrganisationRow, Ownership, Part, Route, Saved } from '@/types/view';

/** The organisation's props (`handlers::members::organisation`). */
type Props = {
    id: string;
    organisation: Part<[OrganisationRow, NodeRow[]] | null>;
    ownership: Part<Ownership>;
    credentials: Part<Credentials[]>;
    routes: Part<Route[]>;
    saved: Saved | null;
    action: Failure | null;
    /** The nodes a change saved before it failed. */
    partly: string[];
};

/** The organisation's nodes, each with its state and its median. */
function NodesTable({ nodes }: Readonly<{ nodes: NodeRow[] }>) {
    const m = useConsoleMessages().members;
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{m.node}</TableHead>
                    <TableHead className="hidden sm:table-cell">{m.systemId}</TableHead>
                    <TableHead className="hidden md:table-cell">{m.cdr}</TableHead>
                    <TableHead>{m.state}</TableHead>
                    <TableHead className="text-right">{m.p50}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {nodes.map((node) => (
                    <TableRow key={node.id}>
                        <TableCell>
                            <AppLink href={`/nodes/${node.id}`} className="font-medium underline">
                                {node.id}
                            </AppLink>
                        </TableCell>
                        <TableCell className="hidden font-mono text-sm sm:table-cell">{node.systemId ?? '–'}</TableCell>
                        <TableCell className="hidden md:table-cell">
                            {[node.product, node.version].filter(Boolean).join(' ') || '–'}
                        </TableCell>
                        <TableCell oneLine>
                            <HealthBadge health={node.health} />
                        </TableCell>
                        <TableCell oneLine className="text-right">
                            <TimesCell times={node.times} both={false} />
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** Every endpoint of the organisation's nodes, with its base URL, its credentials and its node. */
function EndpointsTable({
    nodes,
    credentials,
}: Readonly<{ nodes: NodeRow[]; credentials: ReturnType<typeof useCredentialsSheet> }>) {
    const t = useConsoleMessages();
    const m = t.members;
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{m.endpoint}</TableHead>
                    <TableHead className="hidden lg:table-cell">{t.change.url}</TableHead>
                    <TableHead>{m.state}</TableHead>
                    <TableHead className="hidden sm:table-cell">{m.lastAnswer}</TableHead>
                    <TableHead>{t.credentials.column}</TableHead>
                    <TableHead className="hidden md:table-cell">{m.node}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {nodes.flatMap((node) =>
                    node.endpoints.map((endpoint) => (
                        <TableRow key={endpoint.id}>
                            <TableCell className="font-mono text-sm">{endpoint.id}</TableCell>
                            <TableCell className="hidden font-mono text-sm lg:table-cell">
                                {endpoint.url ?? '–'}
                            </TableCell>
                            <TableCell oneLine>
                                <HealthBadge health={endpoint.health} />
                            </TableCell>
                            <TableCell className="hidden sm:table-cell">
                                <LastAnswerCell answer={endpoint.lastAnswer} />
                            </TableCell>
                            <TableCell oneLine>
                                <CredentialsCell
                                    endpoint={endpoint.id}
                                    held={credentials.heldOf(endpoint.id)}
                                    readable={credentials.readable}
                                    onOpen={credentials.open}
                                />
                            </TableCell>
                            <TableCell className="hidden md:table-cell">{node.id}</TableCell>
                        </TableRow>
                    )),
                )}
            </TableBody>
        </Table>
    );
}

/** The `creating_system_id` routes to the organisation's nodes, or how their read failed. */
function RoutingTable({ routes }: Readonly<{ routes: Part<Route[]> }>) {
    const r = useConsoleMessages().routing;
    if (routes.state === 'failed') return <FailureNote failure={routes.failure} />;
    if (routes.value.length === 0) return <p className="text-sm text-muted-foreground">{r.empty}</p>;
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{r.creatingSystem}</TableHead>
                    <TableHead>{r.routesTo}</TableHead>
                    <TableHead className="hidden sm:table-cell">{r.through}</TableHead>
                    <TableHead>{r.how}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {routes.value.map((route) => (
                    <TableRow key={`${route.source} ${route.creatingSystemId}`}>
                        <TableCell className="font-mono text-sm">{route.creatingSystemId}</TableCell>
                        <TableCell>
                            <AppLink href={`/nodes/${route.node}`} className="underline">
                                {route.node}
                            </AppLink>
                        </TableCell>
                        <TableCell className="hidden font-mono text-sm sm:table-cell">
                            {route.endpoint ?? '–'}
                        </TableCell>
                        <TableCell>{r.sources[route.source]}</TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}
/** The tab the address opens, `?tab=endpoints` or `?tab=routing`, the nodes otherwise. */
function tabOf(url: string): string {
    const tab = new URLSearchParams(url.split('?')[1] ?? '').get('tab');
    return tab === 'endpoints' || tab === 'routing' ? tab : 'nodes';
}

/** Whether the address asks for one of the page's dialogs, as a row action of the list does. */
function asked(url: string, key: string): boolean {
    return new URLSearchParams(url.split('?')[1] ?? '').get(key) === '1';
}

/** One organisation: its answer times, its facts, its nodes and their endpoints, and its changes. */
export default function OrganisationsShow({
    id,
    organisation,
    ownership,
    credentials,
    routes,
    saved,
    action,
    partly,
}: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const c = t.change;
    const { number } = useFormat();
    const { url } = usePage();
    const sheet = useCredentialsSheet(credentials, url);
    useSavedToast(saved);
    const owned = ownership.state === 'read' ? ownership.value : null;
    const held = nodesOf(owned, id);
    const mine = consoleOwns(owned, id);
    const owner = ownerOf(owned, id);
    const [editing, setEditing] = useState(() => mine && asked(url, 'edit'));
    const [removing, setRemoving] = useState(() => mine && asked(url, 'remove'));
    const read = organisation.state === 'read' ? organisation.value : null;
    const name = read?.[0].name ?? held[0]?.organisationName ?? null;
    const title = name ?? id;
    setLayoutProps({ crumbs: [{ nav: 'organisations', href: '/organisations' }, { title }] });

    const more: MenuAction[] = mine
        ? [{ id: 'remove', label: c.removeOrganisation, onSelect: () => setRemoving(true), destructive: true }]
        : [];
    const changes = mine ? (
        <>
            <EditOrganisationSheet
                open={editing}
                onOpenChange={setEditing}
                id={id}
                name={held[0]?.organisationName ?? null}
                membership={membershipOf(held)}
                nodes={held.length}
            />
            <RemoveOrganisationDialog
                open={removing}
                onOpenChange={setRemoving}
                id={id}
                name={name}
                nodes={held.length}
            />
        </>
    ) : null;
    const notes = (
        <>
            {action ? <FailureNote failure={action} /> : null}
            {partly.length > 0 ? (
                <p role="status" className="text-sm">
                    {fill(c.partly, { nodes: partly.join(', ') })}
                </p>
            ) : null}
            {ownership.state === 'failed' ? <FailureNote failure={ownership.failure} /> : null}
            {owner !== null && owner !== 'console' ? (
                <Alert className="mb-4">
                    <InfoIcon aria-hidden="true" />
                    <AlertDescription>{fill(c.readOnly, { owner: c.owners[owner].toLowerCase() })}</AlertDescription>
                </Alert>
            ) : null}
        </>
    );

    if (organisation.state === 'failed' || !read) {
        return (
            <>
                <Head title={title} />
                <PageHeader title={title} more={more.length > 0 ? more : undefined}>
                    {held.length > 0 ? <StatusBadge tone="info">{c.memberships.pending}</StatusBadge> : null}
                </PageHeader>
                {notes}
                {organisation.state === 'failed' ? (
                    <FailureNote failure={organisation.failure} />
                ) : held.length > 0 ? null : (
                    <NotFound />
                )}
                {changes}
            </>
        );
    }
    const [row, nodes] = read;
    const endpoints = nodes.reduce((sum, node) => sum + node.endpoints.length, 0);

    return (
        <>
            <Head title={title} />
            <PageHeader
                title={title}
                description={fill(m.organisationLine, { count: number(nodes.length) })}
                primary={
                    mine ? (
                        <Link href={`/organisations/new?organisation=${id}`} className={buttonVariants()}>
                            <PlusIcon aria-hidden="true" />
                            {c.addNode}
                        </Link>
                    ) : undefined
                }
                secondary={
                    mine ? (
                        <Button variant="outline" onClick={() => setEditing(true)}>
                            {c.edit}
                        </Button>
                    ) : undefined
                }
                more={more.length > 0 ? more : undefined}
            >
                <HealthBadge health={row.health} />
            </PageHeader>
            {notes}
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
                                    id: 'id',
                                    label: m.organisationId,
                                    value: <span className="font-mono text-sm">{row.id}</span>,
                                },
                                { id: 'nodes', label: m.nodes, value: number(nodes.length) },
                                { id: 'endpoints', label: m.endpoints, value: number(endpoints) },
                                {
                                    id: 'owner',
                                    label: c.owner,
                                    value: owner === null ? c.ownerUnknown : c.owners[owner],
                                },
                                { id: 'membership', label: c.membership, value: c.memberships[row.membership] },
                            ]}
                        />
                    </CardContent>
                </Card>
            </div>
            <Tabs defaultValue={tabOf(url)} className="mt-4">
                <TabsList>
                    <TabsTrigger value="nodes">{m.nodes}</TabsTrigger>
                    <TabsTrigger value="endpoints">{m.endpoints}</TabsTrigger>
                    <TabsTrigger value="routing">{t.routing.tab}</TabsTrigger>
                </TabsList>
                <TabsContent value="nodes">
                    <Card>
                        <CardContent>
                            <NodesTable nodes={nodes} />
                        </CardContent>
                    </Card>
                </TabsContent>
                <TabsContent value="endpoints">
                    <Card>
                        <CardContent>
                            <EndpointsTable nodes={nodes} credentials={sheet} />
                        </CardContent>
                    </Card>
                </TabsContent>
                <TabsContent value="routing">
                    <Card>
                        <CardContent>
                            <RoutingTable routes={routes} />
                        </CardContent>
                    </Card>
                </TabsContent>
            </Tabs>
            {changes}
            {sheet.sheet}
        </>
    );
}
