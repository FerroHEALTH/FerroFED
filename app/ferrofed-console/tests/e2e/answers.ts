// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** The query the detail fixture records; a query the console runs is answered as this one. */
export const FIXTURE_QUERY_ID = '0b7e5c1a-2f4d-4c8e-9a61-3d5f7e9b1c20';

/** The fixture each read is answered with, by method and path. */
export const answers = new Map<string, string>([
    ['OPTIONS /', 'options.json'],
    ['GET /operator/dependencies', 'dependencies.json'],
    ['GET /operator/incidents', 'incidents.json'],
    ['GET /operator/deployment', 'deployment.json'],
    ['GET /operator/stored-queries', 'stored-queries.json'],
    ['GET /operator/queries', 'queries.json'],
    ['GET /operator/nodes', 'nodes.json'],
    ['GET /operator/creating-systems', 'creating-systems.json'],
    ['GET /operator/consent', 'consent.json'],
    ['GET /operator/audit', 'audit.json'],
    ['GET /operator/trust', 'trust.json'],
    ['GET /operator/audit/AR-5591-0213', 'audit-record.json'],
    ['GET /operator/queries/' + FIXTURE_QUERY_ID, 'query.json'],
    ['POST /v1/query/aql', 'result-set.json'],
    ['GET /operator/stored-queries/org.example::vital_signs', 'stored-query.json'],
    ['GET /v1/definition/query/org.example::vital_signs/1.2.0', 'copies.json'],
    ['POST /admin/stored-queries/org.example::vital_signs/1.2.0/distribute', 'copies.json'],
    ['POST /admin/nodes/node-c/probe', 'probe.json'],
    ['POST /admin/incidents/3/clear', 'cleared.json'],
    ['GET /admin/config/resources', 'resources.json'],
    ['GET /admin/config/running', 'running.json'],
    ['GET /admin/config', 'standing.json'],
    ['GET /admin/config/revisions', 'revisions.json'],
    ['GET /admin/config/revisions/5', 'revision.json'],
    ['GET /admin/config/revisions/4/diff/5', 'diff.json'],
    ['GET /admin/config/revisions/5/export', 'revision.toml'],
    ['POST /admin/config/revisions/5/approve', 'applied.json'],
    ['POST /admin/config/import', 'imported.json'],
    ['PUT /admin/config/settings', 'revision.json'],
    ['PUT /admin/config/members/node-e', 'revision.json'],
    ['PUT /admin/config/members/node-d', 'revision.json'],
    ['PUT /admin/config/bindings/pixm', 'revision.json'],
    ['PUT /admin/config/members/node-b', 'revision.json'],
    ['PUT /admin/config/members/node-c', 'revision.json'],
    ['POST /admin/config/members/node-b/remove', 'revision.json'],
    ['POST /admin/config/members/node-c/remove', 'revision.json'],
    ['PUT /admin/config/credentials/node-b-pub', 'revision.json'],
    ['PUT /admin/config/credentials/node-c-pub', 'revision.json'],
    ['POST /admin/config/credentials/node-b-pub/remove', 'revision.json'],
]);
