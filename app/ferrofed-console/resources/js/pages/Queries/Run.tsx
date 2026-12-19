// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    AppLink,
    Button,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    DataTableFacet,
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
    Input,
    PageHeader,
    RunResult,
    SegmentedChoice,
    Select,
    SelectContent,
    SelectItem,
    SelectTrigger,
    SelectValue,
    SwitchField,
    Table,
    TableBody,
    TableCaption,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
    Textarea,
    useFormat,
} from '@ferrohealth/ui';
import { Head, router, usePage } from '@inertiajs/react';
import { PlusIcon, XIcon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import type { FrameProps } from '@/types/global';
import type { NodePart, Part } from '@/types/view';

import { NodeTable } from './Show';

/** What the console offers (`views::queries::Choices`). */
type Choices = {
    endpoints: { id: string; organisation: string }[];
    dedup: string[];
    bestEffort: boolean;
    budgetMs: number;
};

/** The answer to a query the operator ran (`views::queries::Answered`). */
type Answered = {
    queryId: string | null;
    complete: boolean;
    columns: string[];
    rows: unknown[][];
    nodes: NodePart[];
    suppressed: number | null;
    raw: string;
};

type Props = {
    choices: Part<Choices>;
    stored: Part<{ name: string; version: string }[]>;
    answer?: Part<Answered>;
    problems?: Record<string, string>;
};

/** The form the console posts (`handlers::queries::RunForm`). */
type Form = {
    kind: 'aql' | 'stored';
    aql: string;
    name: string;
    version: string;
    parameters: { name: string; value: string }[];
    endpoints: string[];
    dedup: string;
    partial: boolean;
};

/** A result cell as text: a string as written, anything else as JSON. */
function cell(value: unknown): string {
    if (value === null || value === undefined) return '';
    return typeof value === 'string' ? value : JSON.stringify(value);
}

/** The value of the address's `key`, the stored query a record's Run again names. */
function asked(url: string, key: string): string {
    return new URLSearchParams(url.split('?')[1] ?? '').get(key) ?? '';
}

/** The query console: ask the federation as yourself and see how each node answered. */
export default function QueriesRun({ choices, stored, answer, problems = {} }: Readonly<Props>) {
    const t = useConsoleMessages();
    const q = t.queries;
    const { number } = useFormat();
    const { url } = usePage();
    const [form, setForm] = useState<Form>(() => ({
        kind: asked(url, 'name') ? 'stored' : 'aql',
        aql: '',
        name: asked(url, 'name'),
        version: asked(url, 'version'),
        parameters: [{ name: '', value: '' }],
        endpoints: [],
        dedup: '',
        partial: false,
    }));
    const [running, setRunning] = useState(false);
    const set = (next: Partial<Form>) => setForm({ ...form, ...next });
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.post('/queries/run', form, {
            preserveState: true,
            preserveScroll: true,
            onStart: () => setRunning(true),
            onFinish: () => setRunning(false),
        });
    };
    const offered = choices.state === 'read' ? choices.value : null;
    const names = stored.state === 'read' ? [...new Set(stored.value.map((query) => query.name))].sort() : [];
    const versions = stored.state === 'read' ? stored.value.filter((query) => query.name === form.name) : [];
    const problem = (field: string) => (problems[field] ? q.problems[problems[field]] : undefined);
    const request = JSON.stringify(
        form.kind === 'aql'
            ? { q: form.aql, query_parameters: Object.fromEntries(form.parameters.map((p) => [p.name, p.value])) }
            : { query_parameters: Object.fromEntries(form.parameters.map((p) => [p.name, p.value])) },
        null,
        2,
    );

    return (
        <>
            <Head title={q.consoleTitle} />
            <PageHeader title={q.consoleTitle} description={q.consoleLine} />
            <div className="grid gap-4 xl:grid-cols-2">
                <Card>
                    <CardContent>
                        <form onSubmit={submit} className="flex flex-col gap-4">
                            <SegmentedChoice
                                label={q.kind}
                                name="kind"
                                choices={[
                                    { value: 'aql', label: q.kinds.aql ?? '' },
                                    { value: 'stored', label: q.kinds.stored ?? '' },
                                ]}
                                value={form.kind}
                                onChange={(kind) => set({ kind: kind === 'stored' ? 'stored' : 'aql' })}
                            />
                            {form.kind === 'aql' ? (
                                <Field data-invalid={problem('aql') ? true : undefined}>
                                    <FieldLabel htmlFor="query-aql">{q.aqlLabel}</FieldLabel>
                                    <Textarea
                                        id="query-aql"
                                        value={form.aql}
                                        onChange={(event) => set({ aql: event.target.value })}
                                        className="min-h-40 font-mono text-sm"
                                        spellCheck={false}
                                        aria-invalid={problem('aql') ? true : undefined}
                                    />
                                    <FieldError>{problem('aql')}</FieldError>
                                </Field>
                            ) : (
                                <div className="grid gap-4 sm:grid-cols-[1fr_10rem]">
                                    <Field data-invalid={problem('name') ? true : undefined}>
                                        <FieldLabel htmlFor="query-name">{q.storedLabel}</FieldLabel>
                                        <Select
                                            value={form.name}
                                            onValueChange={(name) => set({ name: String(name ?? ''), version: '' })}
                                        >
                                            <SelectTrigger id="query-name">
                                                <SelectValue />
                                            </SelectTrigger>
                                            <SelectContent>
                                                {names.map((name) => (
                                                    <SelectItem key={name} value={name}>
                                                        {name}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <FieldError>{problem('name')}</FieldError>
                                    </Field>
                                    <Field data-invalid={problem('version') ? true : undefined}>
                                        <FieldLabel htmlFor="query-version">{q.versionLabel}</FieldLabel>
                                        <Select
                                            value={form.version || 'latest'}
                                            onValueChange={(version) =>
                                                set({ version: version === 'latest' ? '' : String(version ?? '') })
                                            }
                                        >
                                            <SelectTrigger id="query-version">
                                                <SelectValue>
                                                    {(value: string) => (value === 'latest' ? q.latest : value)}
                                                </SelectValue>
                                            </SelectTrigger>
                                            <SelectContent>
                                                <SelectItem value="latest">{q.latest}</SelectItem>
                                                {versions.map((query) => (
                                                    <SelectItem key={query.version} value={query.version}>
                                                        {query.version}
                                                    </SelectItem>
                                                ))}
                                            </SelectContent>
                                        </Select>
                                        <FieldError>{problem('version')}</FieldError>
                                    </Field>
                                </div>
                            )}
                            {stored.state === 'failed' && form.kind === 'stored' ? (
                                <FailureNote failure={stored.failure} />
                            ) : null}
                            <fieldset className="flex flex-col gap-2">
                                <legend className="mb-2 text-sm font-medium">{q.parametersLabel}</legend>
                                {form.parameters.map((parameter, index) => (
                                    <div key={index} className="grid grid-cols-[1fr_2fr_auto] gap-2">
                                        <Input
                                            aria-label={q.parameterName}
                                            placeholder={q.parameterName}
                                            value={parameter.name}
                                            className="font-mono"
                                            autoComplete="off"
                                            onChange={(event) =>
                                                set({
                                                    parameters: form.parameters.map((p, i) =>
                                                        i === index ? { ...p, name: event.target.value } : p,
                                                    ),
                                                })
                                            }
                                        />
                                        <Input
                                            aria-label={q.parameterValue}
                                            placeholder={q.parameterValue}
                                            value={parameter.value}
                                            autoComplete="off"
                                            onChange={(event) =>
                                                set({
                                                    parameters: form.parameters.map((p, i) =>
                                                        i === index ? { ...p, value: event.target.value } : p,
                                                    ),
                                                })
                                            }
                                        />
                                        <Button
                                            type="button"
                                            variant="ghost"
                                            size="icon"
                                            aria-label={fill(q.removeParameter, { name: parameter.name || index + 1 })}
                                            onClick={() =>
                                                set({ parameters: form.parameters.filter((_, i) => i !== index) })
                                            }
                                        >
                                            <XIcon aria-hidden="true" />
                                        </Button>
                                    </div>
                                ))}
                                <div>
                                    <Button
                                        type="button"
                                        variant="outline"
                                        size="sm"
                                        onClick={() =>
                                            set({ parameters: [...form.parameters, { name: '', value: '' }] })
                                        }
                                    >
                                        <PlusIcon aria-hidden="true" />
                                        {q.addParameter}
                                    </Button>
                                </div>
                                {problem('parameters') ? (
                                    <p className="text-sm text-destructive">{problem('parameters')}</p>
                                ) : (
                                    <p className="text-sm text-muted-foreground">{q.parametersHint}</p>
                                )}
                            </fieldset>
                            <fieldset className="flex flex-col gap-3">
                                <legend className="mb-2 text-sm font-medium">{q.options}</legend>
                                {choices.state === 'failed' ? <FailureNote failure={choices.failure} /> : null}
                                {offered ? (
                                    <>
                                        <div className="flex flex-wrap items-center gap-2">
                                            <DataTableFacet
                                                title={q.endpoints}
                                                options={offered.endpoints.map((endpoint) => ({
                                                    value: endpoint.id,
                                                    label: `${endpoint.id} (${endpoint.organisation})`,
                                                }))}
                                                selected={form.endpoints}
                                                onChange={(endpoints) => set({ endpoints })}
                                                clearLabel={q.clear}
                                            />
                                            <span className="text-sm text-muted-foreground">{q.endpointsHint}</span>
                                        </div>
                                        <Field>
                                            <FieldLabel htmlFor="query-dedup">{q.dedup}</FieldLabel>
                                            <Select
                                                value={form.dedup || 'default'}
                                                onValueChange={(dedup) =>
                                                    set({ dedup: dedup === 'default' ? '' : String(dedup ?? '') })
                                                }
                                            >
                                                <SelectTrigger id="query-dedup" className="w-60">
                                                    <SelectValue>
                                                        {(value: string) =>
                                                            value === 'default' ? q.dedupDefault : value
                                                        }
                                                    </SelectValue>
                                                </SelectTrigger>
                                                <SelectContent>
                                                    <SelectItem value="default">{q.dedupDefault}</SelectItem>
                                                    {offered.dedup.map((mode) => (
                                                        <SelectItem key={mode} value={mode}>
                                                            {mode}
                                                        </SelectItem>
                                                    ))}
                                                </SelectContent>
                                            </Select>
                                        </Field>
                                        {offered.bestEffort ? (
                                            <SwitchField
                                                label={q.partial}
                                                description={q.partialHint}
                                                name="partial"
                                                checked={form.partial}
                                                onChange={(partial) => set({ partial })}
                                            />
                                        ) : null}
                                    </>
                                ) : null}
                            </fieldset>
                            {problem('kind') ? <FieldDescription>{problem('kind')}</FieldDescription> : null}
                            <div>
                                <Button type="submit" disabled={running}>
                                    {running ? q.running : q.run}
                                </Button>
                            </div>
                        </form>
                    </CardContent>
                </Card>
                {answer ? (
                    answer.state === 'failed' ? (
                        <Card>
                            <CardHeader>
                                <CardTitle>{q.answer}</CardTitle>
                            </CardHeader>
                            <CardContent>
                                <FailureNote failure={answer.failure} />
                            </CardContent>
                        </Card>
                    ) : (
                        <RunResult
                            title={q.answer}
                            verdict={{
                                tone: answer.value.complete ? 'ok' : 'warn',
                                label: t.results[answer.value.complete ? 'complete' : 'partial'],
                            }}
                            meta={[
                                fill(q.answerLine, {
                                    rows: number(answer.value.rows.length),
                                    answered: answer.value.nodes.filter((node) => node.status === 'active').length,
                                    total: answer.value.nodes.filter(
                                        (node) => node.status !== 'excluded' && node.status !== 'not-localized',
                                    ).length,
                                }),
                                answer.value.suppressed
                                    ? fill(q.suppressed, { count: number(answer.value.suppressed) })
                                    : null,
                            ]
                                .filter((part) => part !== null)
                                .join(' · ')}
                            request={request}
                            copyLabel={q.copyRequest}
                            json={answer.value.raw}
                            jsonLabel={q.rawAnswer}
                        >
                            <div className="flex flex-col gap-4">
                                <NodeTable nodes={answer.value.nodes} />
                                {answer.value.rows.length === 0 ? (
                                    <p className="text-sm text-muted-foreground">{q.noRows}</p>
                                ) : (
                                    <Table>
                                        <TableCaption className="sr-only">{q.answer}</TableCaption>
                                        <TableHeader>
                                            <TableRow>
                                                {answer.value.columns.map((column) => (
                                                    <TableHead key={column}>{column}</TableHead>
                                                ))}
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {answer.value.rows.map((row, index) => (
                                                <TableRow key={index}>
                                                    {row.map((value, column) => (
                                                        <TableCell key={column} className="font-mono text-xs">
                                                            {cell(value)}
                                                        </TableCell>
                                                    ))}
                                                </TableRow>
                                            ))}
                                        </TableBody>
                                    </Table>
                                )}
                                {answer.value.queryId ? (
                                    <AppLink href={`/queries/${answer.value.queryId}`} className="text-sm underline">
                                        {q.openRecord}
                                    </AppLink>
                                ) : null}
                            </div>
                        </RunResult>
                    )
                ) : null}
            </div>
        </>
    );
}

QueriesRun.layout = (): FrameProps => ({ crumbs: [{ nav: 'queryConsole' }] });
