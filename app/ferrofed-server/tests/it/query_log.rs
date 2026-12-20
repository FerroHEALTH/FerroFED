// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The record of the federated queries a replica answered, on the operator
//! surface: `GET {base}/operator/queries` and
//! `GET {base}/operator/queries/{query_id}`. Each query adds one record with
//! its per-node outcomes, and no record holds a patient identifier, a
//! parameter value or a row (§5.4.1, N33). No specification governs the
//! record: our own design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;

use axum::Router;
use axum::body::Body;
use ferrofed_operator_api::query::{QueryDetail, QueryLog, QueryResult};
use http::{Request, StatusCode, header};

use crate::facade::{EHR_A, EHR_B, NAMESPACE, PATIENT, body, dev_gateway, node_answering, post};
use crate::support::caller::{bearer, operator_bearer};
use crate::support::{call, send_as_is};

type TestResult = Result<(), Box<dyn Error>>;

/// The row value node A answers with.
const ROW_A: &str = "row-a-uid::cdr-a.example.org::1";

/// The row value node B answers with.
const ROW_B: &str = "row-b-uid::cdr-b.example.org::1";

/// The status and body of a `GET` of `path` through `app` as `authorization`.
pub(crate) async fn read(
    app: Router,
    path: &str,
    authorization: &str,
) -> Result<(StatusCode, String), Box<dyn Error>> {
    let request = Request::get(path)
        .header(header::AUTHORIZATION, authorization)
        .body(Body::empty())?;
    let response = send_as_is(app, request).await?;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 256 * 1024).await?;
    Ok((status, String::from_utf8(bytes.to_vec())?))
}

/// A patient query naming [`PATIENT`] by a literal.
fn literal_query() -> String {
    format!(
        "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         AND e/ehr_status/subject/external_ref/namespace = '{NAMESPACE}'"
    )
}

/// The same patient query with the patient bound as parameters.
fn parameter_body() -> String {
    format!(
        r#"{{"q":"SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c WHERE e/ehr_status/subject/external_ref/id/value = $patient AND e/ehr_status/subject/external_ref/namespace = $namespace","query_parameters":{{"patient":"{PATIENT}","namespace":"{NAMESPACE}"}}}}"#
    )
}

