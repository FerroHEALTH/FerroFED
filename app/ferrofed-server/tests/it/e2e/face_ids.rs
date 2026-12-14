// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The FHIR face's stable ids over FerroFED's own store on a real PostgreSQL
//! serving TLS (#1976, #1977): `patient=Patient/<id>` lists the patient's
//! documents, `_id` alone and `GET DocumentReference/{id}` answer a listed
//! document, and an id the store does not hold, never recorded or past its
//! window, asks for the search again (an `outcome` entry, FHIR R4 search
//! §3.1.1.7, or a `404` for a read), with no member asked;
//! `patient=Patient/<id>` lists the patient's prescriptions (#2407); and an
//! immunisation a search named is read by its id (#2408), and `patient=` finds
//! the patient's document `Bundle`s (#2409).

use ferrofed_testkit::containers::{self, database};
use http::StatusCode;

use super::TestResult;
use super::store::{executed, store_toml};
use crate::facade::{NAMESPACE, PATIENT};
use crate::fhir::list::document::{get, ids, interactions};
use crate::fhir::list::patient::{SUMMARY_TYPE, declared, listed, patient_id, search, unknown};
use crate::fhir::list::{DOCUMENT_A, DOCUMENT_B, Members, entries, fhir_document, list};
use crate::fhir::prescriptions::{self, RX_A2, RX_B};
use crate::fhir::receive::vaccination::{VERSION, gateway_storing, holding, row, supplier};
use crate::support::call;
use ferrofed_testkit::pdqm_stub::{self, Entry};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_the_store_a_patient_id_lists_its_documents_until_it_expires() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("patient_id", &[]).await?;
    let members = Members::start(fhir_document(DOCUMENT_A), fhir_document(DOCUMENT_B)).await?;
    let dir = tempfile::tempdir()?;
    let store = store_toml(&server, "patient_id", dir.path())?;
    let app = tokio::task::block_in_place(|| members.gateway(dir.path(), ("", &store)))?;
    assert!(declared(&app).await?.iter().any(|name| name == "patient"));
    let by_identifier = listed(&app, list(SUMMARY_TYPE)?).await?;
    let id = patient_id(&by_identifier)?;
    for reference in [format!("Patient%2F{id}"), id.clone()] {
        let by_id = listed(&app, search(&format!("patient={reference}{SUMMARY_TYPE}"))?).await?;
        assert_eq!(
            entries(&by_id, "match").len(),
            entries(&by_identifier, "match").len(),
            "the id resolves to the patient the identifier names: {by_id}"
        );
        assert_eq!(patient_id(&by_id)?, id);
    }
    let never = "a".repeat(52);
    unknown(&listed(&app, search(&format!("patient=Patient%2F{never}"))?).await?)?;
    executed(
        &server.plain_url("patient_id"),
        "UPDATE ferrofed.face_id SET expires_at = now() - interval '1 second'",
    )
    .await?;
    members.proxy_a.clear_journal();
    members.proxy_b.clear_journal();
    unknown(&listed(&app, search(&format!("patient=Patient%2F{id}"))?).await?)?;
    assert!(
        members.proxy_a.journal().is_empty() && members.proxy_b.journal().is_empty(),
        "an expired id asks no member"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: the read document is compared as a JSON value"
)]
async fn with_the_store_a_document_is_read_by_its_id_until_it_expires() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("document_id", &[]).await?;
    let members = Members::start(fhir_document(DOCUMENT_A), fhir_document(DOCUMENT_B)).await?;
    let dir = tempfile::tempdir()?;
    let store = store_toml(&server, "document_id", dir.path())?;
    let app = tokio::task::block_in_place(|| members.gateway(dir.path(), ("", &store)))?;
    assert!(interactions(&app).await?.iter().any(|code| code == "read"));
    let bundle = listed(&app, list(SUMMARY_TYPE)?).await?;
    let matches = entries(&bundle, "match");
    let listed_one = matches.first().ok_or("an entry")?;
    let one = listed_one["id"].as_str().ok_or("an id")?;
    let (status, text) = call(app.clone(), get(&format!("DocumentReference/{one}"))?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let read: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(read["resourceType"], "DocumentReference", "{read}");
    assert_eq!(read["id"], listed_one["id"]);
    assert_eq!(read["masterIdentifier"], listed_one["masterIdentifier"]);
    let alone = listed(&app, get(&format!("DocumentReference?_id={one}"))?).await?;
    assert_eq!(ids(&alone), vec![one.to_owned()]);
    let never = "a".repeat(52);
    let (status, text) = call(app.clone(), get(&format!("DocumentReference/{never}"))?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    assert!(
        text.contains("repeat the Patient lookup or the document search"),
        "{text}"
    );
    executed(
        &server.plain_url("document_id"),
        "UPDATE ferrofed.face_id SET expires_at = now() - interval '1 second'",
    )
    .await?;
    members.proxy_a.clear_journal();
    members.proxy_b.clear_journal();
    let (status, text) = call(app.clone(), get(&format!("DocumentReference/{one}"))?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    assert!(
        members.proxy_a.journal().is_empty() && members.proxy_b.journal().is_empty(),
        "an expired id asks no member"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[expect(
    clippy::disallowed_types,
    reason = "the test seam: the read immunisation is compared as a JSON value"
)]
async fn with_the_store_a_patient_id_finds_its_immunisations_and_documents() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("immunization_id", &[]).await?;
    let attested = format!("[{}]", ferrofed_testkit::vaccination::attestation(false));
    let version = ferrofed_testkit::vaccination::original_version(VERSION, Some(&attested));
    let (a, b) = (
        holding(&row(&attested)?, Some(&version)).await,
        holding("", None).await,
    );
    let dir = tempfile::tempdir()?;
    let pdq = supplier(Some("1970-01-01")).await;
    let store = store_toml(&server, "immunization_id", dir.path())?;
    let (app, _terminology) = gateway_storing(dir.path(), (&a, &b), &pdq, &store).await?;
    let identifier = format!("{}%7C{}", NAMESPACE.replace(':', "%3A"), PATIENT);
    let found = listed(
        &app,
        get(&format!("Immunization?patient.identifier={identifier}"))?,
    )
    .await?;
    let first = ids(&found);
    let one = first.first().ok_or(format!("an immunisation: {found}"))?;
    let (status, text) = call(app.clone(), get(&format!("Immunization/{one}"))?).await?;
    assert_eq!(StatusCode::OK, status, "{text}");
    let read: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(read["resourceType"], "Immunization", "{read}");
    assert_eq!(read["id"].as_str(), Some(one.as_str()));
    let patient = read
        .pointer("/patient/reference")
        .and_then(serde_json::Value::as_str)
        .ok_or("the patient reference")?;
    let by_patient = listed(
        &app,
        get(&format!(
            "Immunization?patient={}",
            patient.replace('/', "%2F")
        ))?,
    )
    .await?;
    assert_eq!(
        ids(&by_patient),
        first,
        "patient= names the same immunisations"
    );
    let documents = listed(
        &app,
        get(&format!("Bundle?patient={}", patient.replace('/', "%2F")))?,
    )
    .await?;
    assert!(
        !entries(&documents, "match").is_empty(),
        "patient= names the patient's documents: {documents}"
    );
    let never = "a".repeat(52);
    let (status, text) = call(app, get(&format!("Immunization/{never}"))?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_the_store_a_patient_id_lists_its_prescriptions() -> TestResult {
    if !containers::e2e_enabled() {
        return Ok(());
    }
    let server = database::postgres_tls("prescription_id", &[]).await?;
    let members = prescriptions::Members::start(
        prescriptions::page(prescriptions::searchset(
            "https://cdr-a.example.org",
            &[RX_A2],
            None,
        )),
        prescriptions::page(prescriptions::searchset(
            "https://cdr-b.example.org",
            &[RX_B],
            None,
        )),
    )
    .await?;
    let dir = tempfile::tempdir()?;
    let store = store_toml(&server, "prescription_id", dir.path())?;
    let known = Entry::new(&[(NAMESPACE, PATIENT)]).named(
        ("SENTINEL-FAMILY-p2407", "SENTINEL-GIVEN-p2407"),
        Some("1970-01-01"),
    );
    let pdq =
        pdqm_stub::answering(std::slice::from_ref(&known), std::slice::from_ref(&known)).await;
    let supplier = pdqm_stub::base_url(&pdq);
    let app = tokio::task::block_in_place(|| members.supplied(dir.path(), &supplier, &store))?;
    let identifier = format!("{}%7C{PATIENT}", NAMESPACE.replace(':', "%3A"));
    let looked_up = listed(&app, get(&format!("Patient?identifier={identifier}"))?).await?;
    let id = prescriptions::entries(&looked_up, "match")
        .first()
        .and_then(|patient| patient["id"].as_str())
        .ok_or("the Patient the lookup answered")?
        .to_owned();
    let by_identifier = listed(
        &app,
        get(&format!(
            "MedicationRequest?patient.identifier={identifier}"
        ))?,
    )
    .await?;
    let by_id = listed(
        &app,
        get(&format!("MedicationRequest?patient=Patient%2F{id}"))?,
    )
    .await?;
    assert_eq!(ids(&by_id).len(), 2, "{by_id}");
    assert_eq!(ids(&by_id), ids(&by_identifier));
    let never = "a".repeat(52);
    unknown(
        &listed(
            &app,
            get(&format!("MedicationRequest?patient=Patient%2F{never}"))?,
        )
        .await?,
    )?;
    Ok(())
}
