// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertTitle,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardHeader,
    CardTitle,
    Checkbox,
    FieldError,
    Input,
    PageHeader,
    SwitchField,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps } from '@inertiajs/react';
import { CircleAlertIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useId, useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { TextField } from '@/components/TextField';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { changed, newEndpoint, nodeForm, offered, posted, type EndpointRow, type NodeForm } from '@/lib/node-form';
import type { ConnectionType, Failure, NodeDraft, Part } from '@/types/view';

/** The form's props (`handlers::nodes`). */
type Props = {
    id: string;
    draft: Part<NodeDraft>;
    problems?: Record<string, string> | null;
    failure?: Failure | null;
};

/** The words of the problem the console found with a field, none when it found none. */
type ProblemOf = (field: string) => string | undefined;

/** The categories a FHIR endpoint serves, one checkbox each. */
function Categories({
    held,
    value,
    problem,
    onChange,
}: Readonly<{
    held: readonly string[];
    value: readonly string[];
    problem?: string;
    onChange: (value: string[]) => void;
}>) {
    const n = useConsoleMessages().nodeForm;
    const id = useId();
    return (
        <fieldset className="flex flex-col gap-2" aria-describedby={problem ? `${id}-problem` : undefined}>
            <legend className="mb-2 text-sm font-medium">{n.categories}</legend>
            <div className="grid gap-2 sm:grid-cols-2">
                {offered(held).map((category) => (
                    <label key={category} className="flex min-w-0 items-center gap-2 text-sm">
                        <Checkbox
                            checked={value.includes(category)}
                            onCheckedChange={(checked) =>
                                onChange(checked ? [...value, category] : value.filter((served) => served !== category))
                            }
                        />
                        <span className="wrap-anywhere">{n.categoryNames[category] ?? category}</span>
                    </label>
                ))}
            </div>
            <FieldError id={`${id}-problem`}>{problem}</FieldError>
        </fieldset>
    );
}

/** The profiles a FHIR endpoint's documents follow, one row each. */
function Profiles({
    value,
    problem,
    onChange,
}: Readonly<{ value: readonly string[]; problem?: string; onChange: (value: string[]) => void }>) {
    const n = useConsoleMessages().nodeForm;
    const id = useId();
    const at = (position: number, text: string) =>
        onChange(value.map((profile, index) => (index === position ? text : profile)));
    return (
        <fieldset className="flex flex-col gap-2" aria-describedby={problem ? `${id}-problem` : undefined}>
            <legend className="mb-2 text-sm font-medium">{n.profiles}</legend>
            {value.map((profile, position) => (
                // A profile has no key of its own: a row is its place in the list.
                <div key={position} className="flex gap-2">
                    <Input
                        aria-label={fill(n.profile, { position: position + 1 })}
                        className="font-mono"
                        value={profile}
                        onChange={(event) => at(position, event.target.value)}
                        autoComplete="off"
                    />
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        aria-label={fill(n.removeProfile, { position: position + 1 })}
                        onClick={() => onChange(value.filter((_, index) => index !== position))}
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </div>
            ))}
            <Button type="button" variant="outline" className="self-start" onClick={() => onChange([...value, ''])}>
                <PlusIcon aria-hidden="true" />
                {n.addProfile}
            </Button>
            <FieldError id={`${id}-problem`}>{problem}</FieldError>
        </fieldset>
    );
}

/** One endpoint: its address, whether it is in service, and what a FHIR endpoint serves. */
function EndpointCard({
    endpoint,
    held,
    problem,
    onChange,
    onRemove,
}: Readonly<{
    endpoint: EndpointRow;
    held: readonly string[];
    problem: ProblemOf;
    onChange: (next: Partial<EndpointRow>) => void;
    onRemove: () => void;
}>) {
    const t = useConsoleMessages();
    const c = t.change;
    const n = t.nodeForm;
    const id = `endpoint-${endpoint.row}`;
    const fhir = endpoint.connectionType === 'hl7-fhir-rest';
    const name = endpoint.held ?? (fhir ? n.newFhir : n.newQuery);
    return (
        <Card role="group" aria-label={name}>
            <CardHeader className="flex flex-wrap items-start justify-between gap-2">
                <div className="flex min-w-0 flex-col gap-1">
                    <CardTitle>
                        <h2 className={endpoint.held ? 'font-mono text-base wrap-anywhere' : 'text-base'}>{name}</h2>
                    </CardTitle>
                    <p className="text-sm text-muted-foreground">{fhir ? c.kindFhir : c.kindQuery}</p>
                </div>
                <Button type="button" variant="outline" aria-label={fill(n.removeNamed, { name })} onClick={onRemove}>
                    <Trash2Icon aria-hidden="true" />
                    {n.remove}
                </Button>
            </CardHeader>
            <CardContent className="flex flex-col gap-5">
                {endpoint.held ? (
                    <FieldError>{problem('id')}</FieldError>
                ) : (
                    <TextField
                        id={`${id}-id`}
                        label={c.endpointId}
                        hint={c.endpointIdHint}
                        problem={problem('id')}
                        value={endpoint.id}
                        onChange={(value) => onChange({ id: value })}
                        mono
                    />
                )}
                <TextField
                    id={`${id}-url`}
                    label={c.url}
                    hint={c.urlHint}
                    problem={problem('url')}
                    value={endpoint.url}
                    onChange={(url) => onChange({ url })}
                    mono
                />
                {fhir ? (
                    <>
                        <Categories
                            held={held}
                            value={endpoint.categories}
                            problem={problem('categories')}
                            onChange={(categories) => onChange({ categories })}
                        />
                        <Profiles
                            value={endpoint.profiles}
                            problem={problem('profiles')}
                            onChange={(profiles) => onChange({ profiles })}
                        />
                        <TextField
                            id={`${id}-ehr-id-system`}
                            label={c.ehrIdSystem}
                            hint={c.ehrIdSystemHint}
                            problem={problem('ehrIdSystem')}
                            value={endpoint.ehrIdSystem}
                            onChange={(ehrIdSystem) => onChange({ ehrIdSystem })}
                            mono
                        />
                    </>
                ) : null}
                <SwitchField
                    label={n.inService}
                    description={n.inServiceLine}
                    name={`${id}-in-service`}
                    checked={endpoint.inService}
                    onChange={(inService) => onChange({ inService })}
                />
            </CardContent>
        </Card>
    );
}

/** The form over one draft of the node. */
function EditForm({ id, draft, problems, failure }: Readonly<Omit<Props, 'draft'> & { draft: NodeDraft }>) {
    const t = useConsoleMessages();
    const c = t.change;
    const n = t.nodeForm;
    const [form, setForm] = useState<NodeForm>(() => nodeForm(draft));
    const [saving, setSaving] = useState(false);
    const set = (next: Partial<NodeForm>) => setForm({ ...form, ...next });
    const endpoint = (row: number, next: Partial<EndpointRow>) =>
        set({ endpoints: form.endpoints.map((held) => (held.row === row ? { ...held, ...next } : held)) });
    const add = (type: ConnectionType) => set({ endpoints: [...form.endpoints, newEndpoint(form.endpoints, type)] });
    const wordsOf: ProblemOf = (field) => {
        const key = problems?.[field];
        return key ? (n.problems[key] ?? c.problems[key] ?? key) : undefined;
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.post(`/nodes/${id}/edit`, posted(form), {
            preserveState: true,
            preserveScroll: 'errors',
            onStart: () => setSaving(true),
            onFinish: () => setSaving(false),
        });
    };
    return (
        <form onSubmit={submit} className="flex max-w-3xl flex-col gap-4">
            {failure ? <FailureNote failure={failure} /> : null}
            {problems ? (
                <Alert variant="destructive">
                    <CircleAlertIcon aria-hidden="true" />
                    <AlertTitle>{n.notSaved}</AlertTitle>
                </Alert>
            ) : null}
            <Card>
                <CardHeader>
                    <CardTitle>
                        <h2 className="text-base">{c.stepNodeOnly}</h2>
                    </CardTitle>
                </CardHeader>
                <CardContent className="flex flex-col gap-5">
                    <TextField
                        id="node-system-id"
                        label={c.systemId}
                        hint={c.systemIdHint}
                        problem={wordsOf('systemId')}
                        value={form.systemId}
                        onChange={(systemId) => set({ systemId })}
                        mono
                    />
                    <div className="grid gap-4 sm:grid-cols-2">
                        <TextField
                            id="node-product"
                            label={c.product}
                            hint={c.optional}
                            value={form.product}
                            onChange={(product) => set({ product })}
                        />
                        <TextField
                            id="node-version"
                            label={c.version}
                            hint={c.optional}
                            value={form.version}
                            onChange={(version) => set({ version })}
                        />
                    </div>
                </CardContent>
            </Card>
            {form.endpoints.map((held, position) => (
                <EndpointCard
                    key={held.row}
                    endpoint={held}
                    held={draft.endpoints.find((drawn) => drawn.id === held.held)?.categories ?? []}
                    problem={(field) => wordsOf(`endpoints.${position}.${field}`)}
                    onChange={(next) => endpoint(held.row, next)}
                    onRemove={() => set({ endpoints: form.endpoints.filter((other) => other.row !== held.row) })}
                />
            ))}
            <FieldError>{wordsOf('endpoints')}</FieldError>
            <div className="flex flex-wrap gap-2">
                <Button type="button" variant="outline" onClick={() => add('openehr-rest-query')}>
                    <PlusIcon aria-hidden="true" />
                    {n.addQuery}
                </Button>
                <Button type="button" variant="outline" onClick={() => add('hl7-fhir-rest')}>
                    <PlusIcon aria-hidden="true" />
                    {n.addFhir}
                </Button>
            </div>
            <Card>
                <CardContent className="flex flex-col gap-3">
                    <TextField
                        id="node-reason"
                        label={c.reason}
                        hint={c.reasonHint}
                        problem={wordsOf('reason')}
                        value={form.reason}
                        onChange={(reason) => set({ reason })}
                    />
                    <p className="text-sm text-muted-foreground">
                        {form.base === null
                            ? c.reviewFirst
                            : fill(c.reviewLine, { next: form.base + 1, base: form.base })}
                    </p>
                </CardContent>
            </Card>
            <div className="flex flex-wrap gap-2">
                <Button type="submit" disabled={saving || form.reason.trim() === '' || !changed(form, draft)}>
                    {c.save}
                </Button>
                <Link href={`/nodes/${id}`} className={buttonVariants({ variant: 'ghost' })}>
                    {c.cancel}
                </Link>
            </div>
        </form>
    );
}

/** The form that changes a node the console holds and its endpoints. */
export default function NodesEdit({ id, draft, problems, failure }: Readonly<Props>) {
    const t = useConsoleMessages();
    const c = t.change;
    const n = t.nodeForm;
    const title = fill(n.title, { node: id });
    setLayoutProps({
        crumbs: [{ nav: 'allNodes', href: '/nodes' }, { title: id, href: `/nodes/${id}` }, { title: c.edit }],
    });
    return (
        <>
            <Head title={title} />
            <PageHeader
                title={title}
                description={
                    draft.state === 'read' ? fill(n.line, { organisation: draft.value.organisation }) : undefined
                }
            />
            {draft.state === 'failed' ? (
                <FailureNote failure={draft.failure} />
            ) : (
                <EditForm id={id} draft={draft.value} problems={problems} failure={failure} />
            )}
        </>
    );
}