#[tokio::test]
async fn each_query_adds_one_record_with_every_nodes_outcome_and_no_patient_data() -> TestResult {
    let a = node_answering(ROW_A).await;
    let b = node_answering(ROW_B).await;
    let dir = tempfile::tempdir()?;
    let app = dev_gateway(
        dir.path(),
        &a.uri(),
        &b.uri(),
        &[("node-a", EHR_A), ("node-b", EHR_B)],
    )?;
    let (status, answer) = call(app.clone(), post(body(&literal_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{answer}");
    let (status, answer) = call(app.clone(), post(parameter_body())?).await?;
    assert_eq!(StatusCode::OK, status, "{answer}");

    let (status, text) = read(app.clone(), "/operator/queries", &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    for withheld in [PATIENT, NAMESPACE, ROW_A, ROW_B, EHR_A, EHR_B] {
        assert!(
            !text.contains(withheld),
            "{withheld} reached the record: {text}"
        );
    }
    let log: QueryLog = serde_json::from_str(&text)?;
    assert_eq!(2, log.page.total, "{log:?}");
    assert_eq!(2, log.summary.queries);
    assert_eq!(Some(&2), log.summary.results.get(&QueryResult::Complete));
    assert!(log.page.replica.is_some(), "the replica is named");
    let [newest, oldest] = log.page.items.as_slice() else {
        panic!("two records: {log:?}");
    };
    assert_eq!(2, newest.parameters);
    assert_eq!(
        None, newest.aql,
        "a bound parameter's value is in the node AQL"
    );
    assert_eq!(0, oldest.parameters);
    let aql = oldest.aql.as_deref().ok_or("the node AQL is kept")?;
    assert!(aql.contains("$ferrofed_node_ehr_id"), "{aql}");
    assert_eq!(QueryResult::Complete, oldest.result);
    assert_eq!(2, oldest.rows);
    assert_eq!((2, 2), oldest.answered());
    for node in &oldest.nodes {
        assert_eq!("active", node.status, "{node:?}");
        assert_eq!(Some(1), node.rows, "{node:?}");
        assert!(node.latency_ms.is_some(), "{node:?}");
    }

    let (status, text) = read(
        app,
        &format!("/operator/queries/{}", oldest.query_id),
        &operator_bearer()?,
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let detail: QueryDetail = serde_json::from_str(&text)?;
    assert_eq!(oldest, &detail.query);
    Ok(())
}

#[tokio::test]
async fn a_refused_query_is_recorded_with_its_code_and_no_text() -> TestResult {
    let a = node_answering(ROW_A).await;
    let b = node_answering(ROW_B).await;
    let dir = tempfile::tempdir()?;
    let app = dev_gateway(dir.path(), &a.uri(), &b.uri(), &[])?;
    let refused = format!(
        "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         OR c/name/value = 'x'"
    );
    let (status, answer) = call(app.clone(), post(body(&refused)?)?).await?;
    assert!(status.is_client_error(), "{status}: {answer}");
    let (status, text) = read(app, "/operator/queries?result=refused", &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    assert!(
        !text.contains(PATIENT),
        "the patient reached the record: {text}"
    );
    let log: QueryLog = serde_json::from_str(&text)?;
    let [record] = log.page.items.as_slice() else {
        panic!("one record: {log:?}");
    };
    assert_eq!(QueryResult::Refused, record.result);
    assert_eq!(None, record.aql);
    assert!(record.code.is_some(), "{record:?}");
    assert!(record.nodes.is_empty(), "{record:?}");
    Ok(())
}

#[tokio::test]
async fn the_query_record_answers_the_operator_scope_only_and_a_page_at_a_time() -> TestResult {
    let dir = tempfile::tempdir()?;
    let app = dev_gateway(
        dir.path(),
        "http://127.0.0.1:9/a",
        "http://127.0.0.1:9/b",
        &[],
    )?;
    let (status, _) = read(app.clone(), "/operator/queries", &bearer()?).await?;
    assert_eq!(StatusCode::FORBIDDEN, status, "a caller without the scope");
    let (status, text) = read(
        app.clone(),
        "/operator/queries?limit=101",
        &operator_bearer()?,
    )
    .await?;
    assert_eq!(StatusCode::BAD_REQUEST, status, "{text}");
    let (status, text) = read(app, "/operator/queries/no-such-query", &operator_bearer()?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    Ok(())
}

#[tokio::test]
async fn the_node_filter_lists_only_the_queries_whose_answers_name_the_node() -> TestResult {
    let a = node_answering(ROW_A).await;
    let b = node_answering(ROW_B).await;
    let dir = tempfile::tempdir()?;
    let app = dev_gateway(
        dir.path(),
        &a.uri(),
        &b.uri(),
        &[("node-a", EHR_A), ("node-b", EHR_B)],
    )?;
    let (status, answer) = call(app.clone(), post(body(&literal_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{answer}");
    let refused = format!(
        "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         OR c/name/value = 'x'"
    );
    let (status, answer) = call(app.clone(), post(body(&refused)?)?).await?;
    assert!(status.is_client_error(), "{status}: {answer}");

    let (status, text) = read(
        app.clone(),
        "/operator/queries?node=node-a",
        &operator_bearer()?,
    )
    .await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let log: QueryLog = serde_json::from_str(&text)?;
    let [record] = log.page.items.as_slice() else {
        panic!("the one query that asked node A: {log:?}");
    };
    assert!(
        record
            .nodes
            .iter()
            .any(|answer| answer.node.as_deref() == Some("node-a")),
        "{record:?}"
    );
    assert_eq!(2, log.summary.queries, "the summary stays the window's");

    let (status, text) = read(app, "/operator/queries?node=node-c", &operator_bearer()?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let log: QueryLog = serde_json::from_str(&text)?;
    assert_eq!(
        0, log.page.total,
        "no query asked a node the registry lacks"
    );
    Ok(())
}
