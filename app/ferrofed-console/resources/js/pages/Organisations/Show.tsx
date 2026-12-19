// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    DefinitionList,
    PageHeader,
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
} from '@ferrohealth/ui';
import { Head, setLayoutProps } from '@inertiajs/react';

import { FailureNote } from '@/components/FailureNote';
import { AnswerTimes, HealthBadge, LastAnswerCell, NotFound, TimesCell } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { NodeRow, OrganisationRow, Part } from '@/types/view';

/** The organisation's props (`handlers::members::organisation`). */
type Props = { id: string; organisation: Part<[OrganisationRow, NodeRow[]] | null> };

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
                        <TableCell>
                            <HealthBadge health={node.health} />
                        </TableCell>
                        <TableCell className="text-right">
                            <TimesCell times={node.times} both={false} />
                        </TableCell>
                    </TableRow>
                ))}
            </TableBody>
        </Table>
    );
}

/** Every endpoint of the organisation's nodes, with its node and its last answer. */
function EndpointsTable({ nodes }: Readonly<{ nodes: NodeRow[] }>) {
    const m = useConsoleMessages().members;
    return (
        <Table>
            <TableHeader>
                <TableRow>
                    <TableHead>{m.endpoint}</TableHead>
                    <TableHead>{m.state}</TableHead>
                    <TableHead className="hidden sm:table-cell">{m.lastAnswer}</TableHead>
                    <TableHead className="hidden md:table-cell">{m.node}</TableHead>
                </TableRow>
            </TableHeader>
            <TableBody>
                {nodes.flatMap((node) =>
                    node.endpoints.map((endpoint) => (
                        <TableRow key={endpoint.id}>
                            <TableCell className="font-mono text-sm">{endpoint.id}</TableCell>
                            <TableCell>
                                <HealthBadge health={endpoint.health} />
                            </TableCell>
                            <TableCell className="hidden sm:table-cell">
                                <LastAnswerCell answer={endpoint.lastAnswer} />
                            </TableCell>
                            <TableCell className="hidden md:table-cell">{node.id}</TableCell>
                        </TableRow>
                    )),
                )}
            </TableBody>
        </Table>
    );
}

/** One organisation: its answer times, its facts, its nodes and their endpoints. */
export default function OrganisationsShow({ id, organisation }: Readonly<Props>) {
    const t = useConsoleMessages();
    const m = t.members;
    const { number } = useFormat();
    const read = organisation.state === 'read' ? organisation.value : null;
    const title = read?.[0].name ?? id;
    setLayoutProps({ crumbs: [{ nav: 'organisations', href: '/organisations' }, { title }] });

    if (organisation.state === 'failed' || !read) {
        return (
            <>
                <Head title={title} />
                <PageHeader title={title} />
                {organisation.state === 'failed' ? <FailureNote failure={organisation.failure} /> : <NotFound />}
            </>
        );
    }
    const [row, nodes] = read;
    const endpoints = nodes.reduce((sum, node) => sum + node.endpoints.length, 0);

    return (
        <>
            <Head title={title} />
            <PageHeader title={title} description={fill(m.organisationLine, { count: number(nodes.length) })}>
                <HealthBadge health={row.health} />
            </PageHeader>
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
                            ]}
                        />
                    </CardContent>
                </Card>
            </div>
            <Tabs defaultValue="nodes" className="mt-4">
                <TabsList>
                    <TabsTrigger value="nodes">{m.nodes}</TabsTrigger>
                    <TabsTrigger value="endpoints">{m.endpoints}</TabsTrigger>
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
                            <EndpointsTable nodes={nodes} />
                        </CardContent>
                    </Card>
                </TabsContent>
            </Tabs>
        </>
    );
}
