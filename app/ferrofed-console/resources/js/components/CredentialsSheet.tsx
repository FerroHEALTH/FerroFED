// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
    Alert,
    AlertDescription,
    Button,
    ChoiceField,
    DefinitionList,
    Field,
    FieldDescription,
    FieldLabel,
    Input,
    SegmentedChoice,
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
    StatusBadge,
    SwitchField,
    Textarea,
} from '@ferrohealth/ui';
import { router } from '@inertiajs/react';
import { InfoIcon } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { ReasonField } from '@/components/OrganisationChanges';
import { useConsoleMessages } from '@/lang';
import { fill } from '@/lib/format';
import {
    methodOf,
    saveable,
    secretSet,
    shownAs,
    withMethod,
    type CredentialsDraft,
    type SecretMode,
    type SheetMethod,
} from '@/lib/credentials';
import type { Credentials, Part } from '@/types/view';

/** The draft a sheet starts from: the credentials as the console holds them, or none. */
function draftOf(held: Credentials | null): CredentialsDraft {
    const settings = held?.settings ?? null;
    const method = methodOf(held);
    const set = secretSet(held, method);
    return {
        method,
        server: settings?.server ?? '',
        clientId: settings?.clientId ?? '',
        scope: settings?.scope ?? '',
        certificateBound: settings?.certificateBound ?? false,
        user: settings?.user ?? '',
        secret: set || method === 'oauth' ? 'keep' : 'value',
        secretValue: '',
        secretFile: '',
        reason: '',
    };
}

/** The method's one secret: kept, set by a value or a file, or cleared; never shown. */
function SecretField({
    label,
    hint,
    set,
    required,
    multiline,
    draft,
    onChange,
}: Readonly<{
    label: string;
    hint?: string;
    set: boolean;
    required: boolean;
    multiline: boolean;
    draft: CredentialsDraft;
    onChange: (draft: CredentialsDraft) => void;
}>) {
    const k = useConsoleMessages().credentials;
    const modes: SecretMode[] = required ? ['keep', 'value', 'file'] : ['keep', 'value', 'file', 'clear'];
    return (
        <Field>
            <span aria-hidden="true" className="text-sm font-medium">
                {label}
            </span>
            <SegmentedChoice
                label={label}
                name="credentials-secret"
                choices={modes.map((mode) => ({ value: mode, label: k.modes[mode] }))}
                value={draft.secret}
                onChange={(secret) => onChange({ ...draft, secret: secret as SecretMode })}
            />
            <FieldDescription>
                {draft.secret === 'keep' && !set ? k.notSet : k.modeLines[draft.secret]}
            </FieldDescription>
            {draft.secret === 'value' ? (
                <>
                    <FieldLabel htmlFor="credentials-secret-value">{k.value}</FieldLabel>
                    {multiline ? (
                        <Textarea
                            id="credentials-secret-value"
                            className="font-mono text-xs"
                            value={draft.secretValue}
                            onChange={(event) => onChange({ ...draft, secretValue: event.target.value })}
                            autoComplete="off"
                            spellCheck={false}
                        />
                    ) : (
                        <Input
                            id="credentials-secret-value"
                            type="password"
                            value={draft.secretValue}
                            onChange={(event) => onChange({ ...draft, secretValue: event.target.value })}
                            autoComplete="new-password"
                        />
                    )}
                    {hint ? <FieldDescription>{hint}</FieldDescription> : null}
                </>
            ) : null}
            {draft.secret === 'file' ? (
                <>
                    <FieldLabel htmlFor="credentials-secret-file">{k.file}</FieldLabel>
                    <Input
                        id="credentials-secret-file"
                        className="font-mono"
                        value={draft.secretFile}
                        onChange={(event) => onChange({ ...draft, secretFile: event.target.value })}
                        autoComplete="off"
                    />
                    <FieldDescription>{k.fileHint}</FieldDescription>
                </>
            ) : null}
        </Field>
    );
}

