// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { dateTextWriter } from '@ferrohealth/ui';
import { describe, expect, it } from 'vite-plus/test';

import { fill } from './format';

describe('fill', () => {
    it('replaces each named value and leaves an unknown name as written', () => {
        expect(fill('{reachable} of {total} {other}', { reachable: 9, total: 11 })).toBe('9 of 11 {other}');
    });
});

// The self-description states until when a root is supported as a day alone.
describe('a day alone', () => {
    it.each(['Pacific/Honolulu', 'Europe/Amsterdam', 'Pacific/Auckland'])('is that day in %s', (zone) => {
        expect(dateTextWriter('en', zone, 'medium').date('2031-12-31')).toBe('31 Dec 2031');
    });
});
