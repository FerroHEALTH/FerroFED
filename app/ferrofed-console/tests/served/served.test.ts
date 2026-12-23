// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { expect, test } from 'vitest';

import { answers } from '../e2e/answers.ts';
import { serves } from './served.ts';

test('the stub gateway answers only what the gateway serves', () => {
    const wrong = [...answers.keys()].filter((asked) => {
        const [method = '', path = ''] = asked.split(' ');
        return !serves(method, path);
    });
    expect(wrong.join('\n'), 'answers at a route the gateway does not serve').toBe('');
});

test('a query outside the ITS-REST prefix is not served', () => {
    expect(serves('POST', '/v1/query/aql')).toBe(true);
    expect(serves('POST', '/query/aql')).toBe(false);
});

test('a route is served for its own method alone', () => {
    expect(serves('GET', '/admin/config')).toBe(true);
    expect(serves('DELETE', '/admin/config')).toBe(false);
});

test('a parameter takes any one segment, and never none or two', () => {
    expect(serves('GET', '/admin/config/revisions/5')).toBe(true);
    expect(serves('GET', '/admin/config/revisions/')).toBe(false);
    expect(serves('GET', '/admin/config/revisions/5/6')).toBe(false);
});
