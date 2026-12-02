// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `meta.federation.row_endpoints[]` through the façade (§9.5.1, N45, CP-42,
//! Track 1 of `testing.adoc`): every AQL answer attributes each row to the
//! endpoints that contributed it, aligned with `rows` after the Tier's
//! `ORDER BY` and `LIMIT`; a `DISTINCT` row two nodes returned and a
//! decomposed aggregate list both; opt-in dedup names the surviving copy; a
//! failing `504` carries `[]`; and the rows gain no endpoint column (N17).
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;

use ferrofed_testkit::mock::Server;
use http::StatusCode;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::facade::{
    Answer, EHR_A, EHR_B, NAMESPACE, PATIENT, body, crossref, dev_gateway, gateway, node_answering,
    patient_query, post, registry, schema,
};
use crate::support::call;

type TestResult = Result<(), Box<dyn Error>>;

/// A node answering any query with the rows `rows`, written as JSON arrays,
/// under `columns` columns.
async fn node(columns: usize, rows: &[&str]) -> Server {
    let names: Vec<String> = (0..columns)
        .map(|i| format!(r##"{{"name":"#{i}"}}"##))
        .collect();
    let answer = format!(
        r#"{{"q":"node","columns":[{}],"rows":[{}]}}"#,
        names.join(","),
        rows.join(",")
    );
    let server = Server::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/query/aql"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(answer.into_bytes(), "application/json"),
        )
        .mount(&server)
        .await;
    server
}

/// The answer of a gateway over `a` and `b`, with no identity tables, to
/// `query`, validated against the schema and §9.5.1.
async fn asked(
    a: &Server,
    b: &Server,
    query: &str,
) -> Result<(StatusCode, String), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let app = gateway(dir.path(), &registry(&a.uri(), &b.uri(), ""), "", "")?;
    let (status, text) = call(app, post(body(query)?)?).await?;
    schema::validate(&text)?;
    Ok((status, text))
}

// conformance: CP-42
#[tokio::test]
async fn a_plain_fan_out_attributes_each_row_to_its_node_and_adds_no_column() -> TestResult {
    let a = node_answering("uid-at-a").await;
    let b = node_answering("uid-at-b").await;
    let dir = tempfile::tempdir()?;
    let app = dev_gateway(
        dir.path(),
        &a.uri(),
        &b.uri(),
        &[("node-a", EHR_A), ("node-b", EHR_B)],
    )?;
    let (status, text) = call(app, post(body(&patient_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    schema::validate(&text)?;
    let answer: Answer = serde_json::from_str(&text)?;
    assert_eq!(
        answer.rows,
        [
            vec![PATIENT.to_owned(), "uid-at-a".to_owned()],
            vec![PATIENT.to_owned(), "uid-at-b".to_owned()],
        ],
        "N17: the rows carry no endpoint column the query did not select"
    );
    assert_eq!(
        answer.meta.federation.row_endpoints,
        [vec!["node-a-pub"], vec!["node-b-pub"]],
        "§9.5.1: one entry per row, in row order"
    );
    Ok(())
}

// conformance: CP-42
#[tokio::test]
async fn the_attribution_follows_the_rows_after_order_by_and_limit() -> TestResult {
    let a = node(1, &["[\"a1\"]", "[\"c1\"]"]).await;
    let b = node(1, &["[\"b1\"]", "[\"d1\"]"]).await;
    let query = "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c \
                 ORDER BY c/uid/value LIMIT 3";
    let (status, text) = asked(&a, &b, query).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let answer: Answer = serde_json::from_str(&text)?;
    assert_eq!(answer.rows, [vec!["a1"], vec!["b1"], vec!["c1"]]);
    assert_eq!(
        answer.meta.federation.row_endpoints,
        [vec!["node-a-pub"], vec!["node-b-pub"], vec!["node-a-pub"]],
        "§9.5.1, §11.6.1: aligned after the Tier re-orders and cuts"
    );
    Ok(())
}

// conformance: CP-42
#[tokio::test]
async fn a_distinct_row_both_nodes_returned_lists_both_in_endpoint_order() -> TestResult {
    let a = node(1, &["[\"alpha\"]", "[\"beta\"]"]).await;
    let b = node(1, &["[\"beta\"]"]).await;
    let query = "SELECT DISTINCT c/name/value FROM EHR e CONTAINS COMPOSITION c \
                 ORDER BY c/name/value";
    let (status, text) = asked(&a, &b, query).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let answer: Answer = serde_json::from_str(&text)?;
    assert_eq!(answer.rows, [vec!["alpha"], vec!["beta"]]);
    assert_eq!(
        answer.meta.federation.row_endpoints,
        [vec!["node-a-pub"], vec!["node-a-pub", "node-b-pub"]],
        "§9.5.1: every contributor once, in the order of endpoints[]"
    );
    Ok(())
}

// conformance: CP-42
#[tokio::test]
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: an aggregate row is read as JSON values, in tests only"
)]
async fn a_decomposed_count_lists_every_node_it_recombines() -> TestResult {
    let a = node(1, &["[3]"]).await;
    let b = node(1, &["[2]"]).await;
    let dir = tempfile::tempdir()?;
    let tables = crossref(&[("node-a", EHR_A), ("node-b", EHR_B)]);
    let app = gateway(
        dir.path(),
        &registry(&a.uri(), &b.uri(), ""),
        "profile = \"development\"",
        &tables,
    )?;
    let query = format!(
        "SELECT COUNT(*) AS n FROM EHR e CONTAINS COMPOSITION c \
         WHERE e/ehr_status/subject/external_ref/id/value = '{PATIENT}' \
         AND e/ehr_status/subject/external_ref/namespace = '{NAMESPACE}'"
    );
    let (status, text) = call(app, post(body(&query)?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    schema::validate(&text)?;
    let answer: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(
        answer.pointer("/rows"),
        Some(&serde_json::json!([[5]])),
        "{text}"
    );
    assert_eq!(
        answer.pointer("/meta/federation/row_endpoints"),
        Some(&serde_json::json!([["node-a-pub", "node-b-pub"]])),
        "§9.5.1, §11.6.3: the one row lists every endpoint it recombines"
    );
    Ok(())
}

// conformance: CP-42
#[tokio::test]
async fn a_failing_answer_attributes_no_row() -> TestResult {
    let a = node_answering("uid-at-a").await;
    let b = Server::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/query/aql"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&b)
        .await;
    let (status, text) = asked(
        &a,
        &b,
        "SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c",
    )
    .await?;
    assert!(
        matches!(
            status,
            StatusCode::GATEWAY_TIMEOUT | StatusCode::FAILED_DEPENDENCY
        ),
        "§11.2: {status} {text}"
    );
    let answer: Answer = serde_json::from_str(&text)?;
    assert!(answer.rows.is_empty(), "§11.4: {text}");
    assert!(
        answer.meta.federation.row_endpoints.is_empty(),
        "§9.5.1: a failing answer carries []: {text}"
    );
    Ok(())
}
