// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { saveable, secretPart, shownAs, withMethod, withSecret, type CredentialsDraft } from './credentials';
import type { Credentials } from '@/types/view';

const oauth: Credentials = {
    endpoint: 'node-b-pub',
    owner: 'console',
    state: 'running',
    settings: {
        method: 'oauth',
        server: 'https://***@auth.example.org/',
        clientId: 'ferrofed',
        scope: null,
        certificateBound: false,
        user: null,
    },
    secrets: ['credentials.oauth.client_secret'],
};

const draft: CredentialsDraft = {
    method: 'oauth',
    server: 'https://***@auth.example.org/',
    clientId: 'ferrofed',
    scope: '',
    certificateBound: false,
    user: '',
    secret: 'keep',
    secretValue: '',
    secretFile: '',
    reason: 'Rotate',
};

describe('the credentials sheet', () => {
    it('saves the redacted server as the gateway showed it, and refuses a new one with a password', () => {
        expect(saveable(draft, oauth)).toBe(true);
        expect(saveable({ ...draft, server: 'https://user:pw@auth.example.org/' }, oauth)).toBe(false);
        expect(saveable({ ...draft, server: 'https://auth.example.org/' }, oauth)).toBe(true);
    });

    it('asks for a reason', () => {
        expect(saveable({ ...draft, reason: ' ' }, oauth)).toBe(false);
    });

    it('asks for the password of Basic when none is set', () => {
        const basic = withMethod(draft, 'basic', oauth);
        expect(basic.secret).toBe('value');
        expect(saveable({ ...basic, user: 'gateway' }, oauth)).toBe(false);
        expect(saveable({ ...basic, user: 'gateway', secretValue: 'synthetic' }, oauth)).toBe(true);
        expect(saveable({ ...basic, user: 'gateway', secret: 'file', secretFile: 'relative' }, oauth)).toBe(false);
        expect(saveable({ ...basic, user: 'gateway', secret: 'file', secretFile: '/run/secrets/b' }, oauth)).toBe(true);
    });

    it('removes only credentials the console holds', () => {
        expect(saveable({ ...draft, method: 'none' }, oauth)).toBe(true);
        expect(saveable({ ...draft, method: 'none' }, null)).toBe(false);
        expect(saveable({ ...draft, method: 'none' }, { ...oauth, owner: 'file', settings: null })).toBe(false);
    });

    it('names the method in the endpoints table', () => {
        expect(shownAs(oauth)).toBe('oauth');
        expect(shownAs(null)).toBe('none');
        expect(shownAs({ ...oauth, owner: 'file', settings: null })).toBe('file');
    });

    it('hands the secret field its part of the draft and takes its change back whole', () => {
        const typed = withSecret(draft, { mode: 'value', value: 'synthetic', file: '' });
        expect(secretPart(typed)).toEqual({ mode: 'value', value: 'synthetic', file: '' });
        expect(typed.clientId).toBe('ferrofed');
    });

    it('drops a typed secret when another method is chosen', () => {
        const typed = withSecret(draft, { mode: 'value', value: 'synthetic', file: '' });
        expect(secretPart(withMethod(typed, 'mutualTls', oauth))).toEqual({ mode: 'value', value: '', file: '' });
    });
});
