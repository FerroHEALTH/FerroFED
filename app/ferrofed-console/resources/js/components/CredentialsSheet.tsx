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
    SecretField,
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
    StatusBadge,
    SwitchField,
    secretDraft,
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
    secretPart,
    secretRequired,
    secretSet,
    shownAs,
    withMethod,
    withSecret,
    type CredentialsDraft,
    type SheetMethod,
} from '@/lib/credentials';
import type { Credentials, Part } from '@/types/view';

/** The draft a sheet starts from: the credentials as the console holds them, or none. */
function draftOf(held: Credentials | null): CredentialsDraft {
    const settings = held?.settings ?? null;
    const method = methodOf(held);
    const initial = secretDraft(secretSet(held, method), secretRequired(method));
    return {
        method,
        server: settings?.server ?? '',
        clientId: settings?.clientId ?? '',
        scope: settings?.scope ?? '',
        certificateBound: settings?.certificateBound ?? false,
        user: settings?.user ?? '',
        secret: initial.mode,
        secretValue: initial.value,
        secretFile: initial.file,
        reason: '',
    };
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
                                        name="credentials-secret"
                                        lines={k.secretLines}
                                        set={set}
                                        value={secretPart(draft)}
                                        onChange={(secret) => setDraft(withSecret(draft, secret))}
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
                                        name="credentials-secret"
                                        lines={k.secretLines}
                                        set={set}
                                        required
                                        value={secretPart(draft)}
                                        onChange={(secret) => setDraft(withSecret(draft, secret))}
                                    />
                                </>
                            ) : null}
                            {draft.method === 'mutualTls' ? (
                                <SecretField
                                    label={k.identity}
                                    name="credentials-secret"
                                    lines={k.secretLines}
                                    hint={k.identityHint}
                                    set={set}
                                    required
                                    multiline
                                    value={secretPart(draft)}
                                    onChange={(secret) => setDraft(withSecret(draft, secret))}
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
