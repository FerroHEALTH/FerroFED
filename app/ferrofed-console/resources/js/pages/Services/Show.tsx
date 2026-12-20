// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    DefinitionList,
    EmptyState,
    PageHeader,
} from '@ferrohealth/ui';
import { Head, setLayoutProps } from '@inertiajs/react';
import { CircleAlertIcon, SearchXIcon } from 'lucide-react';

import { FailureNote } from '@/components/FailureNote';
import { HealthBadge } from '@/components/MemberParts';
import { useConsoleMessages } from '@/lang';
import type { Health, ObservedService, Part } from '@/types/view';

/** One service's props (`handlers::services::show`). */
type Props = { id: string; observed: Part<ObservedService> };

/** What a state means for the service, in one line. */
function useStateLine(health: Health): string | null {
    const s = useConsoleMessages().services;
    switch (health) {
        case 'degraded':
            return s.degradedLine;
        case 'unreachable':
            return s.unreachableLine;
        case 'notProbed':
            return s.notProbedLine;
        case 'reachable':
        case 'excluded':
            return null;
    }
}

/** One service: what it does, its state as the replica last observed it, and the fault the gateway names. */
export default function ServicesShow({ id, observed }: Readonly<Props>) {
    const t = useConsoleMessages();
    const s = t.services;
    const name = s.names[id] ?? id;
    setLayoutProps({ crumbs: [{ nav: 'services', href: '/services' }, { title: name }] });
    const service = observed.state === 'read' ? observed.value.service : null;
    const line = useStateLine(service?.health ?? 'notProbed');

    if (observed.state === 'failed' || !service) {
        return (
            <>
                <Head title={name} />
                <PageHeader title={name} />
                {observed.state === 'failed' ? (
                    <FailureNote failure={observed.failure} />
                ) : (
                    <EmptyState
                        icon={<SearchXIcon aria-hidden="true" />}
                        title={s.notFound}
                        description={s.notFoundLine}
                    />
                )}
            </>
        );
    }
    const fault = service.fault ? (s.faults[service.fault] ?? service.fault) : null;
    const problem = service.health === 'degraded' || service.health === 'unreachable';

    return (
        <>
            <Head title={name} />
            <PageHeader title={name} description={s.purposes[id]}>
                <HealthBadge health={service.health} />
            </PageHeader>
            <div className="flex flex-col gap-4">
                {problem ? (
                    <Alert variant={service.health === 'unreachable' ? 'destructive' : 'default'}>
                        <CircleAlertIcon aria-hidden="true" />
                        <AlertTitle>{t.health[service.health]}</AlertTitle>
                        <AlertDescription>{fault ?? line}</AlertDescription>
                    </Alert>
                ) : null}
                <Card>
                    <CardHeader>
                        <CardTitle>{s.observed}</CardTitle>
                        <CardDescription>{s.observedLine}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <DefinitionList
                            items={[
                                {
                                    id: 'state',
                                    label: s.state,
                                    value: <HealthBadge health={service.health} />,
                                    aside: problem ? undefined : (line ?? undefined),
                                },
                                {
                                    id: 'fault',
                                    label: s.fault,
                                    value: fault ?? s.noFault,
                                    aside: service.fault ? (
                                        <code className="font-mono text-xs">{service.fault}</code>
                                    ) : undefined,
                                },
                                {
                                    id: 'replica',
                                    label: s.observedBy,
                                    value: <span className="font-mono text-sm">{observed.value.replica ?? '–'}</span>,
                                },
                                {
                                    id: 'key',
                                    label: s.key,
                                    value: <code className="font-mono text-sm">{id}</code>,
                                },
                            ]}
                        />
                    </CardContent>
                </Card>
            </div>
        </>
    );
}
