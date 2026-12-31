// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The map mode of the prescription face (A102 point 1): a member declared
//! with `mode = "map"` is asked the reserved medication order query over
//! ITS-REST by its own `ehr_id` alone (§5.4.1, N33), only the compositions
//! its own system created are its prescriptions, each is mapped into an HL7
//! Europe MPD 1.0.0 `MedicationRequest-eu-mpd` listed beside a native
//! member's with a `Provenance` naming its member, a silent member fails the
//! search under all-or-nothing (§11.3, §11.4), and the read by the id the
//! search names asks that member alone for that composition.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::sync::LazyLock;

use axum::Router;
use axum::body::Body;
use eehrxf::crosswalk::prescription::MPD_MEDICATION_REQUEST;
use ferrofed_eehrxf::prescriptions::mapped::Template;
use ferrofed_registry::id::{EhrId, EndpointId};
use ferrofed_server::fhir_wire::locator::Locator;
use ferrofed_testkit::mock::Server;
use ferrofed_testkit::{ehdsi_language, medication};
use http::{Request, StatusCode};
use serde_json::Value;
use uuid::Uuid;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, ResponseTemplate};

use super::{RX_B, built, entries, own, own_endpoint, page, provenance_agent, search, searchset};
use crate::facade::{EHR_A, EHR_B, PATIENT, PATIENT_TAIL, received, wire};
use crate::fhir::{FHIR, TestResult};
use crate::support::call;

/// The versioned object node A's own medication order composition is held
/// under.
pub(super) const OWN: &str = "5f0c2a9e-0000-4000-8000-0000000000a1";

/// The version id of node A's own order, which node A's system created.
pub(super) const OWN_UID: &str = "5f0c2a9e-0000-4000-8000-0000000000a1::cdr-a.example.org::1";

/// The version id of an order node A holds that node B's system created.
const FOREIGN_UID: &str = "5f0c2a9e-0000-4000-8000-0000000000b9::cdr-b.example.org::1";

/// The archetype the medication order query selects compositions by.
const ORDER: &str = "openEHR-EHR-INSTRUCTION.medication_order.v3";

/// The synthetic medication order composition of the version id `uid`,
/// holding the prescription `prescription`.
pub(super) fn order(uid: &str, prescription: &str) -> Result<String, Box<dyn Error>> {
    let medication::Written {
        template,
        archetypes,
    } = medication::template()?;
    let source = Template::Adl2 {
        template: &template,
        archetypes: &archetypes,
    }
    .source()?;
    medication::order_composition(&source, uid, prescription)
}

/// A Query API answering the medication order query with the compositions
/// `held`, each its composition and its version id.
pub(super) async fn query_api(held: &[(String, &str)]) -> Server {
    let body = answered(held);
    let server = Server::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/query/aql"))
        .and(body_string_contains(ORDER))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(body.into_bytes(), "application/json"),
        )
        .mount(&server)
        .await;
    server
}

/// The `RESULT_SET` of the medication order query holding the compositions
/// `held`, each its composition and its version id.
fn answered(held: &[(String, &str)]) -> String {
    let columns = r#"[{"name":"composition","path":"c"},{"name":"uid","path":"c/uid/value"},{"name":"template_id","path":"c/archetype_details/template_id/value"}]"#;
    let rows: Vec<String> = held
        .iter()
        .map(|(composition, uid)| format!(r#"[{composition},"{uid}","{}"]"#, medication::TEMPLATE))
        .collect();
    format!(
        r#"{{"q":"node","columns":{columns},"rows":[{}]}}"#,
        rows.join(",")
    )
}

/// The `[[fhir.serve]]` table declaring node A in the map mode, with the
/// vendored medication template, and node B on its own endpoint.
fn served() -> String {
    served_with("", "")
}

/// The stub terminology server every map-mode gateway asks whether
/// eHDSILanguage holds a composition's language, started once on a runtime
/// of its own so it outlives each test's runtime.
#[expect(
    clippy::expect_used,
    reason = "a stub that cannot start fails every test that asks it, as a test assertion does"
)]
static LANGUAGE: LazyLock<Server> = LazyLock::new(|| {
    std::thread::spawn(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime for the stub should build")
            .block_on(ehdsi_language::start())
    })
    .join()
    .expect("the stub should start")
});

