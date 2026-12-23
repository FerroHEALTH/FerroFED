// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import type { ConnectionType, NodeDraft } from '@/types/view';

/** The priority categories by the codes the exchange format names them, Regulation (EU) 2025/327 Art 14(1). */
export const priorityCategories = [
    'Patient-Summaries',
    'Electronic-Prescriptions',
    'Electronic-Dispensations',
    'Medical-Imaging',
    'Laboratory-Reports',
    'Discharge-Reports',
] as const;

/** One endpoint as the form holds it: the endpoint it changes, or a new one (`views::node_draft::EndpointForm`). */
export type EndpointRow = {
    /** The row's own key, which no save sends. */
    row: number;
    held: string | null;
    id: string;
    url: string;
    connectionType: ConnectionType;
    inService: boolean;
    categories: string[];
    profiles: string[];
    ehrIdSystem: string;
};

/** The node form (`handlers::nodes::NodeForm`). */
export type NodeForm = {
    base: number | null;
    systemId: string;
    product: string;
    version: string;
    endpoints: EndpointRow[];
    reason: string;
};

/** The form of `draft`, nothing changed. */
export function nodeForm(draft: NodeDraft): NodeForm {
    return {
        base: draft.base,
        systemId: draft.systemId,
        product: draft.product ?? '',
        version: draft.version ?? '',
        endpoints: draft.endpoints.map((endpoint, row) => ({
            row,
            held: endpoint.id,
            id: endpoint.id,
            url: endpoint.url,
            connectionType: endpoint.connectionType,
            inService: endpoint.inService,
            categories: endpoint.categories,
            profiles: endpoint.profiles,
            ehrIdSystem: endpoint.ehrIdSystem ?? '',
        })),
        reason: '',
    };
}

/** A new endpoint of `type`, in service, with a row for the one profile a FHIR endpoint needs. */
export function newEndpoint(rows: readonly EndpointRow[], type: ConnectionType): EndpointRow {
    return {
        row: Math.max(-1, ...rows.map((held) => held.row)) + 1,
        held: null,
        id: '',
        url: '',
        connectionType: type,
        inService: true,
        categories: [],
        profiles: type === 'hl7-fhir-rest' ? [''] : [],
        ehrIdSystem: '',
    };
}

/** What the form posts: its rows without their own keys. */
export function posted(form: NodeForm) {
    return { ...form, endpoints: form.endpoints.map(({ row: _row, ...endpoint }) => endpoint) };
}

/** Whether `form` changes anything of `draft`; the reason alone is no change. */
export function changed(form: NodeForm, draft: NodeDraft): boolean {
    const { reason: _reason, ...now } = posted(form);
    const { reason: _none, ...before } = posted(nodeForm(draft));
    return JSON.stringify(now) !== JSON.stringify(before);
}

/** The categories an endpoint's form offers: the priority ones, and any other the endpoint serves already. */
export function offered(held: readonly string[]): string[] {
    const priority: readonly string[] = priorityCategories;
    return [...priority, ...held.filter((category) => !priority.includes(category))];
}
