// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The record of the consent pre-filter's decisions on the operator surface,
//! `GET {base}/operator/consent`. A decision that refused a query whole or
//! excluded members adds one record naming the query, the caller and the
//! members, and no record holds a patient identifier (§5.4.1, N33). What
//! "refused" means is our own design: the pre-filter excludes member by
//! member (N27a) and never fails a query (N6).
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;

use ferrofed_operator_api::consent::{ConsentDecisions, ConsentOutcome};
use ferrofed_operator_api::query::QueryLog;
use ferrofed_testkit::mock::Server;
use http::StatusCode;

use crate::consent::{denied, gateway_over};
use crate::facade::{EHR_A, EHR_B, NAMESPACE, PATIENT, body, node_answering, post};
use crate::query_log::read;
use crate::support::call;
use crate::support::caller::{bearer, operator_bearer};

type TestResult = Result<(), Box<dyn Error>>;

/// Two members answering a row each.
async fn members() -> (Server, Server) {
    (
        node_answering("uid-at-a").await,
        node_answering("uid-at-b").await,
    )
}

/// The consent record and the query record after the patient query ran
/// once through a gateway whose pre-filter denies `members` the patient.
async fn after_one_query(
    denying: &[&str],
) -> Result<(String, ConsentDecisions, QueryLog), Box<dyn Error>> {
    let consent: String = denying
        .iter()
        .map(|member| denied(PATIENT, member))
        .collect();
    after_one_query_under(&consent).await
}

/// The consent record and the query record after the patient query ran
/// once through a gateway with the pre-filter rows `consent`.
async fn after_one_query_under(
    consent: &str,
) -> Result<(String, ConsentDecisions, QueryLog), Box<dyn Error>> {
    let (a, b) = members().await;
    let dir = tempfile::tempdir()?;
    let app = gateway_over(dir.path(), (&a, &b), "", consent)?;
    let (status, answer) = call(app.clone(), post(body(&crate::facade::patient_query())?)?).await?;
    assert_eq!(
        StatusCode::OK,
        status,
        "N6: consent fails nothing: {answer}"
    );
    let (status, text) = read(app.clone(), "/operator/consent", &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let decisions: ConsentDecisions = serde_json::from_str(&text)?;
    let (status, queries) = read(app, "/operator/queries", &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{queries}");
    Ok((text, decisions, serde_json::from_str(&queries)?))
}

#[tokio::test]
async fn an_exclusion_adds_one_record_naming_the_query_and_the_member_and_no_patient() -> TestResult
{
    let (text, decisions, queries) = after_one_query(&["node-b"]).await?;
    for withheld in [PATIENT, NAMESPACE, EHR_A, EHR_B] {
        assert!(
            !text.contains(withheld),
            "§5.4.1, N33: {withheld} reached the record: {text}"
        );
    }
    let [record] = decisions.page.items.as_slice() else {
        panic!("one record: {decisions:?}");
    };
    assert_eq!(ConsentOutcome::Excluded, record.outcome);
    assert_eq!(vec!["node-b".to_owned()], record.nodes);
    assert_eq!(2, record.candidates);
    let [query] = queries.page.items.as_slice() else {
        panic!("one query: {queries:?}");
    };
    assert_eq!(
        query.query_id, record.query_id,
        "the query id links the decision to its query"
    );
    assert_eq!(query.client, record.client);
    assert_eq!(1, decisions.summary.decisions);
    assert_eq!(
        Some(&1),
        decisions.summary.outcomes.get(&ConsentOutcome::Excluded)
    );
    assert_eq!(1, decisions.summary.nodes_excluded);
    let named: u64 = decisions.summary.clients.values().sum();
    assert_eq!(
        u64::from(record.client.is_some()),
        named,
        "the summary counts the record under its client: {decisions:?}"
    );
    assert!(decisions.page.replica.is_some(), "the replica is named");
    Ok(())
}

#[tokio::test]
async fn a_decision_that_denies_every_candidate_is_recorded_as_refused() -> TestResult {
    let (text, decisions, _) = after_one_query(&["node-a", "node-b"]).await?;
    assert!(!text.contains(PATIENT), "{text}");
    let [record] = decisions.page.items.as_slice() else {
        panic!("one record: {decisions:?}");
    };
    assert_eq!(ConsentOutcome::Refused, record.outcome);
    assert_eq!(vec!["node-a".to_owned(), "node-b".to_owned()], record.nodes);
    assert_eq!(2, decisions.summary.nodes_excluded);
    Ok(())
}

#[tokio::test]
async fn a_decision_that_denies_nothing_is_counted_and_adds_no_record() -> TestResult {
    let other = denied("SENTINEL-OTHER-PATIENT-7z", "node-b");
    let (_, decisions, _) = after_one_query_under(&other).await?;
    assert_eq!(0, decisions.page.total, "{decisions:?}");
    assert_eq!(1, decisions.summary.decisions, "{decisions:?}");
    assert_eq!(0, decisions.summary.nodes_excluded);
    Ok(())
}

#[tokio::test]
async fn the_consent_record_answers_the_operator_scope_only_and_a_page_at_a_time() -> TestResult {
    let (a, b) = members().await;
    let dir = tempfile::tempdir()?;
    let app = gateway_over(dir.path(), (&a, &b), "", &denied(PATIENT, "node-b"))?;
    let (status, _) = read(app.clone(), "/operator/consent", &bearer()?).await?;
    assert_eq!(StatusCode::FORBIDDEN, status, "a caller without the scope");
    let (status, text) = read(app, "/operator/consent?limit=101", &operator_bearer()?).await?;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    Ok(())
}
