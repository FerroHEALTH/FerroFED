// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { consoleOwns, membershipOf, ownerOf, waiting } from './ownership';
import type { OwnedNode, Ownership } from '@/types/view';

const node = (id: string, organisation: string, owner: OwnedNode['owner']): OwnedNode => ({
    node: id,
    organisation,
    organisationName: null,
    systemId: `${id}.example.org`,
    product: null,
    owner,
    state: owner === 'console' ? 'pending' : null,
    membership: 'active',
    endpoints: [`${id}-pub`],
});

const ownership: Ownership = {
    head: 4,
    running: 3,
    nodes: [node('node-a', 'org-a', 'file'), node('node-b', 'org-b', 'console'), node('node-c', 'org-c', 'console')],
};

describe('ownership', () => {
    it('calls an organisation partly suspended when its nodes or their endpoints differ', () => {
        const at = (membership: OwnedNode['membership']) => ({ ...node('node-b', 'org-b', 'console'), membership });
        expect(membershipOf([at('active'), at('active')])).toBe('active');
        expect(membershipOf([at('suspended'), at('suspended')])).toBe('suspended');
        expect(membershipOf([at('active'), at('suspended')])).toBe('partial');
        expect(membershipOf([at('partial')])).toBe('partial');
    });

    it('names the owner of an organisation by its nodes', () => {
        expect(ownerOf(ownership, 'org-a')).toBe('file');
        expect(ownerOf(ownership, 'org-x')).toBeNull();
        expect(ownerOf(null, 'org-a')).toBeNull();
    });

    it('lets the console change only what it owns', () => {
        expect(consoleOwns(ownership, 'org-b')).toBe(true);
        expect(consoleOwns(ownership, 'org-a')).toBe(false);
        expect(consoleOwns(null, 'org-b')).toBe(false);
    });

    it('lists the console organisations the gateway does not run yet', () => {
        expect([...waiting(ownership, ['org-a', 'org-b']).keys()]).toEqual(['org-c']);
    });
});
