// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { secretDraft, type SecretDraft } from '@ferrohealth/ui';

import type { Binding } from '@/types/view';

/** One setting as the form holds it; a new one has a key to fill in. */
export type SettingRow = { row: number; held: boolean; fixed: boolean; key: string; value: string };

/** One secret as the form holds it; a new one has a key to fill in. */
export type SecretRow = { row: number; held: boolean; key: string; draft: SecretDraft };

/** The form of a binding section (`handlers::bindings::BindingForm`). */
export type BindingForm = { base: number | null; settings: SettingRow[]; secrets: SecretRow[]; reason: string };

/** The next key a new row takes. */
function next(rows: readonly { row: number }[]): number {
    return Math.max(-1, ...rows.map((held) => held.row)) + 1;
}

/** A new setting beside `rows`. */
export function newSetting(rows: readonly SettingRow[]): SettingRow {
    return { row: next(rows), held: false, fixed: false, key: '', value: '' };
}

/** A new secret beside `rows`, which has to be set. */
export function newSecret(rows: readonly SecretRow[]): SecretRow {
    return { row: next(rows), held: false, key: '', draft: secretDraft(false, true) };
}

/** The form of `binding`, nothing changed; a section nobody provides starts with one setting to fill in. */
export function bindingForm(binding: Binding): BindingForm {
    return {
        base: binding.base,
        settings:
            binding.owner === null
                ? [newSetting([])]
                : binding.settings.map((setting, row) => ({ row, held: true, ...setting })),
        secrets: binding.secrets.map((key, row) => ({ row, held: true, key, draft: secretDraft(true, false) })),
        reason: '',
    };
}

/** What the form posts: its rows less their own keys, and each secret's draft as its fields. */
export function posted(form: BindingForm) {
    return {
        base: form.base,
        settings: form.settings.map(({ key, value }) => ({ key, value })),
        secrets: form.secrets.map(({ key, draft }) => ({ key, ...draft })),
        reason: form.reason,
    };
}

/** Whether `form` changes anything of `binding`; the reason alone is no change. */
export function changed(form: BindingForm, binding: Binding): boolean {
    const { reason: _reason, ...now } = posted(form);
    const { reason: _none, ...before } = posted(bindingForm(binding));
    return JSON.stringify(now) !== JSON.stringify(before);
}
