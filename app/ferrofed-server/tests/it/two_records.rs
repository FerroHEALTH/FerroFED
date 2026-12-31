// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A patient one member holds two records of (#2602): both are read in one
//! request to the member and the answer says there were two, nothing is
//! chosen between them where one EHR has to be, and a member the
//! cross-reference names a former record at is not read. §5.2 and N7 speak of one
//! `ehr_id` per node, so no specification governs these: our own design.
#![allow(
    clippy::panic_in_result_fn,
    reason = "test assertions in tests that return their setup errors"
)]

use std::error::Error;
use std::path::Path;

use axum::Router;
use axum::body::Body;
use ferrofed_testkit::mock::Server;
use http::{Request, StatusCode};
use serde::Deserialize;

use crate::facade::{
    EHR_A, EHR_B, NAMESPACE, PATIENT, body, crossref, gateway, node_answering, patient_query, post,
    received, registry, schema, wire,
};
use crate::support::{call, error_body};

type TestResult = Result<(), Box<dyn Error>>;

/// The patient's second record at node A.
const SECOND_A: &str = "3333cccc-3333-4333-8333-333333333333";

/// A gateway whose cross-reference holds two records of the patient at node
/// A, the second as `old` when `old`, and one at node B when `at_b`.
fn over(
    dir: &Path,
    (a, b): (&Server, &Server),
    old: bool,
    at_b: bool,
) -> Result<Router, Box<dyn Error>> {
    let mut rows = crossref(&[("node-a", EHR_A), ("node-a", SECOND_A)]);
    if old {
        rows.push_str("old = true\n");
    }
    if at_b {
        rows.push_str(&crossref(&[("node-b", EHR_B)]));
    }
    gateway(
        dir,
        &registry(&a.uri(), &b.uri(), ""),
        "profile = \"development\"",
        &rows,
    )
}

/// The members of an answer these cases read.
#[derive(Deserialize)]
struct Answered {
    meta: Meta,
}

/// `meta`.
#[derive(Deserialize)]
struct Meta {
    federation: Reported,
}

/// `meta.federation`.
#[derive(Deserialize)]
struct Reported {
    endpoints: Vec<Endpoint>,
}

/// One entry of `meta.federation.endpoints[]`.
#[derive(Deserialize)]
struct Endpoint {
    id: String,
    status: String,
    ehr_count: Option<u64>,
}

/// The status and the `ehr_count` of the endpoint `id` in the answer `text`.
fn counted(text: &str, id: &str) -> Result<(String, Option<u64>), Box<dyn Error>> {
    let answer: Answered = serde_json::from_str(text)?;
    let endpoints = answer.meta.federation.endpoints;
    let endpoint = endpoints
        .into_iter()
        .find(|endpoint| endpoint.id == id)
        .ok_or("the endpoint is reported")?;
    Ok((endpoint.status, endpoint.ehr_count))
}

// conformance: CP-26
#[tokio::test]
async fn both_records_are_read_in_one_request_and_the_answer_counts_them() -> TestResult {
    let a = node_answering("8849182a-1d4b-4e3d-a3f3-f303d2f4f34b::cdr-a.example.org::1").await;
    let b = node_answering("6ba7b810-9dad-41d1-80b4-00c04fd430c8::cdr-b.example.org::1").await;
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), false, true)?;
    let (status, text) = call(app, post(body(&patient_query())?)?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    schema::validate(&text)?;
    let sent = received(&a).await?;
    let [sent] = sent.as_slice() else {
        return Err(format!("one request asks for both: {sent:?}").into());
    };
    let scoped = format!("MATCHES {{'{EHR_A}', '{SECOND_A}'}}");
    assert!(sent.contains(&scoped), "{sent}");
    assert_eq!(
        ("active".to_owned(), Some(2)),
        counted(&text, "node-a-pub")?,
        "{text}"
    );
    assert_eq!(
        ("active".to_owned(), None),
        counted(&text, "node-b-pub")?,
        "one record is not remarked on: {text}"
    );
    wire(&a)
        .await?
        .assert_withholds(&[PATIENT, NAMESPACE], "both records (§5.4.1, N33)");
    Ok(())
}

// NOTE: FHIR R4 identifier-use: `old` is "no longer considered valid"; PIXm is silent on it, and no
// specification says what a gateway does then: our own design, the member is not read.
#[tokio::test]
async fn a_member_with_a_former_record_is_not_read_and_the_answer_says_why() -> TestResult {
    let (a, b) = (Server::start().await, Server::start().await);
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), true, true)?;
    let (status, text) = call(app, post(body(&patient_query())?)?).await?;
    assert_eq!(StatusCode::FAILED_DEPENDENCY, status, "{text}");
    schema::validate(&text)?;
    assert_eq!(
        ("not-resolved".to_owned(), None),
        counted(&text, "node-a-pub")?,
        "{text}"
    );
    assert!(
        text.contains("names a former record of the patient at this member"),
        "{text}"
    );
    assert!(
        !text.contains(EHR_A) && !text.contains(SECOND_A),
        "neither record is quoted: {text}"
    );
    assert!(received(&a).await?.is_empty(), "the member is not asked");
    Ok(())
}

/// The read of the patient's EHR by subject.
fn by_subject() -> Result<Request<Body>, http::Error> {
    Request::get(format!(
        "/v1/ehr?subject_id={PATIENT}&subject_namespace={NAMESPACE}"
    ))
    .body(Body::empty())
}

#[tokio::test]
async fn one_ehr_by_subject_is_not_chosen_between_two_current_records() -> TestResult {
    by_subject_is_refused(false).await
}

#[tokio::test]
async fn one_ehr_by_subject_is_not_answered_beside_a_former_record() -> TestResult {
    by_subject_is_refused(true).await
}

/// The read by subject over node A's two records, the second as `old` when
/// `old`, is a `409` naming the endpoint, with nothing asked.
async fn by_subject_is_refused(old: bool) -> TestResult {
    let (a, b) = (Server::start().await, Server::start().await);
    let dir = tempfile::tempdir()?;
    let app = over(dir.path(), (&a, &b), old, false)?;
    let (status, text) = call(app, by_subject()?).await?;
    assert_eq!(StatusCode::CONFLICT, status, "{text}");
    let error = error_body(&text)?;
    assert_eq!("subject-records", error.code, "{text}");
    assert!(error.message.contains("node-a-pub"), "{}", error.message);
    assert!(
        !text.contains(EHR_A) && !text.contains(PATIENT),
        "neither record nor the patient is quoted: {text}"
    );
    assert!(received(&a).await?.is_empty(), "no member is asked");
    Ok(())
}
