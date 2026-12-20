// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { filteredResources, noteOf } from './resources';
import type { ResourceRow } from '@/types/view';

const row = (
    name: string,
    kind: ResourceRow['kind'],
    owner: ResourceRow['owner'],
    state: ResourceRow['state'] = null,
) => ({ kind, name, href: null, owner, state, approval: false }) satisfies ResourceRow;

const rows = [
    row('org-a / node-a', 'member', 'file'),
    row('org-b / node-b', 'member', 'console', 'pending'),
    row('node-b-pub', 'credentials', 'console'),
    row('org.example::vital_signs 1.2.0', 'storedQuery', 'store'),
];

describe('resources', () => {
    it('filters by text, kind and owner together', () => {
        expect(filteredResources(rows, { text: 'NODE-B', kinds: [], owners: [] }).map((r) => r.name)).toEqual([
            'org-b / node-b',
            'node-b-pub',
        ]);
        expect(
            filteredResources(rows, { text: '', kinds: ['member'], owners: ['console'] }).map((r) => r.name),
        ).toEqual(['org-b / node-b']);
        expect(filteredResources(rows, { text: '', kinds: [], owners: [] })).toHaveLength(4);
    });

    it('notes where a console resource stands and who provides any other', () => {
        expect(rows.map(noteOf)).toEqual(['file', 'pending', 'running', 'store']);
    });
});
