// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    AlertTitle,
    Button,
    buttonVariants,
    Card,
    CardContent,
    CardDescription,
    CardHeader,
    CardTitle,
    ConfirmDialog,
    DefinitionList,
    FieldError,
    PageHeader,
    SecretField,
    StatusBadge,
} from '@ferrohealth/ui';
import { Head, Link, router, setLayoutProps } from '@inertiajs/react';
import { CircleAlertIcon, InfoIcon, PlusIcon, Trash2Icon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { FailureNote } from '@/components/FailureNote';
import { ReasonField } from '@/components/OrganisationChanges';
import { TextField } from '@/components/TextField';
import { useConsoleMessages } from '@/lang';
import {
    bindingForm,
    changed,
    newSecret,
    newSetting,
    posted,
    type BindingForm,
    type SecretRow,
    type SettingRow,
} from '@/lib/binding';
import { fill } from '@/lib/format';
import type { Binding, Failure, Part } from '@/types/view';

/** The page's props (`handlers::bindings`). */
type Props = {
    section: string;
    path: string;
    /** The section, `null` when its settings are not a table the form can draw. */
    binding: Part<Binding | null>;
    problems?: Record<string, string> | null;
    failure?: Failure | null;
};

/** The words of the problem the console found with a field, none when it found none. */
type ProblemOf = (field: string) => string | undefined;

/** One setting: its key, which a new one names, and its value. */
function SettingFields({
    setting,
    problem,
    onChange,
    onRemove,
}: Readonly<{
    setting: SettingRow;
    problem: ProblemOf;
    onChange: (next: Partial<SettingRow>) => void;
    onRemove: () => void;
}>) {
    const b = useConsoleMessages().binding;
    const id = `setting-${setting.row}`;
    const name = setting.held ? setting.key : b.newSetting;
    return (
        <li className="flex items-start gap-2">
            <div className="grid min-w-0 flex-1 gap-3 sm:grid-cols-2">
                {setting.held ? null : (
                    <TextField
                        id={`${id}-key`}
                        label={b.key}
                        hint={b.keyHint}
                        problem={problem('key')}
                        value={setting.key}
                        onChange={(key) => onChange({ key })}
                        mono
                    />
                )}
                <div className={setting.held ? 'min-w-0 sm:col-span-2' : 'min-w-0'}>
                    <TextField
                        id={`${id}-value`}
                        label={setting.held ? setting.key : b.value}
                        hint={setting.fixed ? b.fixed : setting.held ? undefined : b.valueHint}
                        problem={problem('value') ?? (setting.held ? problem('key') : undefined)}
                        value={setting.value}
                        onChange={(value) => onChange({ value })}
                        disabled={setting.fixed}
                        mono
                    />
                </div>
            </div>
            {setting.fixed ? null : (
                <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    className="mt-7"
                    aria-label={fill(b.removeNamed, { name })}
                    onClick={onRemove}
                >
                    <Trash2Icon aria-hidden="true" />
                </Button>
            )}
        </li>
    );
}

/** One secret: kept, set or cleared where it is set, and named and set where it is new. */
function SecretFields({
    secret,
    problem,
    onChange,
    onRemove,
}: Readonly<{
    secret: SecretRow;
    problem: ProblemOf;
    onChange: (next: Partial<SecretRow>) => void;
    onRemove: () => void;
}>) {
    const t = useConsoleMessages();
    const b = t.binding;
    const id = `secret-${secret.row}`;
    return (
        <li className="flex flex-col gap-3">
            {secret.held ? null : (
                <div className="flex items-start gap-2">
                    <div className="min-w-0 flex-1">
                        <TextField
                            id={`${id}-key`}
                            label={b.key}
                            hint={b.secretKeyHint}
                            problem={problem('key')}
                            value={secret.key}
                            onChange={(key) => onChange({ key })}
                            mono
                        />
                    </div>
                    <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="mt-7"
                        aria-label={fill(b.removeNamed, { name: b.newSecret })}
                        onClick={onRemove}
                    >
                        <Trash2Icon aria-hidden="true" />
                    </Button>
                </div>
            )}
            <SecretField
                label={secret.held ? secret.key : b.newSecret}
                name={id}
                lines={t.credentials.secretLines}
                set={secret.held}
                required={!secret.held}
                multiline={secret.key.trim().endsWith('client_identity')}
                value={secret.draft}
                onChange={(draft) => onChange({ draft })}
                error={problem('value')}
            />
        </li>
    );
}

/** The confirmation that removes the console's section, with its reason. */
function RemoveDialog({
    open,
    onOpenChange,
    binding,
}: Readonly<{ open: boolean; onOpenChange: (open: boolean) => void; binding: Binding }>) {
    const b = useConsoleMessages().binding;
    const [reason, setReason] = useState('');
    const [removing, setRemoving] = useState(false);
    const remove = () => {
        if (reason.trim() === '') return;
        router.delete(`/resources/bindings/${binding.section}`, {
            data: { base: binding.base, reason },
            onStart: () => setRemoving(true),
            onFinish: () => setRemoving(false),
            onSuccess: () => onOpenChange(false),
        });
    };
    return (
        <ConfirmDialog
            open={open}
            onOpenChange={onOpenChange}
            title={fill(b.removeTitle, { path: binding.path })}
            description={b.removeLine}
            confirmLabel={b.removeConfirm}
            onConfirm={remove}
            processing={removing || reason.trim() === ''}
        >
            <ReasonField id="binding-remove-reason" value={reason} onChange={setReason} />
        </ConfirmDialog>
    );
}

/** The form over one draft of the section. */
function EditForm({
    binding,
    problems,
    failure,
}: Readonly<{ binding: Binding; problems?: Record<string, string> | null; failure?: Failure | null }>) {
    const t = useConsoleMessages();
    const b = t.binding;
    const c = t.change;
    const [form, setForm] = useState<BindingForm>(() => bindingForm(binding));
    const [saving, setSaving] = useState(false);
    const [removing, setRemoving] = useState(false);
    const set = (next: Partial<BindingForm>) => setForm({ ...form, ...next });
    const wordsOf: ProblemOf = (field) => {
        const key = problems?.[field];
        return key ? (b.problems[key] ?? c.problems[key] ?? key) : undefined;
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        router.post(`/resources/bindings/${binding.section}`, posted(form), {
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
                    <AlertTitle>{t.nodeForm.notSaved}</AlertTitle>
                </Alert>
            ) : null}
            <Card>
                <CardHeader>
                    <CardTitle>
                        <h2 className="text-base">{b.settings}</h2>
                    </CardTitle>
                    <CardDescription>{b.settingsLine}</CardDescription>
                </CardHeader>
                <CardContent className="flex flex-col gap-5">
                    {form.settings.length === 0 ? (
                        <p className="text-sm text-muted-foreground">{b.noSettings}</p>
                    ) : (
                        <ul className="flex flex-col gap-5" aria-label={b.settings}>
                            {form.settings.map((setting, position) => (
                                <SettingFields
                                    key={setting.row}
                                    setting={setting}
                                    problem={(field) => wordsOf(`settings.${position}.${field}`)}
                                    onChange={(next) =>
                                        set({
                                            settings: form.settings.map((held) =>
                                                held.row === setting.row ? { ...held, ...next } : held,
                                            ),
                                        })
                                    }
                                    onRemove={() =>
                                        set({ settings: form.settings.filter((held) => held.row !== setting.row) })
                                    }
                                />
                            ))}
                        </ul>
                    )}
                    <FieldError>{wordsOf('settings')}</FieldError>
                    <Button
                        type="button"
                        variant="outline"
                        className="self-start"
                        onClick={() => set({ settings: [...form.settings, newSetting(form.settings)] })}
                    >
                        <PlusIcon aria-hidden="true" />
                        {b.addSetting}
                    </Button>
                </CardContent>
            </Card>
            <Card>
                <CardHeader>
                    <CardTitle>
                        <h2 className="text-base">{b.secrets}</h2>
                    </CardTitle>
                    <CardDescription>{b.secretsLine}</CardDescription>
                </CardHeader>
                <CardContent className="flex flex-col gap-5">
                    {form.secrets.length === 0 ? (
                        <p className="text-sm text-muted-foreground">{b.noSecrets}</p>
                    ) : (
                        <ul className="flex flex-col gap-6" aria-label={b.secrets}>
                            {form.secrets.map((secret, position) => (
                                <SecretFields
                                    key={secret.row}
                                    secret={secret}
                                    problem={(field) => wordsOf(`secrets.${position}.${field}`)}
                                    onChange={(next) =>
                                        set({
                                            secrets: form.secrets.map((held) =>
                                                held.row === secret.row ? { ...held, ...next } : held,
                                            ),
                                        })
                                    }
                                    onRemove={() =>
                                        set({ secrets: form.secrets.filter((held) => held.row !== secret.row) })
                                    }
                                />
                            ))}
                        </ul>
                    )}
                    <Button
                        type="button"
                        variant="outline"
                        className="self-start"
                        onClick={() => set({ secrets: [...form.secrets, newSecret(form.secrets)] })}
                    >
                        <PlusIcon aria-hidden="true" />
                        {b.addSecret}
                    </Button>
                </CardContent>
            </Card>
            <Card>
                <CardContent className="flex flex-col gap-3">
                    <TextField
                        id="binding-reason"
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
                        {binding.approval ? ` ${b.approval}` : null}
                    </p>
                </CardContent>
            </Card>
            <div className="flex flex-wrap gap-2">
                <Button type="submit" disabled={saving || form.reason.trim() === '' || !changed(form, binding)}>
                    {c.save}
                </Button>
                <Link href="/resources" className={buttonVariants({ variant: 'ghost' })}>
                    {c.cancel}
                </Link>
                {binding.owner === 'console' ? (
                    <Button type="button" variant="outline" className="sm:ml-auto" onClick={() => setRemoving(true)}>
                        {b.remove}
                    </Button>
                ) : null}
            </div>
            <RemoveDialog open={removing} onOpenChange={setRemoving} binding={binding} />
        </form>
    );
}

/** A section the configuration file provides: which secrets are set, and that it changes there. */
function FileOwned({ binding }: Readonly<{ binding: Binding }>) {
    const b = useConsoleMessages().binding;
    return (
        <div className="flex max-w-3xl flex-col gap-4">
            <Alert>
                <InfoIcon aria-hidden="true" />
                <AlertDescription>{b.fileOwned}</AlertDescription>
            </Alert>
            <Card>
                <CardContent>
                    <DefinitionList
                        items={[
                            {
                                id: 'secrets',
                                label: b.secretsSet,
                                value: binding.secrets.length === 0 ? b.noSecrets : binding.secrets.join(', '),
                            },
                        ]}
                    />
                </CardContent>
            </Card>
        </div>
    );
}

/** One binding section: its settings and its secrets, which the console changes where it holds them. */
export default function ResourcesBinding({ section, path, binding, problems, failure }: Readonly<Props>) {
    const t = useConsoleMessages();
    const b = t.binding;
    const name = b.names[section] ?? path;
    setLayoutProps({
        crumbs: [
            { nav: 'configuration', href: '/revisions' },
            { nav: 'resources', href: '/resources' },
            { title: name },
        ],
    });
    const held = binding.state === 'read' ? binding.value : null;
    return (
        <>
            <Head title={name} />
            <PageHeader title={name} description={fill(b.line, { path })}>
                {held?.state ? (
                    <StatusBadge tone={held.state === 'running' ? 'ok' : 'info'}>
                        {t.credentials.states[held.state]}
                    </StatusBadge>
                ) : null}
            </PageHeader>
            {binding.state === 'failed' ? (
                <FailureNote failure={binding.failure} />
            ) : held === null ? (
                <Alert>
                    <InfoIcon aria-hidden="true" />
                    <AlertDescription>{b.unreadable}</AlertDescription>
                </Alert>
            ) : held.owner !== null && held.owner !== 'console' ? (
                <FileOwned binding={held} />
            ) : (
                <EditForm binding={held} problems={problems} failure={failure} />
            )}
        </>
    );
}
