// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

// The routes the gateway serves, which its stub answers and no others. A stub that answers a route
// the gateway does not serve hides a page that never works. `conformance/console-routes.txt` names them, the gateway's
// own suite proves that it serves each, and `served.rs` holds the Rust suite to the same list. The
// stub is both listeners at one address, so a route of either is served here. No specification
// governs this: our own test design.

import { readFileSync } from 'node:fs';

/** One route: its method and the segments of its path. */
type Route = { method: string; segments: string[] };

const routes: Route[] = readFileSync(new URL('../../../../conformance/console-routes.txt', import.meta.url), 'utf8')
    .split('\n')
    .filter((line) => line !== '' && !line.startsWith('#'))
    .map((line) => {
        const [, method = '', path = ''] = line.split(' ');
        return { method, segments: path.split('/') };
    });

/** Whether the gateway serves `method` on `path`; a parameter takes any one segment that is not empty. */
export function serves(method: string, path: string): boolean {
    const asked = path.split('/');
    return routes.some(
        (route) =>
            route.method === method &&
            route.segments.length === asked.length &&
            route.segments.every((segment, index) =>
                segment.startsWith('{') ? asked[index] !== '' : segment === asked[index],
            ),
    );
}
