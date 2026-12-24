// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A localizer that does not answer never reads as a patient nobody holds
//! (§14.1: "'the localizer is down' never looks the same as 'this patient
//! has no data anywhere'"; N4, #2581): with the PIX Manager that localizes
//! and resolves the patient down, every route of the FHIR face that locates
//! a patient answers `424` with an `OperationOutcome` naming
//! `localization-unavailable`, asks no member, and the same route answers
//! as for an unknown patient when the Manager says it knows none.

use std::error::Error;

use axum::body::Body;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::{ehdsi_language, pdqm_stub};
use http::{Request, StatusCode};
use serde_json::Value;
use wiremock::matchers::any;
use wiremock::{Mock, ResponseTemplate};

use super::list::{self, native_endpoint};
use super::prescriptions::dispense::{self, BY_IDENTIFIER, SERVED_BOTH, dispensation};
use super::prescriptions::{self, SERVED};
use super::receive::{immunization, vaccination};
use super::{TestResult, UID_A, UID_B, lookup, node_holding, summary, supplier, text_registered};
use crate::support::call;

/// The bases no member's own endpoint is reached at.
const UNASKED: [&str; 2] = ["http://127.0.0.1:9/a", "http://127.0.0.1:9/b"];

/// Every kind of route of the face that locates a patient.
#[derive(Debug, Clone, Copy)]
enum Route {
    /// `GET {fhir-base}/Patient/$summary`.
    Summary,
    /// `GET {fhir-base}/DocumentReference`.
    List,
    /// `GET {fhir-base}/MedicationRequest`.
    Prescriptions,
    /// `GET {fhir-base}/Immunization`.
    Immunizations,
    /// `GET {fhir-base}/Patient`.
    Lookup,
    /// `POST {fhir-base}/MedicationDispense`.
    Dispensation,
}

impl Route {
    /// The request of the route for the test patient.
    fn request(self) -> Result<Request<Body>, http::Error> {
        match self {
            Self::Summary => summary(""),
            Self::List => list::list(""),
            Self::Prescriptions => prescriptions::search(""),
            Self::Immunizations => immunization::search(""),
            Self::Lookup => lookup::of_patient(),
            Self::Dispensation => dispense::post(&dispensation(BY_IDENTIFIER)),
        }
    }

    /// The registry entries and the tables the route is served with, the
    /// terminology server at `terminology`.
    fn served(self, terminology: &Server) -> (String, String) {
        let both = |own: fn(&str, (&str, &str), &str) -> String| {
            format!(
                "{}{}",
                own("node-a-own", ("node-a", "org-a"), UNASKED[0]),
                own("node-b-own", ("node-b", "org-b"), UNASKED[1])
            )
        };
        match self {
            Self::Summary | Self::Lookup => (String::new(), String::new()),
            Self::List => (both(native_endpoint), String::new()),
            Self::Prescriptions => (both(prescriptions::own_endpoint), SERVED.to_owned()),
            Self::Immunizations => (
                String::new(),
                format!(
                    "{}{}",
                    vaccination::declared(),
                    ehdsi_language::table(terminology)
                ),
            ),
            Self::Dispensation => (both(dispense::own_endpoint), SERVED_BOTH.to_owned()),
        }
    }
}

/// A PIX Manager that answers every request with `status` and `body`.
async fn manager(status: u16, body: &str) -> Server {
    let server = Server::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/fhir+json"),
        )
        .mount(&server)
        .await;
    server
}

