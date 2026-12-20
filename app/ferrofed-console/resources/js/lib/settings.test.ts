// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { changesOf, draftOf, shownText, wordsKey } from './settings';
import type { SettingView, SettingsSection } from '@/types/view';

const setting = (key: string, value: string | null, editable = true): SettingView => ({
    key,
    kind: 'text',
    value,
    default: '9999',
    next: null,
    source: 'default',
    restart: false,
    editable,
    secret: null,
});

const sections: SettingsSection[] = [
    {
        section: 'federation',
        approval: false,
        settings: [setting('federation.per_node_timeout', '10s'), setting('federation.max_node_rows', null)],
    },
    { section: 'authentication', approval: false, settings: [setting('auth.product_scope', 'fed-operator', false)] },
];

describe('settings', () => {
    it('keeps the words of an issuer and a list entry under one key', () => {
        expect(wordsKey('auth.issuer.main.audience')).toBe('auth.issuer.*.audience');
        expect(wordsKey('trust.issuer[12].issuer')).toBe('trust.issuer[].issuer');
        expect(wordsKey('federation.contact_point[0].issuer')).toBe('federation.contact_point[].issuer');
        expect(wordsKey('federation.per_node_timeout')).toBe('federation.per_node_timeout');
    });

    it('starts a field from the running value, else the default', () => {
        expect(shownText(setting('a', '10s'))).toBe('10s');
        expect(shownText(setting('a', null))).toBe('9999');
    });

    it('drafts the editable settings only', () => {
        expect(draftOf(sections)).toEqual({
            'federation.per_node_timeout': '10s',
            'federation.max_node_rows': '9999',
        });
    });

    it('sends only what changed, trimmed, and never an emptied field', () => {
        const start = draftOf(sections);
        const draft = { ...start, 'federation.per_node_timeout': ' 8s ', 'federation.max_node_rows': '' };
        expect(changesOf(start, draft)).toEqual({ 'federation.per_node_timeout': '8s' });
        expect(changesOf(start, start)).toEqual({});
    });
});
