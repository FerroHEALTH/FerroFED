// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The FHIR face's stable ids over FerroFED's own store on a real PostgreSQL
//! serving TLS (#1976, #1977): `patient=Patient/<id>` lists the patient's
//! documents, `_id` alone and `GET DocumentReference/{id}` answer a listed
//! document, and an id the store does not hold, never recorded or past its
//! window, asks for the search again (an `outcome` entry, FHIR R4 search
//! §3.1.1.7, or a `404` for a read), with no member asked; and an
//! immunisation a search named is read by its id (#2408).

use ferrofed_testkit::containers::{self, database};
use http::StatusCode;

use super::TestResult;
use super::store::{executed, store_toml};
use crate::fhir::list::document::{get, ids, interactions};
use crate::fhir::list::patient::{SUMMARY_TYPE, declared, listed, patient_id, search, unknown};
use crate::fhir::list::{DOCUMENT_A, DOCUMENT_B, Members, entries, fhir_document, list};
use crate::fhir::receive::vaccination::{VERSION, gateway_storing, holding, row, supplier};
use crate::support::call;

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
async fn with_the_store_an_immunisation_is_read_by_its_id() -> TestResult {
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
    let identifier = format!(
        "{}%7C{}",
        crate::facade::NAMESPACE.replace(':', "%3A"),
        crate::facade::PATIENT
    );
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
    let never = "a".repeat(52);
    let (status, text) = call(app, get(&format!("Immunization/{never}"))?).await?;
    assert_eq!(StatusCode::NOT_FOUND, status, "{text}");
    Ok(())
}
