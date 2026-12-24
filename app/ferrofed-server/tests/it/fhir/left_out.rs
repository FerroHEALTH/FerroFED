// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! What a document of the FHIR face leaves out, it names (#2583): a member
//! the consent pre-filter excludes, where the deployment discloses it
//! (N27a), and a row a member answered that cannot be read.

use ferrofed_testkit::mock::Server;
use ferrofed_testkit::pdqm_stub;
use http::StatusCode;
use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use super::list::{self, entries};
use super::lookup::denied;
use super::{
    TestResult, UID_A, UID_B, gateway, gateway_over, node_holding, section, summary, supplier,
};
use crate::facade::{EHR_A, EHR_B, received};
use crate::support::call;

/// The LOINC code of the allergies section.
const ALLERGIES_SECTION: &str = "48765-2";

/// Both members, by the `ehr_id` each holds the patient under.
const BOTH: [(&str, &str); 2] = [("node-a", EHR_A), ("node-b", EHR_B)];

/// The narrative of the allergies section of `document`.
fn narrative(document: &Value) -> Option<&str> {
    section(document, ALLERGIES_SECTION)?
        .pointer("/text/div")?
        .as_str()
}

#[tokio::test]
async fn a_member_the_pre_filter_excludes_is_named_in_the_summary_and_the_list() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let pdq = supplier().await;
    let dir = tempfile::tempdir()?;
    let (app, _) = gateway_over(
        dir.path(),
        (&a.uri(), &b.uri(), &pdqm_stub::base_url(&pdq)),
        &BOTH,
        ("", &denied("node-b")),
    )?;
    let (status, text) = call(app.clone(), summary("")?).await?;
    assert_eq!(StatusCode::OK, status, "a refusal fails nothing: {text}");
    let document: Value = serde_json::from_str(&text)?;
    let said = narrative(&document).ok_or("a narrative")?;
    assert!(said.contains("org-b (consent-denied)"), "N27a: {said}");

    let (status, text) = call(app, list::list("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let outcomes = entries(&bundle, "outcome");
    assert!(
        outcomes
            .iter()
            .any(|outcome| outcome.to_string().contains("node-b-pub (consent-denied)")),
        "N27a: {bundle}"
    );
    assert!(
        received(&b).await?.is_empty(),
        "an excluded member is asked nothing"
    );
    Ok(())
}

#[tokio::test]
async fn a_summary_whose_every_member_is_excluded_is_refused_as_such() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let pdq = supplier().await;
    let dir = tempfile::tempdir()?;
    let (app, _) = gateway_over(
        dir.path(),
        (&a.uri(), &b.uri(), &pdqm_stub::base_url(&pdq)),
        &BOTH,
        ("", &format!("{}{}", denied("node-a"), denied("node-b"))),
    )?;
    let (status, text) = call(app, summary("")?).await?;
    assert_eq!(StatusCode::FORBIDDEN, status, "{text}");
    assert!(text.contains("consent-denied"), "{text}");
    Ok(())
}

/// A node answering every section query with one row that names no template.
async fn untemplated() -> Server {
    let server = Server::start().await;
    let body = format!(
        r#"{{"q":"node","columns":[{{"name":"composition","path":"c"}},{{"name":"uid","path":"c/uid/value"}},{{"name":"template_id","path":"c/archetype_details/template_id/value"}}],"rows":[[{{"_type":"COMPOSITION"}},"{UID_B}",null]]}}"#
    );
    Mock::given(method("POST"))
        .and(path("/v1/query/aql"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.into_bytes(), "application/json"),
        )
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_row_that_names_no_template_is_counted_in_the_narrative() -> TestResult {
    let (a, b) = (node_holding(UID_A).await, untemplated().await);
    let pdq = supplier().await;
    let dir = tempfile::tempdir()?;
    let app = gateway(dir.path(), (&a, &b), &pdq)?;
    let (status, text) = call(app, summary("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let document: Value = serde_json::from_str(&text)?;
    let said = narrative(&document).ok_or("a narrative")?;
    assert!(
        said.contains("Not shown: 1 record(s) from org-b"),
        "the row left out is counted: {said}"
    );
    Ok(())
}