/// The `[[fhir.serve]]` table of [`served`], with the keys `keys` added to
/// node A's table and the tables `tables` after it, and the
/// `[eehrxf.terminology]` table of [`LANGUAGE`].
pub(super) fn served_with(keys: &str, tables: &str) -> String {
    served_in(keys, tables, &ehdsi_language::table(&LANGUAGE))
}

/// The `[[fhir.serve]]` table of [`served_with`], asking the terminology
/// server the `[eehrxf.terminology]` table `terminology` names.
pub(super) fn served_in(keys: &str, tables: &str, terminology: &str) -> String {
    let quoted = |path: &Path| toml::Value::String(path.display().to_string()).to_string();
    let archetypes: Vec<String> = medication::archetype_paths()
        .iter()
        .map(|path| quoted(path))
        .collect();
    format!(
        "\n[[fhir.serve]]\ncategory = \"Electronic-Prescriptions\"\nmembers = [\n  \
         {{ member = \"node-a\", mode = \"map\", template = {}, archetypes = [{}]{keys} }},\n  \"node-b\",\n]\n{tables}{}",
        quoted(&medication::template_path()),
        archetypes.join(", "),
        terminology
    )
}

/// The gateway over node A's Query API `a`, in the map mode, and node B,
/// whose Query API is `b` and whose own endpoint is `own_b`, the patient
/// known at both.
pub(super) fn gateway(
    dir: &Path,
    (a, b, own_b): (&Server, &Server, &Server),
) -> Result<Router, Box<dyn Error>> {
    gateway_with(dir, (a, b, own_b), &served())
}

/// The gateway of [`gateway`] with the `[[fhir.serve]]` tables `served`.
pub(super) fn gateway_with(
    dir: &Path,
    (a, b, own_b): (&Server, &Server, &Server),
    served: &str,
) -> Result<Router, Box<dyn Error>> {
    built(
        dir,
        (&a.uri(), &b.uri()),
        &[("node-a", EHR_A), ("node-b", EHR_B)],
        &own_endpoint("node-b-mpd", ("node-b", "org-b"), &own_b.uri()),
        ("", served),
    )
}

/// The match entries of the `searchset` `bundle` that claim the MPD
/// `MedicationRequest` profile and come from the mapping.
pub(super) fn mapped(bundle: &Value) -> Vec<&Value> {
    entries(bundle, "match")
        .into_iter()
        .filter(|resource| resource.pointer("/subject/identifier").is_some())
        .collect()
}

