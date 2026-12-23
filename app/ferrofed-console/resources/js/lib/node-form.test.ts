// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import type { NodeDraft } from '@/types/view';

import { changed, newEndpoint, nodeForm, offered, posted } from './node-form';

const draft: NodeDraft = {
    organisation: 'Example Clinic B',
    systemId: 'cdr-b.example.org',
    product: null,
    version: '0.9.0',
    base: 4,
    endpoints: [
        {
            id: 'node-b-pub',
            url: 'https://cdr-b.example.org/openehr/v1',
            connectionType: 'openehr-rest-query',
            inService: true,
            categories: [],
            profiles: [],
            ehrIdSystem: null,
        },
        {
            id: 'node-b-fhir',
            url: 'https://cdr-b.example.org/fhir',
            connectionType: 'hl7-fhir-rest',
            inService: false,
            categories: ['nl-example'],
            profiles: ['https://example.org/p'],
            ehrIdSystem: 'urn:oid:2.999.1',
        },
    ],
};

describe('the node form', () => {
    it('starts as the draft and posts every endpoint by the one it changes', () => {
        const form = nodeForm(draft);
        expect(changed(form, draft)).toBe(false);
        expect(changed({ ...form, reason: 'Moved' }, draft)).toBe(false);
        expect(changed({ ...form, systemId: 'other.example.org' }, draft)).toBe(true);
        expect(posted(form).endpoints.map((endpoint) => endpoint.held)).toEqual(['node-b-pub', 'node-b-fhir']);
        expect(posted(form).endpoints[0]).not.toHaveProperty('row');
    });

    it('gives a new endpoint a key no other row has', () => {
        const rows = nodeForm(draft).endpoints;
        const added = newEndpoint(rows.slice(1), 'hl7-fhir-rest');
        expect(added.row).toBe(2);
        expect(added.held).toBeNull();
        expect(added.profiles).toEqual(['']);
    });

    it('offers a category the endpoint serves that is no priority one', () => {
        expect(offered(['nl-example', 'Patient-Summaries'])).toHaveLength(7);
        expect(offered(['nl-example']).at(-1)).toBe('nl-example');
    });
});
