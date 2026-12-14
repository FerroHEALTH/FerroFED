// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The immunisation search and read on the FHIR face (MyHealth@EU `NCPeH`
//! API 10.0.0-ci, `CapabilityStatementMyHealthEu`).
//!
//! `GET {fhir-base}/Immunization?patient.identifier=system|value`, or
//! `patient=Patient/{id}` with `[store]`, gathers the vaccination histories
//! the document list names for the patient, writes each as the read of its
//! entry does ([`super::written::read`]), and answers every `Immunization`
//! of them that the parameters beside the patient select
//! ([`ferrofed_eehrxf::immunizations`]), each named by an id of the face's
//! derived from its history and its place in it. A history that cannot be
//! written, and a member that did not answer, is named in an `outcome`
//! entry. `GET {fhir-base}/Immunization/{id}` reads one, found by the
//! search of the patient the id stands for, as a listed document's read
//! is. Without `[fhir.vaccination]` the face writes no history and serves
//! no immunisation. Answering immunisations from the written histories is
//! our own design: no specification governs it.

use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::Path;
use axum::response::Response;
use ferrofed_eehrxf::face;
use ferrofed_eehrxf::immunizations::{self, RESOURCE, SearchRefusal, SearchRequest};
use ferrofed_eehrxf::list;
use ferrofed_eehrxf::report::Written;
use fhir_types::codec::Value;
use fhir_types::r4::operation_outcome::OperationOutcome;
use fhir_types::r4::resource::{Resource, UnknownResource};
use http::{StatusCode, Uri};

use super::admission::{Admitted, Asked};
use super::list::Mode;
use super::trc::Service;
use super::written::minted_urn;
use super::{UNADMITTED, attach, outcome};
use crate::access::{Accessed, NoAccess};
use crate::facade::request::Arrived;
use crate::facade::summary::own::Wanted;
use crate::facade::summary::{self as gathered, Gathered, Scope, Unsummarised};
use crate::fhir_wire::fhir_json;

/// The most bytes of a written vaccination history the search reads.
// NOTE: no specification governs this: our own design; a history is a document of one member's
// immunisation list, far below this bound.
const HISTORY_LIMIT: usize = 16 * 1024 * 1024;

/// `GET {fhir-base}/Immunization`.
pub(super) async fn search(asked: Asked, uri: Uri) -> Response {
    answered(asked, SearchRequest::from_query(uri.query()), Mode::Search).await
}

/// `GET {fhir-base}/Immunization/{id}`: the immunisation the search of the
/// patient the id stands for names by `id`.
pub(super) async fn read(asked: Asked, Path(id): Path<String>) -> Response {
    answered(asked, SearchRequest::read(&id), Mode::Read).await
}

/// The answer to the immunisation search `read` in the mode `mode`.
async fn answered(
    asked: Asked,
    read: Result<SearchRequest, SearchRefusal>,
    mode: Mode,
) -> Response {
    let writes = asked
        .state
        .fhir()
        .is_some_and(|fhir| fhir.writes(Written::Vaccination).is_some());
    super::searched(
        (&asked, Instant::now()),
        read,
        UNADMITTED,
        |_| {
            if writes {
                ControlFlow::Continue(())
            } else {
                let mut response = outcome(
                    StatusCode::NOT_FOUND,
                    "not-supported",
                    "immunisations are not served by this deployment: it writes no vaccination history",
                );
                response.extensions_mut().insert(NoAccess);
                ControlFlow::Break(response)
            }
        },
        async |read, admitted, arrived| {
            let federation = &admitted.federation;
            let store = asked.state.store().map(AsRef::as_ref);
            let (system, value) =
                match super::list::named(store, admitted.fhir, (read.subject(), mode)).await {
                    Ok(named) => named,
                    Err(answer) => return answer,
                };
            let patient = (system.as_str(), value.as_str());
            if let Err(refused) =
                super::trc::named(admitted, &arrived, patient, Service::PatientSummary)
            {
                return refused;
            }
            let wanted = Wanted {
                written: BTreeSet::from([Written::Vaccination]),
                ..Wanted::default()
            };
            match gathered::gather(
                Arc::clone(federation),
                arrived,
                patient,
                (Scope::Immunizations, wanted),
            )
            .await
            {
                Ok(gathered) => {
                    found(store, (admitted, arrived), (&gathered, read, mode), patient).await
                }
                // NOTE: FHIR R4 search, Federation Tier §11.3: a patient no member holds has no
                // immunisation, and answers as one no member may disclose does.
                Err(unsummarised) if unsummarised.reaches_no_member() => {
                    let mut response = nothing(mode);
                    response.extensions_mut().insert(NoAccess);
                    response
                }
                Err(Unsummarised::NotFound(gathered)) => {
                    let mut response = nothing(mode);
                    let accessed = gathered.and_then(|gathered| {
                        gathered::access::accessed(
                            federation,
                            &gathered,
                            patient,
                            (Scope::Immunizations, None),
                        )
                    });
                    attach(&mut response, accessed);
                    response
                }
                Err(unsummarised) => super::patient_summary::refused(
                    federation,
                    (unsummarised, Scope::Immunizations),
                    patient,
                    (admitted.request_id, admitted.outbound),
                ),
            }
        },
    )
    .await
}

