// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import { describe, expect, it } from 'vite-plus/test';

import { memberToml, type MemberForm } from './member';

const form: MemberForm = {
    organisation: 'org-westbrook',
    organisationName: 'Westbrook "Care"',
    node: 'westbrook-ehr-1',
    systemId: 'ehr1.westbrook.example',
    product: 'FerroEHR',
    version: '',
    endpoint: 'westbrook-ehr-1-q',
    url: 'https://westbrook.example/openehr/v1',
    connectionType: 'openehr-rest-query',
    ehrIdSystem: 'urn:example:ignored',
    reason: 'New member',
};

describe('memberToml', () => {
    it('writes the member as the revision holds it, quoting and leaving out empty keys', () => {
        expect(memberToml(form)).toEqual([
            '[[registry.members]]',
            'organisation = { id = "org-westbrook", name = "Westbrook \\"Care\\"" }',
            'node = { id = "westbrook-ehr-1", system_id = "ehr1.westbrook.example", product = "FerroEHR" }',
            'endpoints = [{ id = "westbrook-ehr-1-q", url = "https://westbrook.example/openehr/v1", connection_type = "openehr-rest-query", status = "active" }]',
        ]);
    });

    it('names the ehr_id system of a FHIR endpoint only', () => {
        const fhir = memberToml({ ...form, connectionType: 'hl7-fhir-rest' });
        expect(fhir[3]).toContain('ehr_id_system = "urn:example:ignored"');
    });
});
