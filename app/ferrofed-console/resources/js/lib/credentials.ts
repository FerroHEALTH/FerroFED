// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { secretDraft, type SecretDraft, type SecretMode } from '@ferrohealth/ui';

import type { Credentials, CredentialsMethod } from '@/types/view';

/** A method the sheet offers: one the gateway signs in with, or none. */
export type SheetMethod = CredentialsMethod | 'none';

/** The credentials sheet's form, as it posts to `handlers::credentials`. */
export type CredentialsDraft = {
    method: SheetMethod;
    server: string;
    clientId: string;
    scope: string;
    certificateBound: boolean;
    user: string;
    secret: SecretMode;
    secretValue: string;
    secretFile: string;
    reason: string;
};

/** The method `held` signs in with, `none` for no credentials. */
export function methodOf(held: Credentials | null): SheetMethod {
    return held?.settings?.method ?? 'none';
}

/** The key of the one secret `method` sets (`views::credentials`), `null` for none. */
export function secretOf(method: SheetMethod): string | null {
    switch (method) {
        case 'oauth':
            return 'credentials.oauth.client_secret';
        case 'basic':
            return 'credentials.password';
        case 'mutualTls':
            return 'tls.client_identity';
        default:
            return null;
    }
}

/** Whether `held` has the secret of `method` set. */
export function secretSet(held: Credentials | null, method: SheetMethod): boolean {
    const key = secretOf(method);
    return key !== null && (held?.secrets.includes(key) ?? false);
}

/** Whether the secret of `method` must be set: every method's but the OAuth client secret. */
export function secretRequired(method: SheetMethod): boolean {
    return method !== 'oauth';
}

/** The secret part of `draft` as the secret field draws it. */
export function secretPart(draft: CredentialsDraft): SecretDraft {
    return { mode: draft.secret, value: draft.secretValue, file: draft.secretFile };
}

/** `draft` with the secret field's `secret` in place of its own. */
export function withSecret(draft: CredentialsDraft, secret: SecretDraft): CredentialsDraft {
    return { ...draft, secret: secret.mode, secretValue: secret.value, secretFile: secret.file };
}

/** `draft` with `method` chosen: its secret kept where it is set or optional, else asked for. */
export function withMethod(draft: CredentialsDraft, method: SheetMethod, held: Credentials | null): CredentialsDraft {
    return withSecret({ ...draft, method }, secretDraft(secretSet(held, method), secretRequired(method)));
}

/** Whether `text` is an absolute http or https URL with a host and no user name or password. */
export function isBaseUrl(text: string): boolean {
    if (!URL.canParse(text)) return false;
    const url = new URL(text);
    return ['http:', 'https:'].includes(url.protocol) && url.host !== '' && url.username === '' && url.password === '';
}

/** Whether the secret part of `draft` says what to do with the method's secret. */
function secretReady(draft: CredentialsDraft, held: Credentials | null): boolean {
    const required = secretRequired(draft.method);
    switch (draft.secret) {
        case 'keep':
            return !required || secretSet(held, draft.method);
        case 'value':
            return draft.secretValue !== '';
        case 'file':
            return draft.secretFile.trim().startsWith('/');
        case 'clear':
            return !required;
    }
}

/** Whether `draft` can be saved over `held`, by the rules the console's handler holds it to. */
export function saveable(draft: CredentialsDraft, held: Credentials | null): boolean {
    if (draft.reason.trim() === '') return false;
    switch (draft.method) {
        case 'none':
            return held !== null && held.owner === 'console' && held.settings !== null;
        case 'other':
            return false;
        case 'oauth': {
            const server = draft.server.trim();
            const shown = held?.settings?.server ?? null;
            return draft.clientId.trim() !== '' && (server === shown || isBaseUrl(server)) && secretReady(draft, held);
        }
        case 'basic':
            return draft.user.trim() !== '' && secretReady(draft, held);
        case 'mutualTls':
            return secretReady(draft, held);
    }
}

/** How the Endpoints column names `held`: its method, `file` for the file's, `none` for none. */
export function shownAs(held: Credentials | null): SheetMethod | 'file' {
    if (held === null) return 'none';
    if (held.owner !== 'console') return 'file';
    return methodOf(held) === 'none' ? 'none' : methodOf(held);
}
