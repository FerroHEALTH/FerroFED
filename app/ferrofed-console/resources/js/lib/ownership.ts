// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { Membership, OwnedNode, Owner, Ownership } from '@/types/view';

/** The nodes `ownership` names of the organisation `id`. */
export function nodesOf(ownership: Ownership | null, id: string): OwnedNode[] {
    return ownership?.nodes.filter((node) => node.organisation === id) ?? [];
}

/** Who provides the organisation `id`, `null` where the ownership is unknown or names none of its nodes. */
export function ownerOf(ownership: Ownership | null, id: string): Owner | null {
    return nodesOf(ownership, id)[0]?.owner ?? null;
}

/** Whether the console owns the organisation `id`, so it may change it. */
export function consoleOwns(ownership: Ownership | null, id: string): boolean {
    const nodes = nodesOf(ownership, id);
    return nodes.length > 0 && nodes.every((node) => node.owner === 'console');
}

/** The organisations the console added that the gateway does not run yet, by id. */
export function waiting(ownership: Ownership | null, running: readonly string[]): Map<string, OwnedNode[]> {
    const held = new Map<string, OwnedNode[]>();
    for (const node of ownership?.nodes ?? []) {
        if (node.owner !== 'console' || running.includes(node.organisation)) continue;
        held.set(node.organisation, [...(held.get(node.organisation) ?? []), node]);
    }
    return held;
}

/** Whether the endpoints of `nodes` are in service: all, none, or a part of them. */
export function membershipOf(nodes: readonly OwnedNode[]): Membership {
    const states = new Set(nodes.map((node) => node.membership));
    if (states.size > 1) return 'partial';
    return nodes[0]?.membership ?? 'active';
}
