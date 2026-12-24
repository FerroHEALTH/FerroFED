// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import type { Health } from '@/types/view';

import { unreached } from './health';

const nodes = (...states: Health[]) => states.map((health) => ({ health }));
const say = (health: Health, count: number) => `${count} ${health}`;

describe('unreached', () => {
    it('counts every node that is not reachable, the worst state first', () => {
        expect(unreached(nodes('reachable', 'excluded', 'degraded', 'notProbed', 'unreachable', 'degraded'), say)).toBe(
            '1 unreachable, 2 degraded, 1 notProbed, 1 excluded',
        );
    });

    it('names no state that holds no node', () => {
        expect(unreached(nodes('reachable', 'notProbed'), say)).toBe('1 notProbed');
    });

    it('says nothing when every node is reachable', () => {
        expect(unreached(nodes('reachable', 'reachable'), say)).toBeNull();
    });
});
