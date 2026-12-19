// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** What the add form posts (`handlers::membership::MemberForm`). */
export type MemberForm = {
    organisation: string;
    organisationName: string;
    node: string;
    systemId: string;
    product: string;
    version: string;
    endpoint: string;
    url: string;
    connectionType: 'openehr-rest-query' | 'hl7-fhir-rest';
    ehrIdSystem: string;
    reason: string;
};

/** `text` as a TOML basic string: JSON's escapes are TOML's for every character a form holds. */
function quoted(text: string): string {
    return JSON.stringify(text);
}

/** One inline table of the keys whose value is not empty, in the order given. */
function inline(entries: readonly [string, string][]): string {
    const kept = entries.filter(([, value]) => value.trim() !== '');
    return `{ ${kept.map(([key, value]) => `${key} = ${quoted(value.trim())}`).join(', ')} }`;
}

/** The `[[registry.members]]` entry the form adds, as the revision's TOML holds it, one line each. */
export function memberToml(form: MemberForm): string[] {
    const fhir = form.connectionType === 'hl7-fhir-rest';
    const endpoint: [string, string][] = [
        ['id', form.endpoint],
        ['url', form.url],
        ['connection_type', form.connectionType],
        ['status', 'active'],
    ];
    if (fhir) endpoint.push(['ehr_id_system', form.ehrIdSystem]);
    return [
        '[[registry.members]]',
        `organisation = ${inline([
            ['id', form.organisation],
            ['name', form.organisationName],
        ])}`,
        `node = ${inline([
            ['id', form.node],
            ['system_id', form.systemId],
            ['product', form.product],
            ['version', form.version],
        ])}`,
        `endpoints = [${inline(endpoint)}]`,
    ];
}