/// What `route` answers while the PIX Manager `pix` localizes and resolves
/// the patient, and whether a member was asked.
async fn answered(
    route: Route,
    pix: &Server,
) -> Result<(StatusCode, String, bool), Box<dyn Error>> {
    let (a, b) = (node_holding(UID_A).await, node_holding(UID_B).await);
    let pdq = supplier().await;
    let terminology = ehdsi_language::start().await;
    let (members, tables) = route.served(&terminology);
    let tables = format!(
        "{tables}\n[[pixm.manager]]\nendpoint.url = \"{}/fhir/\"\n\n[pixm.manager.members]\n\
         \"node-a\" = \"urn:oid:2.999.10\"\n\"node-b\" = \"urn:oid:2.999.20\"\n\n\
         [federation.localization]\ntimeout = '1s'\n",
        pix.uri()
    );
    let dir = tempfile::tempdir()?;
    let text = text_registered(
        dir.path(),
        (&a.uri(), &b.uri(), &pdqm_stub::base_url(&pdq)),
        &[],
        &members,
        ("", &tables),
    )?
    .replace(
        "node_selection = \"ask-all\"",
        "node_selection = \"localized\"",
    );
    let settings = ferrofed_server::config::Config::from_sources(
        Some(&crate::support::signed(&text)),
        &std::collections::BTreeMap::new(),
    )?
    .resolve()?;
    let state = std::sync::Arc::new(ferrofed_server::state::AppState::build(&settings)?);
    let app = ferrofed_server::router(state, &crate::facade::settings_with_room());
    let (status, text) = call(app, route.request()?).await?;
    let asked = !crate::facade::received(&a).await?.is_empty()
        || !crate::facade::received(&b).await?.is_empty();
    Ok((status, text, asked))
}

/// Asserts that `route` says the localizer did not answer when it did not,
/// and answers another way when it knows no such patient.
async fn tells_an_outage_from_an_unknown_patient(route: Route) -> TestResult {
    let down = manager(500, "").await;
    let (status, text, asked) = answered(route, &down).await?;
    assert_eq!(
        StatusCode::FAILED_DEPENDENCY,
        status,
        "{route:?}: §14.1, never the answer for an unknown patient: {text}"
    );
    assert!(!asked, "{route:?}: fail-closed, no member is asked (N4)");
    let outcome: Value = serde_json::from_str(&text)?;
    let said = |pointer: &str| outcome.pointer(pointer).and_then(Value::as_str);
    assert_eq!(said("/resourceType"), Some("OperationOutcome"), "{outcome}");
    assert_eq!(said("/issue/0/severity"), Some("error"), "{outcome}");
    assert!(
        said("/issue/0/diagnostics")
            .is_some_and(|text| text.starts_with("localization-unavailable: ")),
        "{route:?}: the outcome names the failure: {outcome}"
    );

    let unknown = manager(
        404,
        r#"{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"not-found"}]}"#,
    )
    .await;
    let (status, text, asked) = answered(route, &unknown).await?;
    assert!(
        matches!(status, StatusCode::OK | StatusCode::NOT_FOUND),
        "{route:?}: a patient nobody holds is no outage: {status} {text}"
    );
    assert!(!text.contains("localization-unavailable"), "{text}");
    assert!(!asked, "{route:?}: nobody holds the patient");
    Ok(())
}

#[tokio::test]
async fn a_summary_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::Summary).await
}

#[tokio::test]
async fn a_document_list_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::List).await
}

#[tokio::test]
async fn a_prescription_search_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::Prescriptions).await
}

#[tokio::test]
async fn an_immunisation_search_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::Immunizations).await
}

#[tokio::test]
async fn a_patient_lookup_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::Lookup).await
}

#[tokio::test]
async fn a_dispensation_says_the_localizer_did_not_answer() -> TestResult {
    tells_an_outage_from_an_unknown_patient(Route::Dispensation).await
}

/// A localizer still silent when its budget ends did not answer, as one that
/// fails did not (§11.5, §14.1).
#[tokio::test]
async fn a_summary_says_the_localizer_was_silent_until_the_budget_ended() -> TestResult {
    let silent = Server::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(10)))
        .mount(&silent)
        .await;
    let (status, text, asked) = answered(Route::Summary, &silent).await?;
    assert_eq!(StatusCode::FAILED_DEPENDENCY, status, "§14.1: {text}");
    assert!(text.contains("localization-unavailable: "), "{text}");
    assert!(!asked, "fail-closed, no member is asked (N4)");
    Ok(())
}
