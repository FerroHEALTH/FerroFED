// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The invented gateway fixtures read as the documents the gateway answers,
//! so the browser suite's stub gateway serves only conformant answers.

use ferrofed_operator_api::health::DependencyReport;
use ferrofed_operator_api::operator::{DeploymentReport, IncidentReport, Page, StoredVersion};
use openehr_federation::options::OptionsRoot;
use openehr_its::rest::generated::definition::StoredQuery;

use crate::support::fixture;

#[test]
fn every_gateway_fixture_reads_as_its_document() {
    serde_json::from_str::<OptionsRoot>(&fixture("options.json").expect("a fixture"))
        .expect("the self-description reads");
    serde_json::from_str::<DependencyReport>(&fixture("dependencies.json").expect("a fixture"))
        .expect("the dependency report reads");
    serde_json::from_str::<IncidentReport>(&fixture("incidents.json").expect("a fixture"))
        .expect("the incident report reads");
    serde_json::from_str::<DeploymentReport>(&fixture("deployment.json").expect("a fixture"))
        .expect("the deployment report reads");
    serde_json::from_str::<Page<StoredVersion<StoredQuery>>>(
        &fixture("stored-queries.json").expect("a fixture"),
    )
    .expect("the stored-query page reads");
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