/// The immunisations `gathered` gives for `patient`, every id it names
/// recorded in `store` as standing for the patient.
async fn found(
    store: Option<&crate::store::Store>,
    (admitted, arrived): (&Admitted<'_>, Arrived<'_>),
    (gathered, read, mode): (&Gathered, &SearchRequest, Mode),
    patient: (&str, &str),
) -> Response {
    let (federation, fhir) = (&admitted.federation, admitted.fhir);
    let subject = super::written::subject(admitted, &arrived, gathered, patient).await;
    let (histories, mut outcomes) =
        super::written::histories(federation, gathered, subject.as_ref());
    let patient_id = fhir.ids.patient(patient);
    let mut ids = vec![patient_id.clone()];
    let mut matches = Vec::new();
    let now = jiff::Timestamp::now();
    let mut reads = Vec::new();
    for (member, version) in histories {
        let mut written = super::written::read(
            admitted,
            &arrived,
            (&member, Written::Vaccination, &version),
        )
        .await;
        reads.extend(written.extensions_mut().remove::<Accessed>());
        let bundle = match history(written).await {
            Ok(bundle) => bundle,
            Err(reason) => {
                outcomes.push((
                    minted_urn(),
                    list::unavailable(member.via.as_str(), Written::Vaccination.named(), &reason),
                ));
                continue;
            }
        };
        for (place, mut immunization) in immunizations::of_history(&bundle) {
            let id = fhir
                .ids
                .document((member.via.as_str(), &format!("{version}#{place}")));
            immunizations::named(&mut immunization, id.as_str(), patient_id.as_str());
            if read.selects(&immunization, now) {
                matches.push((
                    format!("{}/{RESOURCE}/{}", fhir.absolute, id.as_str()),
                    Resource::Unknown(UnknownResource {
                        resource_type: RESOURCE.to_owned(),
                        body: immunization,
                    }),
                ));
            }
            ids.push(id);
        }
    }
    super::face_id::record(store, fhir, patient, ids, &admitted.logged).await;
    let mut response = match mode {
        Mode::Search => fhir_json(StatusCode::OK, &face::searchset(matches, outcomes)),
        Mode::Read => match matches.into_iter().next() {
            Some((_, resource)) => fhir_json(StatusCode::OK, &resource),
            None => nothing(mode),
        },
    };
    let accessed =
        gathered::access::accessed(federation, gathered, patient, (Scope::Immunizations, None))
            .map(|accessed| reads.into_iter().fold(accessed, Accessed::absorbing));
    attach(&mut response, accessed);
    response
}

/// The vaccination history the read of its entry answered with, or why
/// there is none: the diagnostics of the outcome it answered with.
async fn history(written: Response) -> Result<Value, String> {
    let status = written.status();
    let bytes = axum::body::to_bytes(written.into_body(), HISTORY_LIMIT)
        .await
        .map_err(|_unread| String::from("the history could not be read"))?;
    if status != StatusCode::OK {
        // NOTE: an answer that is no outcome is legitimately one with no diagnostics to name.
        let diagnostics = serde_json::from_slice::<OperationOutcome>(&bytes)
            .ok()
            .and_then(|outcome| outcome.issue.into_iter().next())
            .and_then(|issue| issue.diagnostics)
            .and_then(|diagnostics| diagnostics.value);
        return Err(diagnostics.unwrap_or_else(|| format!("the history was answered {status}")));
    }
    serde_json::from_slice(&bytes).map_err(|_unread| String::from("the history is no JSON"))
}

/// What a search that names nothing answers: the empty `searchset`, or a
/// `404` for a read by id (FHIR R4 `http.html#read`).
fn nothing(mode: Mode) -> Response {
    match mode {
        Mode::Search => fhir_json(StatusCode::OK, &face::searchset(Vec::new(), Vec::new())),
        Mode::Read => outcome(
            StatusCode::NOT_FOUND,
            "not-found",
            "no immunisation the face answers has this id",
        ),
    }
}
