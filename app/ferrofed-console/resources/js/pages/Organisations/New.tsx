// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    ChoiceField,
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
    Input,
    PageHeader,
    Stepper,
    type StepState,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps } from '@inertiajs/react';
import { useEffect, useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { memberToml, type MemberForm } from '@/lib/member';
import { nodesOf } from '@/lib/ownership';
import type { Failure, Ownership, Part } from '@/types/view';

/** The form's props (`handlers::membership::create` and `store`). */
type Props = {
    ownership: Part<Ownership>;
    organisation: string | null;
    problems?: Record<string, string> | null;
    failure?: Failure | null;
};

/** The steps of the flow, in order. */
type StepKey = 'organisation' | 'node' | 'endpoint' | 'review';

/** The fields each step holds, which a problem the gateway's console names sends the operator back to. */
const fieldsOf: Record<StepKey, readonly (keyof MemberForm)[]> = {
    organisation: ['organisation', 'organisationName'],
    node: ['node', 'systemId', 'product', 'version'],
    endpoint: ['connectionType', 'endpoint', 'url', 'ehrIdSystem'],
    review: ['reason'],
};

/** One text field of the form, with its hint and the problem the console found. */
function TextField({
    id,
    label,
    hint,
    problem,
    value,
    onChange,
    mono = false,
    disabled = false,
}: Readonly<{
    id: string;
    label: string;
    hint?: string;
    problem?: string;
    value: string;
    onChange: (value: string) => void;
    mono?: boolean;
    disabled?: boolean;
}>) {
    return (
        <Field data-invalid={problem ? true : undefined}>
            <FieldLabel htmlFor={id}>{label}</FieldLabel>
            <Input
                id={id}
                className={mono ? 'font-mono' : undefined}
                value={value}
                onChange={(event) => onChange(event.target.value)}
                autoComplete="off"
                disabled={disabled}
                aria-invalid={problem ? true : undefined}
            />
            {hint ? <FieldDescription>{hint}</FieldDescription> : null}
            <FieldError>{problem}</FieldError>
        </Field>
    );
}

/** The steps that add an organisation with its first node and endpoint, or a node to an organisation. */
export default function OrganisationsNew({ ownership, organisation, problems, failure }: Readonly<Props>) {
    const t = useConsoleMessages();
    const c = t.change;
    const owned = ownership.state === 'read' ? ownership.value : null;
    const existing = organisation ? nodesOf(owned, organisation)[0] : undefined;
    const title = organisation
        ? fill(c.addNodeTitle, { organisation: existing?.organisationName ?? organisation })
        : c.addTitle;
    setLayoutProps({ crumbs: [{ nav: 'organisations', href: '/organisations' }, { title }] });
    const keys: StepKey[] = organisation
        ? ['node', 'endpoint', 'review']
        : ['organisation', 'node', 'endpoint', 'review'];
    const firstWithProblem = keys.find((key) => fieldsOf[key].some((field) => problems?.[field]));
    const [step, setStep] = useState<StepKey>(firstWithProblem ?? (failure ? 'review' : keys[0]!));
    const [form, setForm] = useState<MemberForm>(() => ({
        organisation: organisation ?? '',
        organisationName: existing?.organisationName ?? '',
        node: '',
        systemId: '',
        product: '',
        version: '',
        endpoint: '',
        url: '',
        connectionType: 'openehr-rest-query',
        ehrIdSystem: '',
        reason: '',
    }));
    const [saving, setSaving] = useState(false);
    const set = (next: Partial<MemberForm>) => setForm({ ...form, ...next });
    // A problem the server names stands on its own step, which the page keeps while it is answered.
    useEffect(() => {
        if (firstWithProblem) setStep(firstWithProblem);
    }, [problems, firstWithProblem]);
    const taken = owned?.nodes.some((held) => held.node === form.node.trim()) ?? false;
    const problem = (field: keyof MemberForm) => {
        if (field === 'node' && taken) return c.problems.nodeTaken;
        return problems?.[field] ? c.problems[problems[field]] : undefined;
    };
    const at = keys.indexOf(step);
    const names: Record<StepKey, [string, string]> = {
        organisation: [c.stepOrganisation, c.stepOrganisationLine],
        node: [organisation ? c.stepNodeOnly : c.stepNode, c.stepNodeLine],
        endpoint: [c.stepEndpoint, c.stepEndpointLine],
        review: [c.stepReview, c.stepReviewLine],
    };
    const stateOf = (index: number): StepState => (index < at ? 'done' : index === at ? 'current' : 'todo');
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        if (step !== 'review') {
            setStep(keys[at + 1] ?? 'review');
            return;
        }
        const address = organisation ? `/organisations/new?organisation=${organisation}` : '/organisations/new';
        router.post(address, form, {
            preserveState: true,
            onStart: () => setSaving(true),
            onFinish: () => setSaving(false),
        });
    };
    const head = owned?.head ?? null;

    return (
        <>
            <Head title={title} />
            <PageHeader title={title} description={c.addLine} />
            {ownership.state === 'failed' ? <FailureNote failure={ownership.failure} /> : null}
            <div className="flex max-w-2xl flex-col gap-6">
                <Stepper
                    label={c.steps}
                    orientation="horizontal"
                    steps={keys.map((key, index) => ({
                        id: key,
                        title: names[key][0],
                        state: stateOf(index),
                        detail: names[key][1],
                    }))}
                />
                <form onSubmit={submit} className="flex flex-col gap-4">
                    {failure ? <FailureNote failure={failure} /> : null}
                    <Card>
                        <CardHeader>
                            <CardTitle>
                                <h2>{names[step][0]}</h2>
                            </CardTitle>
                            {step === 'review' ? (
                                <CardDescription>
                                    {head === null ? c.reviewFirst : fill(c.reviewLine, { next: head + 1, base: head })}
                                </CardDescription>
                            ) : null}
                        </CardHeader>
                        <CardContent className="flex flex-col gap-5">
                            {step === 'organisation' ? (
                                <>
                                    <TextField
                                        id="member-organisation"
                                        label={c.organisationId}
                                        hint={c.organisationIdHint}
                                        problem={problem('organisation')}
                                        value={form.organisation}
                                        onChange={(value) => set({ organisation: value })}
                                        mono
                                    />
                                    <TextField
                                        id="member-organisation-name"
                                        label={c.name}
                                        hint={c.nameHint}
                                        value={form.organisationName}
                                        onChange={(value) => set({ organisationName: value })}
                                    />
                                </>
                            ) : null}
                            {step === 'node' ? (
                                <>
                                    <TextField
                                        id="member-node"
                                        label={c.nodeId}
                                        hint={c.nodeIdHint}
                                        problem={problem('node')}
                                        value={form.node}
                                        onChange={(value) => set({ node: value })}
                                        mono
                                    />
                                    <TextField
                                        id="member-system-id"
                                        label={c.systemId}
                                        hint={c.systemIdHint}
                                        problem={problem('systemId')}
                                        value={form.systemId}
                                        onChange={(value) => set({ systemId: value })}
                                        mono
                                    />
                                    <div className="grid gap-4 sm:grid-cols-2">
                                        <TextField
                                            id="member-product"
                                            label={c.product}
                                            hint={c.optional}
                                            value={form.product}
                                            onChange={(value) => set({ product: value })}
                                        />
                                        <TextField
                                            id="member-version"
                                            label={c.version}
                                            hint={c.optional}
                                            value={form.version}
                                            onChange={(value) => set({ version: value })}
                                        />
                                    </div>
                                </>
                            ) : null}
                            {step === 'endpoint' ? (
                                <>
                                    <ChoiceField
                                        legend={c.kind}
                                        name="connection-type"
                                        choices={[
                                            {
                                                value: 'openehr-rest-query',
                                                title: c.kindQuery,
                                                description: c.kindQueryLine,
                                            },
                                            { value: 'hl7-fhir-rest', title: c.kindFhir, description: c.kindFhirLine },
                                        ]}
                                        value={form.connectionType}
                                        onChange={(value) =>
                                            set({ connectionType: value as MemberForm['connectionType'] })
                                        }
                                    />
                                    <TextField
                                        id="member-endpoint"
                                        label={c.endpointId}
                                        hint={c.endpointIdHint}
                                        problem={problem('endpoint')}
                                        value={form.endpoint}
                                        onChange={(value) => set({ endpoint: value })}
                                        mono
                                    />
                                    <TextField
                                        id="member-url"
                                        label={c.url}
                                        hint={c.urlHint}
                                        problem={problem('url')}
                                        value={form.url}
                                        onChange={(value) => set({ url: value })}
                                        mono
                                    />
                                    {form.connectionType === 'hl7-fhir-rest' ? (
                                        <TextField
                                            id="member-ehr-id-system"
                                            label={c.ehrIdSystem}
                                            hint={c.ehrIdSystemHint}
                                            value={form.ehrIdSystem}
                                            onChange={(value) => set({ ehrIdSystem: value })}
                                            mono
                                        />
                                    ) : null}
                                    <p className="text-sm text-muted-foreground">{c.credentialsLater}</p>
                                </>
                            ) : null}
                            {step === 'review' ? (
                                <>
                                    <pre
                                        role="region"
                                        aria-label={c.stepReview}
                                        tabIndex={0}
                                        className="overflow-x-auto rounded-md border bg-muted/40 p-3 font-mono text-xs leading-relaxed"
                                    >
                                        {memberToml(form)
                                            .map((line) => `+ ${line}`)
                                            .join('\n')}
                                    </pre>
                                    <TextField
                                        id="member-reason"
                                        label={c.reason}
                                        hint={c.reasonHint}
                                        problem={problem('reason')}
                                        value={form.reason}
                                        onChange={(value) => set({ reason: value })}
                                    />
                                </>
                            ) : null}
                        </CardContent>
                    </Card>
                    <div className="flex flex-wrap gap-2">
                        <Button
                            type="submit"
                            disabled={saving || ownership.state === 'failed' || (step === 'node' && taken)}
                        >
                            {step === 'review' ? c.save : c.next}
                        </Button>
                        {at > 0 ? (
                            <Button type="button" variant="outline" onClick={() => setStep(keys[at - 1] ?? keys[0]!)}>
                                {c.back}
                            </Button>
                        ) : null}
                        <Link href="/organisations" className={buttonVariants({ variant: 'ghost' })}>
                            {c.cancel}
                        </Link>
                    </div>
                </form>
            </div>
        </>
    );
}