#[tokio::test]
async fn a_map_mode_members_own_orders_are_mapped_beside_a_native_members() -> TestResult {
    let a = query_api(&[
        (order(OWN_UID, "synthetic-rx-own")?, OWN_UID),
        (order(FOREIGN_UID, "synthetic-rx-foreign")?, FOREIGN_UID),
    ])
    .await;
    let b = Server::start().await;
    let own_b = own(page(searchset("https://cdr-b.example.org", &[RX_B], None))).await;
    let dir = tempfile::tempdir()?;
    let (status, text) = call(gateway(dir.path(), (&a, &b, &own_b))?, search("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let listed = mapped(&bundle);
    let [prescription] = listed.as_slice() else {
        return Err(format!("A102 point 1: node A's own order alone: {bundle}").into());
    };
    assert_eq!(
        prescription.pointer("/identifier/0/value"),
        Some(&Value::from("synthetic-rx-own"))
    );
    assert_eq!(
        prescription.pointer("/meta/profile/0"),
        Some(&Value::from(MPD_MEDICATION_REQUEST))
    );
    assert_eq!(
        prescription.pointer("/subject/identifier/value"),
        Some(&Value::from(PATIENT)),
        "FHIR R4 Reference.identifier: the patient the search names"
    );
    assert!(
        prescription
            .pointer("/text/div")
            .and_then(Value::as_str)
            .is_some_and(|div| div.contains("<p>")),
        "MyHealth@EU Requirements Catalogue 10.0.0 §1.14.2: the order's narrative: {prescription}"
    );
    assert!(
        prescription
            .pointer("/language")
            .and_then(Value::as_str)
            .is_some(),
        "the language the order is written in: {prescription}"
    );
    assert!(
        !text.contains("synthetic-rx-foreign"),
        "an order another system created is not node A's: {text}"
    );
    let id = prescription["id"].as_str().ok_or("an id")?;
    let url = format!("https://gw.example.org{FHIR}/MedicationRequest/{id}");
    assert_eq!(
        provenance_agent(&bundle, &url).as_deref(),
        Some("org-a"),
        "the Provenance names the member it was mapped from"
    );
    let included: Vec<&Value> = entries(&bundle, "include")
        .into_iter()
        .filter(|resource| resource["resourceType"] == "Medication")
        .collect();
    assert_eq!(1, included.len(), "the product the order names: {bundle}");
    assert_eq!(bundle["total"], Value::from(2), "node B's prescription too");
    for asked in received(&a).await? {
        assert!(asked.contains(EHR_A), "N33: node A's ehr_id: {asked}");
    }
    wire(&a)
        .await?
        .assert_withholds(&[PATIENT, PATIENT_TAIL], "N33: no patient identifier");
    Ok(())
}

#[tokio::test]
async fn a_silent_map_mode_member_fails_the_search_under_all_or_nothing() -> TestResult {
    let a = Server::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/query/aql"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&a)
        .await;
    let b = Server::start().await;
    let own_b = own(page(searchset("https://cdr-b.example.org", &[RX_B], None))).await;
    let dir = tempfile::tempdir()?;
    let (status, text) = call(gateway(dir.path(), (&a, &b, &own_b))?, search("")?).await?;
    assert_eq!(StatusCode::FAILED_DEPENDENCY, status, "§11.3: {text}");
    assert!(
        text.contains("node-a-pub"),
        "§11.4: the silent member is named: {text}"
    );
    Ok(())
}

#[tokio::test]
async fn a_mapped_prescription_is_read_at_its_member_by_its_composition() -> TestResult {
    let composition = order(OWN_UID, "synthetic-rx-own")?;
    let a = query_api(&[(composition.clone(), OWN_UID)]).await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/ehr/{EHR_A}/composition/{OWN}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(composition.into_bytes(), "application/json"),
        )
        .mount(&a)
        .await;
    let b = Server::start().await;
    let own_b = own(page(searchset("https://cdr-b.example.org", &[RX_B], None))).await;
    let dir = tempfile::tempdir()?;
    let router = gateway(dir.path(), (&a, &b, &own_b))?;
    let (status, text) = call(router.clone(), search("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let id = mapped(&bundle)
        .first()
        .and_then(|resource| resource["id"].as_str())
        .ok_or("a mapped prescription")?
        .to_owned();
    let read = Request::get(format!("{FHIR}/MedicationRequest/{id}")).body(Body::empty())?;
    let (status, text) = call(router, read).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let resource: Value = serde_json::from_str(&text)?;
    assert_eq!(
        resource["id"],
        Value::from(id.as_str()),
        "FHIR R4 http.html §3.1.0.2"
    );
    assert_eq!(
        resource.pointer("/identifier/0/value"),
        Some(&Value::from("synthetic-rx-own"))
    );
    assert_eq!(
        resource.pointer("/subject/identifier/value"),
        Some(&Value::from(PATIENT)),
        "the patient the identity binding names behind the ehr_id"
    );
    assert!(
        own_b.received_requests().await.unwrap_or_default().len() == 1,
        "the read asks node A alone"
    );
    Ok(())
}

#[tokio::test]
async fn a_mapped_id_whose_composition_another_system_created_has_no_owner() -> TestResult {
    let own_order = order(OWN_UID, "synthetic-rx-own")?;
    let a = query_api(&[(own_order, OWN_UID)]).await;
    let foreign = order(FOREIGN_UID, "synthetic-rx-foreign")?;
    Mock::given(method("GET"))
        .and(path(format!("/v1/ehr/{EHR_A}/composition/{OWN}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(foreign.into_bytes(), "application/json"),
        )
        .mount(&a)
        .await;
    let b = Server::start().await;
    let own_b = own(page(searchset("https://cdr-b.example.org", &[RX_B], None))).await;
    let dir = tempfile::tempdir()?;
    let router = gateway(dir.path(), (&a, &b, &own_b))?;
    let (_, text) = call(router.clone(), search("")?).await?;
    let bundle: Value = serde_json::from_str(&text)?;
    let id = mapped(&bundle)
        .first()
        .and_then(|resource| resource["id"].as_str())
        .ok_or("a mapped prescription")?
        .to_owned();
    let read = Request::get(format!("{FHIR}/MedicationRequest/{id}")).body(Body::empty())?;
    let (status, text) = call(router, read).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "A102 point 1: {text}");
    Ok(())
}

/// The face's id of the first prescription mapped from `composition`, held
/// under `ehr_id` at node A.
fn mapped_id(ehr_id: &str, composition: &str) -> Result<String, Box<dyn Error>> {
    let endpoint = EndpointId::new("node-a-pub")?;
    let composition = Uuid::try_parse(composition)?;
    Ok(
        Locator::mapped(endpoint, EhrId::new(ehr_id)?, composition, 0)
            .id()
            .ok_or("the parts fit an id")?,
    )
}

/// The patient's second record at node A, and the order held in it.
const SECOND_A: &str = "3333cccc-3333-4333-8333-333333333333";
const SECOND: &str = "5f0c2a9e-0000-4000-8000-0000000000a2";
const SECOND_UID: &str = "5f0c2a9e-0000-4000-8000-0000000000a2::cdr-a.example.org::1";

// NOTE: no specification governs a member with two records of one patient (#2602): our own
// design; a prescription's id names its record, so each record is asked on its own.
#[tokio::test]
async fn each_of_two_records_is_asked_and_its_prescriptions_name_it() -> TestResult {
    let a = Server::start().await;
    for (ehr_id, uid, prescription) in [
        (EHR_A, OWN_UID, "synthetic-rx-first"),
        (SECOND_A, SECOND_UID, "synthetic-rx-second"),
    ] {
        let body = answered(&[(order(uid, prescription)?, uid)]);
        Mock::given(method("POST"))
            .and(path("/v1/query/aql"))
            .and(body_string_contains(ehr_id))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(body.into_bytes(), "application/json"),
            )
            .mount(&a)
            .await;
    }
    let b = Server::start().await;
    let own_b = own(page(searchset("https://cdr-b.example.org", &[], None))).await;
    let dir = tempfile::tempdir()?;
    let app = built(
        dir.path(),
        (&a.uri(), &b.uri()),
        &[("node-a", EHR_A), ("node-a", SECOND_A), ("node-b", EHR_B)],
        &own_endpoint("node-b-mpd", ("node-b", "org-b"), &own_b.uri()),
        ("", &served()),
    )?;
    let (status, text) = call(app, search("")?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let bundle: Value = serde_json::from_str(&text)?;
    let listed: BTreeSet<(Option<String>, Option<String>)> = mapped(&bundle)
        .into_iter()
        .map(|resource| {
            let read = |pointer| {
                resource
                    .pointer(pointer)
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            };
            (read("/identifier/0/value"), read("/id"))
        })
        .collect();
    let expected = BTreeSet::from([
        (
            Some("synthetic-rx-first".to_owned()),
            Some(mapped_id(EHR_A, OWN)?),
        ),
        (
            Some("synthetic-rx-second".to_owned()),
            Some(mapped_id(SECOND_A, SECOND)?),
        ),
    ]);
    assert_eq!(expected, listed, "{bundle}");
    assert_eq!(
        1,
        text.matches("node-a-pub was asked for 2 records of this patient")
            .count(),
        "the member is named once: {text}"
    );
    assert!(!text.contains("node-b-mpd was asked"), "{text}");
    let asked = received(&a).await?;
    assert_eq!(2, asked.len(), "one request per record: {asked:?}");
    assert!(
        asked
            .iter()
            .all(|sent| sent.contains(EHR_A) != sent.contains(SECOND_A)),
        "each names one record: {asked:?}"
    );
    Ok(())
}
