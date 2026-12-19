// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Button,
    buttonVariants,
    Card,
    CardContent,
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
    FileDropzone,
    Input,
    PageHeader,
    SwitchField,
    Textarea,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps } from '@inertiajs/react';
import { useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import { nextVersion, parametersOf } from '@/lib/stored';
import type { Failure, Part, StoredOffers } from '@/types/view';

/** The form's props (`handlers::stored_queries::create` and `store`). */
type Props = {
    offers: Part<StoredOffers>;
    name: string | null;
    newest: string | null;
    problems?: Record<string, string> | null;
    failure?: Failure | null;
};

/** What the form posts (`handlers::stored_queries::VersionForm`). */
type Form = { name: string; version: string; aql: string; distribute: boolean };

/** The form for a new stored-query version. */
export default function StoredQueriesNew({ offers, name, newest, problems, failure }: Readonly<Props>) {
    const s = useConsoleMessages().stored;
    setLayoutProps({ crumbs: [{ nav: 'storedQueries', href: '/stored-queries' }, { title: s.newVersion }] });
    const offered = offers.state === 'read' ? offers.value : null;
    const [form, setForm] = useState<Form>(() => ({
        name: name ?? '',
        version: nextVersion(newest),
        aql: '',
        distribute: offered?.fanOut ?? false,
    }));
    const [file, setFile] = useState<File | null>(null);
    const [saving, setSaving] = useState(false);
    const set = (next: Partial<Form>) => setForm({ ...form, ...next });
    const problem = (field: string) => (problems?.[field] ? s.problems[problems[field]] : undefined);
    const load = (chosen: File | null) => {
        setFile(chosen);
        if (chosen) void chosen.text().then((aql) => setForm((current) => ({ ...current, aql })));
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.post('/stored-queries/new', form, {
            preserveState: true,
            onStart: () => setSaving(true),
            onFinish: () => setSaving(false),
        });
    };
    const parameters = parametersOf(form.aql);

    return (
        <>
            <Head title={s.formTitle} />
            <PageHeader title={s.formTitle} description={s.formLine} />
            <form onSubmit={submit} className="flex max-w-3xl flex-col gap-4">
                {failure ? <FailureNote failure={failure} /> : null}
                {offers.state === 'failed' ? <FailureNote failure={offers.failure} /> : null}
                <Card>
                    <CardContent className="flex flex-col gap-5">
                        <FileDropzone
                            label={s.loadFile}
                            description={s.loadFileHint}
                            accept=".aql,text/plain"
                            name="aql-file"
                            file={file}
                            onChange={load}
                        />
                        <div className="grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem]">
                            <Field data-invalid={problem('name') ? true : undefined}>
                                <FieldLabel htmlFor="stored-name">{s.nameLabel}</FieldLabel>
                                <Input
                                    id="stored-name"
                                    className="font-mono"
                                    value={form.name}
                                    onChange={(event) => set({ name: event.target.value })}
                                    autoComplete="off"
                                    aria-invalid={problem('name') ? true : undefined}
                                />
                                <FieldDescription>{s.nameHint}</FieldDescription>
                                <FieldError>{problem('name')}</FieldError>
                            </Field>
                            <Field data-invalid={problem('version') ? true : undefined}>
                                <FieldLabel htmlFor="stored-version">{s.versionLabel}</FieldLabel>
                                <Input
                                    id="stored-version"
                                    className="font-mono"
                                    value={form.version}
                                    onChange={(event) => set({ version: event.target.value })}
                                    autoComplete="off"
                                    aria-invalid={problem('version') ? true : undefined}
                                />
                                <FieldDescription>
                                    {newest
                                        ? fill(s.versionNewest, { newest, next: nextVersion(newest) })
                                        : s.versionHint}
                                </FieldDescription>
                                <FieldError>{problem('version')}</FieldError>
                            </Field>
                        </div>
                        <Field data-invalid={problem('aql') ? true : undefined}>
                            <FieldLabel htmlFor="stored-aql">{s.aqlLabel}</FieldLabel>
                            <Textarea
                                id="stored-aql"
                                className="min-h-56 font-mono text-sm"
                                value={form.aql}
                                onChange={(event) => set({ aql: event.target.value })}
                                spellCheck={false}
                                aria-invalid={problem('aql') ? true : undefined}
                            />
                            <FieldDescription>
                                {s.aqlHint}{' '}
                                {parameters.length > 0
                                    ? fill(s.parametersFound, { names: parameters.join(', ') })
                                    : s.noParameters}
                            </FieldDescription>
                            <FieldError>{problem('aql')}</FieldError>
                        </Field>
                        {offered?.fanOut ? (
                            <SwitchField
                                label={s.distribute}
                                description={s.distributeHint}
                                name="distribute"
                                checked={form.distribute}
                                onChange={(distribute) => set({ distribute })}
                            />
                        ) : (
                            <p className="text-sm text-muted-foreground">{s.distributeOff}</p>
                        )}
                    </CardContent>
                </Card>
                <div className="flex gap-2">
                    <Button type="submit" disabled={saving || offered?.registry === false}>
                        {s.save}
                    </Button>
                    <Link href="/stored-queries" className={buttonVariants({ variant: 'ghost' })}>
                        {s.cancel}
                    </Link>
                </div>
            </form>
        </>
    );
}
