// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { millis, percent } from './queries';

const number = (value: number) => new Intl.NumberFormat('en').format(value);

describe('millis', () => {
    it('writes a time below a second in milliseconds', () => {
        expect(millis(412, number)).toBe('412 ms');
    });

    it('writes a time from a second in seconds', () => {
        expect(millis(1840, number)).toBe('1.84 s');
    });
});

describe('percent', () => {
    it('writes a share as a whole percentage', () => {
        expect(percent(821, 925)).toBe('89%');
    });

    it('writes a dash when there is no whole', () => {
        expect(percent(0, 0)).toBe('–');
    });
});
