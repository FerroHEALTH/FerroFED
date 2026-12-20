// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { SettingView, SettingsSection } from '@/types/view';

/**
 * The values a setting that is one of a closed set may take, as the gateway's configuration spells
 * them (`federation.node_selection`, `federation.localization.on_failure`,
 * `federation.offset_strategy`, `federation.consent.emergency` and `stored_queries.backend`).
 */
export const choicesOf: Readonly<Record<string, readonly string[]>> = {
    'federation.node_selection': ['ask-all', 'localized'],
    'federation.localization.on_failure': ['closed', 'ask-all'],
    'federation.offset_strategy': ['bounded', 'reject'],
    'federation.consent.emergency': ['apply', 'pass-to-node'],
    'stored_queries.backend': ['redb', 'postgres', 'files'],
};

/**
 * The key a setting's words are kept under: an issuer's name and a list's position are left out, so
 * `auth.issuer.main.audience` reads as `auth.issuer.*.audience` and `trust.issuer[1].issuer` as
 * `trust.issuer[].issuer`.
 */
export function wordsKey(key: string): string {
    return key.replace(/^auth\.issuer\.[^.]+\./, 'auth.issuer.*.').replaceAll(/\[\d+\]/g, '[]');
}

/** The text a setting's field starts from: the value it runs with, else its default. */
export function shownText(setting: SettingView): string {
    return setting.value ?? setting.default ?? '';
}

/** A draft of the settings, each editable setting's text by its dotted key. */
export type SettingsDraft = Record<string, string>;

/** The draft the page starts from: every editable setting as it runs. */
export function draftOf(sections: readonly SettingsSection[]): SettingsDraft {
    return Object.fromEntries(
        sections.flatMap((section) =>
            section.settings.filter((setting) => setting.editable).map((setting) => [setting.key, shownText(setting)]),
        ),
    );
}

/** The settings `draft` changes from `start`, trimmed, as a save sends them. */
export function changesOf(start: SettingsDraft, draft: SettingsDraft): SettingsDraft {
    return Object.fromEntries(
        Object.entries(draft)
            .map(([key, text]) => [key, text.trim()] as const)
            .filter(([key, text]) => text !== '' && text !== start[key]),
    );
}
