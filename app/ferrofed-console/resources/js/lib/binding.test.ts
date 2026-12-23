// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import type { Binding } from '@/types/view';

import { bindingForm, changed, newSecret, newSetting, posted } from './binding';

const binding: Binding = {
    section: 'pixm',
    path: 'pixm',
    owner: 'console',
    state: 'running',
    settings: [
        { key: 'base_url', value: 'https://resolver.example.org/fhir', fixed: false },
        { key: 'retries', value: '2', fixed: false },
    ],
    secrets: ['oauth2.client_secret'],
    base: 4,
    approval: false,
};

describe('the binding form', () => {
    it('starts as the section and keeps its secrets', () => {
        const form = bindingForm(binding);
        expect(changed(form, binding)).toBe(false);
        expect(posted(form)).toEqual({
            base: 4,
            settings: [
                { key: 'base_url', value: 'https://resolver.example.org/fhir' },
                { key: 'retries', value: '2' },
            ],
            secrets: [{ key: 'oauth2.client_secret', mode: 'keep', value: '', file: '' }],
            reason: '',
        });
    });

    it('sees a changed, an added and a removed row', () => {
        const form = bindingForm(binding);
        expect(changed({ ...form, settings: form.settings.slice(1) }, binding)).toBe(true);
        expect(changed({ ...form, settings: [...form.settings, newSetting(form.settings)] }, binding)).toBe(true);
        expect(newSecret(form.secrets)).toEqual({
            row: 1,
            held: false,
            key: '',
            draft: { mode: 'value', value: '', file: '' },
        });
    });

    it('starts a section nobody provides with one setting to fill in', () => {
        const form = bindingForm({ ...binding, owner: null, settings: [], secrets: [] });
        expect(form.settings).toEqual([{ row: 0, held: false, fixed: false, key: '', value: '' }]);
    });
});