/** What the configuration file provides for an endpoint: who owns it and which secrets are set. */
function FileOwned({ held }: Readonly<{ held: Credentials }>) {
    const k = useConsoleMessages().credentials;
    return (
        <div className="flex flex-col gap-4 px-4">
            <Alert>
                <InfoIcon aria-hidden="true" />
                <AlertDescription>{k.fileOwned}</AlertDescription>
            </Alert>
            <DefinitionList
                items={[
                    {
                        id: 'secrets',
                        label: k.secretsSet,
                        value:
                            held.secrets.length === 0
                                ? k.noSecrets
                                : held.secrets.map((key) => k.secretNames[key] ?? key).join(', '),
                    },
                ]}
            />
        </div>
    );
}

/**
 * The sheet that sets how the gateway signs in to one endpoint. It saves a revision with the
 * endpoint's `[credentials."<endpoint id>"]` as it sets them, every key it does not draw kept; a
 * secret is written and never read back. Credentials the configuration file provides are shown
 * read-only.
 */
export function CredentialsSheet({
    open,
    onOpenChange,
    endpoint,
    held,
}: Readonly<{
    open: boolean;
    onOpenChange: (open: boolean) => void;
    endpoint: string;
    held: Credentials | null;
}>) {
    const t = useConsoleMessages();
    const k = t.credentials;
    const c = t.change;
    const [draft, setDraft] = useState(() => draftOf(held));
    const [saving, setSaving] = useState(false);
    const fileOwned = held !== null && held.owner !== 'console';
    const set = secretSet(held, draft.method);
    const ready = saveable(draft, held);
    const options = {
        preserveScroll: true,
        onStart: () => setSaving(true),
        onFinish: () => setSaving(false),
        onSuccess: () => onOpenChange(false),
    };
    const submit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        if (!ready) return;
        const url = `/endpoints/${endpoint}/credentials`;
        if (draft.method === 'none') {
            router.delete(url, { ...options, data: { reason: draft.reason } });
        } else {
            router.put(url, { ...draft }, options);
        }
    };
    const methods = (['oauth', 'mutualTls', 'basic', 'none'] as const).map((method) => ({
        value: method,
        title: k.methods[method],
        description: k.methodLines[method],
    }));
    const choices =
        draft.method === 'other'
            ? [...methods, { value: 'other', title: k.methods.other, description: k.methodLines.other }]
            : methods;

    return (
        <Sheet open={open} onOpenChange={onOpenChange}>
            <SheetContent side="right" className="sm:max-w-md">
                <form onSubmit={submit} className="flex h-full flex-col">
                    <SheetHeader>
                        <SheetTitle>{fill(k.title, { endpoint })}</SheetTitle>
                        <SheetDescription>{k.line}</SheetDescription>
                        {held?.state ? (
                            <div>
                                <StatusBadge tone={held.state === 'running' ? 'ok' : 'info'}>
                                    {k.states[held.state]}
                                </StatusBadge>
                            </div>
                        ) : null}
                    </SheetHeader>
                    {fileOwned ? (
                        <FileOwned held={held} />
                    ) : (
                        <div className="flex flex-1 flex-col gap-5 overflow-y-auto px-4">
                            <ChoiceField
                                legend={k.method}
                                name="credentials-method"
                                choices={choices}
                                value={draft.method}
                                onChange={(method) => setDraft(withMethod(draft, method as SheetMethod, held))}
                            />
                            {draft.method === 'oauth' ? (
                                <>
                                    <Field>
                                        <FieldLabel htmlFor="credentials-server">{k.server}</FieldLabel>
                                        <Input
                                            id="credentials-server"
                                            className="font-mono"
                                            value={draft.server}
                                            onChange={(event) => setDraft({ ...draft, server: event.target.value })}
                                            autoComplete="off"
                                        />
                                        <FieldDescription>{k.serverHint}</FieldDescription>
                                    </Field>
                                    <Field>
                                        <FieldLabel htmlFor="credentials-client-id">{k.clientId}</FieldLabel>
                                        <Input
                                            id="credentials-client-id"
                                            className="font-mono"
                                            value={draft.clientId}
                                            onChange={(event) => setDraft({ ...draft, clientId: event.target.value })}
                                            autoComplete="off"
                                        />
                                    </Field>
                                    <SecretField
                                        label={k.clientSecret}
                                        set={set}
                                        required={false}
                                        multiline={false}
                                        draft={draft}
                                        onChange={setDraft}
                                    />
                                    <Field>
                                        <FieldLabel htmlFor="credentials-scope">{k.scope}</FieldLabel>
                                        <Input
                                            id="credentials-scope"
                                            className="font-mono"
                                            value={draft.scope}
                                            onChange={(event) => setDraft({ ...draft, scope: event.target.value })}
                                            autoComplete="off"
                                        />
                                    </Field>
                                    <SwitchField
                                        label={k.certificateBound}
                                        description={k.certificateBoundLine}
                                        name="credentials-certificate-bound"
                                        checked={draft.certificateBound}
                                        onChange={(certificateBound) => setDraft({ ...draft, certificateBound })}
                                    />
                                </>
                            ) : null}
                            {draft.method === 'basic' ? (
                                <>
                                    <Field>
                                        <FieldLabel htmlFor="credentials-user">{k.user}</FieldLabel>
                                        <Input
                                            id="credentials-user"
                                            value={draft.user}
                                            onChange={(event) => setDraft({ ...draft, user: event.target.value })}
                                            autoComplete="off"
                                        />
                                    </Field>
                                    <SecretField
                                        label={k.password}
                                        set={set}
                                        required
                                        multiline={false}
                                        draft={draft}
                                        onChange={setDraft}
                                    />
                                </>
                            ) : null}
                            {draft.method === 'mutualTls' ? (
                                <SecretField
                                    label={k.identity}
                                    hint={k.identityHint}
                                    set={set}
                                    required
                                    multiline
                                    draft={draft}
                                    onChange={setDraft}
                                />
                            ) : null}
                            <ReasonField
                                id="credentials-reason"
                                value={draft.reason}
                                onChange={(reason) => setDraft({ ...draft, reason })}
                            />
                            <p className="text-sm text-muted-foreground">{k.revisionLine}</p>
                        </div>
                    )}
                    <SheetFooter>
                        {fileOwned ? null : (
                            <Button type="submit" disabled={saving || !ready}>
                                {c.save}
                            </Button>
                        )}
                        <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
                            {fileOwned ? k.close : c.cancel}
                        </Button>
                    </SheetFooter>
                </form>
            </SheetContent>
        </Sheet>
    );
}

