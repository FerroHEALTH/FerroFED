// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { nextVersion, parametersOf } from './stored';

describe('parametersOf', () => {
    it('names each parameter once, in the order the AQL first names it', () => {
        expect(parametersOf('WHERE e/ehr_id/value = $ehr_id AND t >= $since OR $ehr_id')).toEqual([
            '$ehr_id',
            '$since',
        ]);
    });

    it('finds none in AQL without one', () => {
        expect(parametersOf('SELECT c FROM EHR e CONTAINS COMPOSITION c')).toEqual([]);
    });
});

describe('nextVersion', () => {
    it('raises the minor version', () => {
        expect(nextVersion('1.2.0')).toBe('1.3.0');
    });

    it('starts at 1.0.0 without a version', () => {
        expect(nextVersion(null)).toBe('1.0.0');
        expect(nextVersion('one')).toBe('1.0.0');
    });
});
