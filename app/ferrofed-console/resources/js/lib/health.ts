// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Tone } from '@ferrohealth/ui';

import type { Health } from '@/types/view';

/** The tone a state is drawn in: only a problem is coloured. */
export function toneOf(health: Health): Tone {
    switch (health) {
        case 'reachable':
            return 'ok';
        case 'degraded':
            return 'warn';
        case 'unreachable':
            return 'bad';
        case 'notProbed':
        case 'excluded':
            return 'neutral';
    }
}

/** The states of a node that is not reachable, the worst first. */
const NOT_REACHABLE = ['unreachable', 'degraded', 'notProbed', 'excluded'] as const satisfies readonly Health[];

/** How many of `nodes` each state but reachable holds, worded by `say`; `null` when every node is reachable. */
export function unreached(
    nodes: readonly { health: Health }[],
    say: (health: Health, count: number) => string,
): string | null {
    const parts = NOT_REACHABLE.map(
        (health) => [health, nodes.filter((node) => node.health === health).length] as const,
    )
        .filter(([, count]) => count > 0)
        .map(([health, count]) => say(health, count));
    return parts.length > 0 ? parts.join(', ') : null;
}
