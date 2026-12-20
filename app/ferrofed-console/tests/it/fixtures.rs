// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The invented gateway fixtures read as the documents the gateway answers,
//! so the browser suite's stub gateway serves only conformant answers.

use ferrofed_operator_api::audit::{AuditEntry, AuditTrail};
use ferrofed_operator_api::consent::ConsentDecisions;
use ferrofed_operator_api::console::Resources;
use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::nodes::{NodeReport, ProbeReport};
use ferrofed_operator_api::operator::{
    ClearedEhrId, CreatingSystemEntry, DeploymentReport, IncidentReport, Page, StoredVersion,
};
use ferrofed_operator_api::query::{QueryDetail, QueryLog};
use ferrofed_operator_api::revision::{Applied, Diff, Imported, Revision, Standing};
use ferrofed_operator_api::running::RunningConfig;
use ferrofed_operator_api::trust::TrustReport;
use openehr_federation::envelope;
use openehr_federation::meta::FederationMeta;
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::generated::definition::StoredQuery;
use openehr_its::rest::generated::query::ResultSet;

use crate::support::fixture;

/// The `meta` of an answer that reports each member, as the console reads it.
#[derive(serde::Deserialize)]
struct Reported {
    /// The answer's `meta`.
    #[expect(dead_code, reason = "read only to hold the fixture to its type")]
    meta: ReportedMeta,
}

/// The `meta.federation` of an answer that reports each member.
#[derive(serde::Deserialize)]
struct ReportedMeta {
    /// Each member's outcome.
    #[expect(dead_code, reason = "read only to hold the fixture to its type")]
    federation: FederationMeta,
}

#[test]
fn every_gateway_fixture_reads_as_its_document() {
    serde_json::from_str::<OptionsRoot>(&fixture("options.json").expect("a fixture"))
        .expect("the self-description reads");
    serde_json::from_str::<DependencyReport>(&fixture("dependencies.json").expect("a fixture"))
        .expect("the dependency report reads");
    serde_json::from_str::<IncidentReport>(&fixture("incidents.json").expect("a fixture"))
        .expect("the incident report reads");
    serde_json::from_str::<ClearedEhrId>(&fixture("cleared.json").expect("a fixture"))
        .expect("the clear reads");
    serde_json::from_str::<DeploymentReport>(&fixture("deployment.json").expect("a fixture"))
        .expect("the deployment report reads");
    serde_json::from_str::<Page<StoredVersion<StoredQuery>>>(
        &fixture("stored-queries.json").expect("a fixture"),
    )
    .expect("the stored-query page reads");
    serde_json::from_str::<Page<StoredVersion<StoredQuery>>>(
        &fixture("stored-query.json").expect("a fixture"),
    )
    .expect("one stored query's page reads");
    serde_json::from_str::<StoredQuery>(&fixture("copies.json").expect("a fixture"))
        .expect("the registry's copy reads");
    serde_json::from_str::<Reported>(&fixture("copies.json").expect("a fixture"))
        .expect("each member's copy reads as meta.federation");
    serde_json::from_str::<NodeReport>(&fixture("nodes.json").expect("a fixture"))
        .expect("the node report reads");
    serde_json::from_str::<ProbeReport>(&fixture("probe.json").expect("a fixture"))
        .expect("the probe report reads");
    serde_json::from_str::<Resources>(&fixture("resources.json").expect("a fixture"))
        .expect("the managed resources read");
    serde_json::from_str::<Page<CreatingSystemEntry>>(
        &fixture("creating-systems.json").expect("a fixture"),
    )
    .expect("the routing table reads");
    serde_json::from_str::<Revision>(&fixture("revision.json").expect("a fixture"))
        .expect("the saved revision reads");
    serde_json::from_str::<Standing>(&fixture("standing.json").expect("a fixture"))
        .expect("the standing reads");
    serde_json::from_str::<Page<Revision>>(&fixture("revisions.json").expect("a fixture"))
        .expect("the revision history reads");
    serde_json::from_str::<Diff>(&fixture("diff.json").expect("a fixture"))
        .expect("the difference reads");
    serde_json::from_str::<Imported>(&fixture("imported.json").expect("a fixture"))
        .expect("the import reads");
    serde_json::from_str::<Applied>(&fixture("applied.json").expect("a fixture"))
        .expect("the apply reads");
    serde_json::from_str::<QueryLog>(&fixture("queries.json").expect("a fixture"))
        .expect("the query log reads");
    serde_json::from_str::<QueryDetail>(&fixture("query.json").expect("a fixture"))
        .expect("the query record reads");
    serde_json::from_str::<ConsentDecisions>(&fixture("consent.json").expect("a fixture"))
        .expect("the consent record reads");
    serde_json::from_str::<AuditTrail>(&fixture("audit.json").expect("a fixture"))
        .expect("the audit trail reads");
    serde_json::from_str::<AuditEntry>(&fixture("audit-record.json").expect("a fixture"))
        .expect("the audit record reads");
    serde_json::from_str::<TrustReport>(&fixture("trust.json").expect("a fixture"))
        .expect("the trust report reads");
    serde_json::from_str::<RunningConfig>(&fixture("running.json").expect("a fixture"))
        .expect("the running configuration reads");
    let answer: ResultSet = serde_json::from_str(&fixture("result-set.json").expect("a fixture"))
        .expect("the answer reads");
    let federation =
        envelope::read(answer.meta.as_ref().expect("a meta")).expect("meta.federation reads");
    envelope::aligned(&federation, answer.rows.len()).expect("each row has its endpoints");
}

#[test]
fn the_browser_suites_console_file_resolves() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/e2e/console.toml");
    let text = std::fs::read_to_string(file).expect("the file reads");
    let settings =
        app::config::Config::from_sources(Some(&text), &std::collections::BTreeMap::new())
            .expect("the file loads")
            .resolve()
            .expect("the file resolves");
    assert_eq!("http://127.0.0.1:18080/", settings.gateway.base.as_str());
}
