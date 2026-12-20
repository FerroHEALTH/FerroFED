// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { ResourceRow } from '@/types/view';

/** What the Resources page filters on: text in a resource's name, and its kinds and owners. */
export type ResourceFilters = { text: string; kinds: string[]; owners: string[] };

/** The rows `filters` admit, in their order. */
export function filteredResources(rows: readonly ResourceRow[], filters: ResourceFilters): ResourceRow[] {
    const text = filters.text.trim().toLowerCase();
    return rows.filter(
        (row) =>
            (text === '' || row.name.toLowerCase().includes(text)) &&
            (filters.kinds.length === 0 || filters.kinds.includes(row.kind)) &&
            (filters.owners.length === 0 || filters.owners.includes(row.owner)),
    );
}

/** The key of a row's note: where one the console holds stands, else who provides it. */
export function noteOf(row: ResourceRow): string {
    return row.owner === 'console' ? (row.state ?? 'running') : row.owner;
}
