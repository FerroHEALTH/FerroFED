// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Badge,
    Card,
    CardContent,
    Collapsible,
    CollapsibleContent,
    CollapsibleTrigger,
    CopyButton,
    DefinitionList,
    PageHeader,
    buttonVariants,
    useFormat,
    type Definition,
} from '@ferrohealth/ui';
import { Head } from '@inertiajs/react';
import { ChevronDownIcon, DownloadIcon } from 'lucide-react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { Part, SelfDescription } from '@/types/view';

/** The page's props (`handlers::self_description::show`). */
type Props = { description: Part<SelfDescription> };

/** One section of the document: its title, one line on what it holds, and its facts. */
type Section = { id: string; title: string; line: string; facts: Definition[] };

/** The sections open when the page is drawn. */
const OPEN = new Set(['capabilities', 'limits']);

/** One section as a disclosure: its title and line always shown, its facts when it is open. */
function SectionPanel({ section, first }: Readonly<{ section: Section; first: boolean }>) {
    return (
        <Collapsible defaultOpen={OPEN.has(section.id)} className={first ? '' : 'border-t'}>
            <CollapsibleTrigger className="group flex w-full items-center justify-between gap-4 px-6 py-4 text-left">
                <span className="flex flex-col gap-0.5">
                    <h2 className="text-base font-semibold">{section.title}</h2>
                    <span className="text-sm text-muted-foreground">{section.line}</span>
                </span>
                <ChevronDownIcon
                    aria-hidden="true"
                    className="size-4 shrink-0 text-muted-foreground transition-transform group-data-[panel-open]:rotate-180"
                />
            </CollapsibleTrigger>
            <CollapsibleContent className="px-6 pb-4">
                <DefinitionList items={section.facts} />
            </CollapsibleContent>
        </Collapsible>
    );
}

/** What a client reads at `OPTIONS {base}/`, by section, with the document to copy or download. */
export default function SelfDescriptionShow({ description }: Readonly<Props>) {
    const t = useConsoleMessages();
    const d = t.selfDescription;
    const { number, date } = useFormat();

    if (description.state === 'failed') {
        return (
            <>
                <Head title={d.title} />
                <PageHeader title={d.title} description={d.line} />
                <FailureNote failure={description.failure} />
            </>
        );
    }
    const root = description.value;
    const f = root.federation;
    const yesNo = (value: boolean | null | undefined) =>
        value === null || value === undefined ? d.notOffered : value ? d.yes : d.no;
    const ms = (value: number) => fill(d.milliseconds, { ms: number(value) });
    const nodes = new Set(root.endpoints.map((endpoint) => endpoint.node_id ?? endpoint.id)).size;
    const sections: Section[] = [
        {
            id: 'capabilities',
            title: d.capabilities,
            line: d.capabilitiesLine,
            facts: [
                { id: 'aql', label: d.aqlFanOut, value: yesNo(f.aql.fan_out) },
                { id: 'stored', label: d.storedFanOut, value: yesNo(f.definition.stored_query_fan_out) },
                { id: 'registry', label: d.registry, value: yesNo(f.definition.stored_query_registry) },
                { id: 'template', label: d.templateFanOut, value: yesNo(f.definition.fan_out_template_upload) },
                {
                    id: 'best-effort',
                    label: d.bestEffort,
                    value: f.completeness.best_effort
                        ? fill(d.bestEffortYes, {
                              header: f.completeness.opt_in?.header ?? '',
                              value: f.completeness.opt_in?.value ?? '',
                          })
                        : d.bestEffortNo,
                },
                { id: 'dedup', label: d.dedupModes, value: f.dedup.modes.join(', ') },
            ],
        },
        {
            id: 'limits',
            title: d.limits,
            line: d.limitsLine,
            facts: [
                { id: 'overall', label: d.overall, value: ms(f.timeout.overall_ms) },
                { id: 'per-node', label: d.perNode, value: ms(f.timeout.per_node_ms) },
                { id: 'policy', label: d.timeoutPolicy, value: f.timeout.policy },
                {
                    id: 'offset',
                    label: d.offsetStrategy,
                    value:
                        f.paging.max_window === undefined
                            ? f.paging.offset_strategy
                            : fill(d.window, {
                                  strategy: f.paging.offset_strategy,
                                  rows: number(f.paging.max_window),
                              }),
                },
                { id: 'aggregates', label: d.aggregates, value: f.aggregates.decomposable.join(', ') },
            ],
        },
        {
            id: 'areas',
            title: d.areas,
            line: d.areasLine,
            facts: [
                { id: 'query', label: d.query, value: f.its_rest.query },
                { id: 'ehr', label: d.ehr, value: f.its_rest.ehr },
                { id: 'definition', label: d.definition, value: f.its_rest.definition },
                { id: 'demographic', label: d.demographic, value: f.its_rest.demographic },
            ],
        },
        {
            id: 'localization',
            title: d.localization,
            line: d.localizationLine,
            facts: [
                ...(f.localization.mode ? [{ id: 'mode', label: d.nodeSelection, value: f.localization.mode }] : []),
                { id: 'on-failure', label: d.onFailure, value: f.localization.on_failure },
            ],
        },
        {
            id: 'endpoints',
            title: d.endpoints,
            line: d.endpointsLine,
            facts: [
                {
                    id: 'listed',
                    label: d.listed,
                    value: fill(d.listedCount, { endpoints: number(root.endpoints.length), nodes: number(nodes) }),
                },
                ...(f.auth?.jwks_uri
                    ? [
                          {
                              id: 'jwks',
                              label: d.jwks,
                              value: <span className="font-mono text-sm">{f.auth.jwks_uri}</span>,
                          },
                      ]
                    : []),
            ],
        },
        ...(root.manufacturer
            ? [
                  {
                      id: 'manufacturer',
                      title: d.manufacturer,
                      line: d.manufacturerLine,
                      facts: [
                          { id: 'name', label: d.name, value: root.manufacturer.name },
                          { id: 'address', label: d.address, value: root.manufacturer.postal_address },
                          { id: 'contact', label: d.contact, value: root.manufacturer.email },
                          { id: 'website', label: d.website, value: root.manufacturer.website },
                      ],
                  },
              ]
            : []),
    ];

    return (
        <>
            <Head title={d.title} />
            <PageHeader
                title={d.title}
                description={d.line}
                primary={<CopyButton text={JSON.stringify(root, null, 2)} label={d.copy} />}
                secondary={
                    <a href="/self-description/export" download className={buttonVariants({ variant: 'outline' })}>
                        <DownloadIcon aria-hidden="true" />
                        {d.download}
                    </a>
                }
            />
            <div className="flex flex-wrap items-center gap-2">
                <Badge variant="outline" className="font-mono">
                    {f.id}
                </Badge>
                <Badge variant="outline">{fill(d.federationApi, { version: f.spec_version })}</Badge>
                {root.supported_until ? (
                    <Badge variant="outline">{fill(d.supportedUntil, { date: date(root.supported_until) })}</Badge>
                ) : null}
            </div>
            <Card className="py-0" aria-label={d.sections}>
                <CardContent className="px-0">
                    {sections.map((section, index) => (
                        <SectionPanel key={section.id} section={section} first={index === 0} />
                    ))}
                </CardContent>
            </Card>
        </>
    );
}

SelfDescriptionShow.layout = (): FrameProps => ({ crumbs: [{ nav: 'selfDescription' }] });