/** The endpoint whose credentials sheet is open, opened from a row or from `?credentials=<endpoint>`. */
export function useCredentialsSheet(credentials: Part<Credentials[]>, url: string) {
    const held = credentials.state === 'read' ? credentials.value : null;
    const [endpoint, setEndpoint] = useState<string | null>(
        () => new URLSearchParams(url.split('?')[1] ?? '').get('credentials') || null,
    );
    const heldOf = (id: string) => held?.find((item) => item.endpoint === id) ?? null;
    const sheet =
        endpoint === null || held === null ? null : (
            <CredentialsSheet
                key={endpoint}
                open
                onOpenChange={(open) => {
                    if (!open) setEndpoint(null);
                }}
                endpoint={endpoint}
                held={heldOf(endpoint)}
            />
        );
    return { readable: held !== null, heldOf, open: setEndpoint, sheet };
}

/** An endpoint's credentials in a table: its method, which opens its sheet. */
export function CredentialsCell({
    endpoint,
    held,
    readable,
    onOpen,
}: Readonly<{ endpoint: string; held: Credentials | null; readable: boolean; onOpen: (endpoint: string) => void }>) {
    const k = useConsoleMessages().credentials;
    if (!readable) return <span className="text-muted-foreground">–</span>;
    const label = k.shown[shownAs(held)];
    return (
        <Button
            type="button"
            variant="link"
            className="h-auto p-0"
            aria-label={`${label}, ${fill(k.title, { endpoint })}`}
            onClick={() => onOpen(endpoint)}
        >
            {label}
        </Button>
    );
}
