// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET {fhir-base}/DocumentReference`: the document list of the FHIR face
//! (Regulation (EU) 2025/327 Annex II 2.1).
//!
//! The patient is resolved as for a summary, and every member that serves
//! the patient summary itself is asked for it at its own endpoint, by its
//! own `ehr_id` alone (§5.4.1, N33), with the summary's budget, onward
//! credential and caller token; no section query is run, since the summary
//! the gateway writes is listed and never written here. The answer is a
//! `searchset` with the gateway's summary, retrievable through
//! `Patient/$summary`, and each member's document at `Binary/{token}`, a URL
//! the gateway signs for the caller ([`super::binary`]). A
//! member that does not answer, or answers with no FHIR document `Bundle`
//! whose identifier has a system and a value and whose timestamp is an
//! instant (FHIR R4 `bdl-9`, `bdl-10`), is a member
//! in `node-error` (§11.1): it fails the list under all-or-nothing, and
//! under `partial` is named in an `outcome` entry (§11.3, §11.4). Laboratory
//! discharge and imaging reports and the vaccination history are listed when
//! the gateway maps them ([`super::written`]),
//! and laboratory, discharge and imaging reports when a member serves them
//! itself ([`super::own`]).

use std::collections::BTreeSet;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Instant;

use aws_lc_rs::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use axum::extract::Path;
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ehds_logging::category::Category;
use ferrofed_eehrxf::list::{
    self, Fetched, IMAGING_STUDY, ListRefusal, ListRequest, Listing, Match, Subject,
};
use ferrofed_eehrxf::report::Written;
use ferrofed_engine::outbound_id::OutboundId;
use ferrofed_engine::single_node::forward::Forwarded;
use ferrofed_engine::single_node::native as engine;
use http::{StatusCode, Uri, header};
use openehr_federation::status::EndpointStatus;

use super::admission::Asked;
use super::face_id::Unresolved;
use super::patient_summary::refused;
use super::trc::Service;
use super::{UNADMITTED, attach, outcome};
use crate::access::NoAccess;
use crate::auth::caller::Caller;
use crate::config::fhir::FhirSettings;
use crate::facade::native::{Answer, Native};
use crate::facade::request::Arrived;
use crate::facade::summary::own::Wanted;
use crate::facade::summary::{self as gathered, Gathered, Scope, Unsummarised};
use crate::federation::Federation;
use crate::fhir_wire::fhir_json;
use crate::ids::FaceId;

/// The holder the summary written on request is named under, beside the
/// patient's id, when its id is derived.
const SUMMARY_HOLDER: &str = "summary written on request";

/// The media type of a member's document that names none (RFC 9110 §8.3).
const OCTET_STREAM: &str = "application/octet-stream";

/// `GET {fhir-base}/DocumentReference?patient.identifier=system|value`.
pub(super) async fn documents(asked: Asked, uri: Uri) -> Response {
    answered(asked, ListRequest::from_query(uri.query()), Mode::Search).await
}

/// `GET {fhir-base}/DocumentReference/{id}`: the entry the list names by
/// `id`, found by the list of the patient the id stands for.
pub(super) async fn document(asked: Asked, Path(id): Path<String>) -> Response {
    answered(asked, ListRequest::read(&id), Mode::Read).await
}

/// The answer to the document list `read` in the mode `mode`.
async fn answered(asked: Asked, read: Result<ListRequest, ListRefusal>, mode: Mode) -> Response {
    let lists = Lists::declared(&asked);
    super::searched(
        (&asked, Instant::now()),
        read,
        UNADMITTED,
        |read| {
            // NOTE: FHIR R4 search; a `type` that admits no document type the face lists matches
            // nothing, so the empty set is answered and nothing is resolved or sent.
            if read.admits_summaries() || lists.wanted(read).any() {
                ControlFlow::Continue(())
            } else {
                let mut response = nothing(mode);
                response.extensions_mut().insert(NoAccess);
                ControlFlow::Break(response)
            }
        },
        async |read, admitted, arrived| {
            let federation = &admitted.federation;
            let store = asked.state.store().map(AsRef::as_ref);
            let service = if read.admits_summaries() {
                Service::PatientSummary
            } else {
                Service::OriginalDocument
            };
            let (system, value) = match patient_of(
                store,
                (admitted, &arrived),
                (read.subject(), mode),
                service,
            )
            .await
            {
                Ok(named) => named,
                Err(answer) => return answer,
            };
            let patient = (system.as_str(), value.as_str());
            let wanted = lists.wanted(read);
            match gathered::gather(
                Arc::clone(federation),
                arrived,
                patient,
                (Scope::List, wanted),
            )
            .await
            {
                Ok(gathered) => {
                    found(store, (admitted, arrived), (&gathered, read, mode), patient).await
                }
                Err(unsummarised) => ungathered(
                    federation,
                    unsummarised,
                    (patient, Scope::List),
                    (|| nothing(mode), (admitted.request_id, admitted.outbound)),
                ),
            }
        },
    )
    .await
}

/// The patient `subject` names, resolved as [`named`] resolves it and held
/// to the caller's TRC for `service`, or the answer that says why not.
pub(in crate::fhir) async fn patient_of(
    store: Option<&crate::store::Store>,
    (admitted, arrived): (&super::admission::Admitted<'_>, &Arrived<'_>),
    (subject, mode): (&Subject, Mode),
    service: Service,
) -> Result<(String, String), Response> {
    let (system, value) = named(store, admitted.fhir, (subject, mode)).await?;
    super::trc::named(admitted, arrived, (&system, &value), service)?;
    Ok((system, value))
}

/// The answer of a search over the patient's documents when the members
/// gave nothing to list, `unsummarised`: `empty`, recorded when a member
/// was reached, or the refusal that says why.
pub(in crate::fhir) fn ungathered(
    federation: &Federation,
    unsummarised: Unsummarised,
    (patient, scope): ((&str, &str), Scope),
    (empty, (request_id, outbound)): (impl Fn() -> Response, (&str, OutboundId)),
) -> Response {
    match unsummarised {
        // NOTE: FHIR R4 search, Federation Tier §11.3: a patient no member holds matches nothing,
        // and answers as one no member may disclose does.
        unsummarised if unsummarised.reaches_no_member() => {
            let mut response = empty();
            response.extensions_mut().insert(NoAccess);
            response
        }
        Unsummarised::NotFound(gathered) => {
            let mut response = empty();
            let accessed = gathered.and_then(|gathered| {
                gathered::access::accessed(federation, &gathered, patient, (scope, None))
            });
            attach(&mut response, accessed);
            response
        }
        unsummarised => refused(
            federation,
            (unsummarised, scope),
            patient,
            (request_id, outbound),
        ),
    }
}

/// The documents the list names beside the summaries, as the deployment
/// declares them.
#[derive(Debug, Clone)]
pub(in crate::fhir) struct Lists {
    /// Whether it lists laboratory reports.
    laboratory: bool,
    /// Whether it lists discharge reports.
    discharge: bool,
    /// Whether it lists imaging documents.
    imaging: bool,
    /// The categories the gateway writes from the members' compositions.
    written: BTreeSet<Written>,
}

impl Lists {
    /// The documents the deployment `asked` runs under lists.
    pub(in crate::fhir) fn declared(asked: &Asked) -> Self {
        let fhir = asked.state.fhir();
        // NOTE: no specification governs this: our own design; a member declared native for the
        // category serves its reports itself, with or without the gateway's own mapping.
        let serves = |category: Category| {
            asked.state.federation().is_some_and(|federation| {
                federation
                    .snapshot()
                    .native_endpoints()
                    .any(|native| native.serves(category.code()))
            })
        };
        let written: BTreeSet<Written> = Written::ALL
            .into_iter()
            .filter(|written| fhir.is_some_and(|fhir| fhir.writes(*written).is_some()))
            .collect();
        Self {
            laboratory: written.contains(&Written::Laboratory)
                || serves(Category::MedicalTestResult),
            discharge: written.contains(&Written::Discharge) || serves(Category::DischargeReport),
            imaging: written.contains(&Written::Imaging) || serves(Category::MedicalImaging),
            written,
        }
    }

    /// The documents the search `read` asks the members for beside the
    /// summaries: of each kind the list names, the types it admits.
    pub(in crate::fhir) fn wanted(&self, read: &ListRequest) -> Wanted {
        let types = |listed: bool, codes: &[&'static str]| {
            if listed { codes.to_vec() } else { Vec::new() }
        };
        let laboratory = self.laboratory && read.admits_laboratory();
        // NOTE: MyHealth@EU NCPeH API 10.0.0-ci DocumentReference-minimal binds type to
        // eHDSIDocumentTypes (required), so each written report is listed under its one code.
        let admits = |written: Written| match written {
            Written::Laboratory => laboratory,
            Written::Discharge => read.admits_hospital_discharge(),
            Written::Imaging => read.imaging().contains(&IMAGING_STUDY),
            Written::Vaccination => read.admits_vaccination(),
        };
        Wanted {
            laboratory,
            discharge: types(self.discharge, read.discharge()),
            imaging: types(self.imaging, read.imaging()),
            written: self
                .written
                .iter()
                .copied()
                .filter(|written| admits(*written))
                .collect(),
            narrowing: read.narrowing().to_vec(),
        }
    }
}

/// The list `gathered` gives for `patient` on the request `admitted` that
/// `arrived`, the patient's id recorded in `store` first, since the list
/// names it.
pub(in crate::fhir) async fn found(
    store: Option<&crate::store::Store>,
    (admitted, arrived): (&super::admission::Admitted<'_>, Arrived<'_>),
    (gathered, read, mode): (&Gathered, &ListRequest, Mode),
    (system, value): (&str, &str),
) -> Response {
    let subject = super::written::subject(admitted, &arrived, gathered, (system, value)).await;
    let id = admitted.fhir.ids.patient((system, value));
    let date = jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let listing = Listing {
        system,
        value,
        patient: id.as_str(),
        date: &date,
    };
    let (response, mut ids) = listed(
        &admitted.federation,
        (admitted.fhir, admitted.caller),
        (gathered, read, mode),
        (listing, subject.as_ref()),
        &admitted.logged,
    );
    ids.push(id);
    super::face_id::record(store, admitted.fhir, (system, value), ids, &admitted.logged).await;
    response
}

/// What a list that names nothing answers: the empty `searchset`, or a
/// `404` for a read by id (FHIR R4 `http.html#read`).
fn nothing(mode: Mode) -> Response {
    match mode {
        Mode::Search => fhir_json(StatusCode::OK, &list::searchset(Vec::new(), Vec::new())),
        Mode::Read => outcome(
            StatusCode::NOT_FOUND,
            "not-found",
            "no document the face lists has this id",
        ),
    }
}

/// What a list answers: the `searchset` of a search, or the one entry a
/// read by id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::fhir) enum Mode {
    /// `GET {fhir-base}/DocumentReference?...`.
    Search,
    /// `GET {fhir-base}/DocumentReference/{id}`.
    Read,
}

/// The answer `gathered` gives for the patient of `listing` on the face
/// `fhir` in the mode `mode`, with the access it records, and the id of
/// every document it names; `subject` says whether the patient can be a
/// vaccination history's subject, when the list names one.
fn listed(
    federation: &Federation,
    (fhir, caller): (&FhirSettings, &Caller),
    (gathered, read, mode): (&Gathered, &ListRequest, Mode),
    (listing, subject): (Listing<'_>, Option<&Result<(), String>>),
    logged: &str,
) -> (Response, Vec<FaceId>) {
    let (system, value) = (listing.system, listing.value);
    let (matches, outcomes) = match entries(
        federation,
        (fhir, caller),
        (gathered, read),
        (listing, subject),
        logged,
    ) {
        Ok(entries) => entries,
        Err(response) => return (response, Vec::new()),
    };
    let Ok(matches) = selected(matches, read).inspect_err(|error| {
        tracing::error!(request_id = logged, %error, "a listed document did not serialise");
    }) else {
        return (
            unlisted(federation, gathered, (system, value), "document"),
            Vec::new(),
        );
    };
    let ids = matches
        .iter()
        .filter_map(|(_, listed)| list::id(listed))
        .filter_map(FaceId::parse)
        .collect();
    let mut response = match (mode, matches.as_slice()) {
        (Mode::Search, _) => fhir_json(StatusCode::OK, &list::searchset(matches, outcomes)),
        (Mode::Read, [(_, listed)]) => match list::json(listed) {
            Ok(document) => fhir_json(StatusCode::OK, &document),
            Err(_) => {
                return (
                    unlisted(federation, gathered, (system, value), "document"),
                    ids,
                );
            }
        },
        // NOTE: FHIR R4 http.html#read: an id that names no document is a 404; one a member that
        // did not answer may hold says so, so the answer never reads as complete (§11.3).
        (Mode::Read, _) => outcome(
            StatusCode::NOT_FOUND,
            "not-found",
            if outcomes.is_empty() {
                "no document the face lists has this id"
            } else {
                "no document the face lists has this id among the members that answered"
            },
        ),
    };
    attach(
        &mut response,
        gathered::access::accessed(
            federation,
            gathered,
            (system, value),
            (Scope::List, Some(&BTreeSet::new())),
        ),
    );
    (response, ids)
}

/// The matches and the outcomes `gathered` gives for the patient of
/// `listing`: the summary its operator has the gateway write when the
/// patient resolved at a member, each member's own document at a URL signed
/// for `caller`, the written and the members' own reports, and an `outcome`
/// entry for each member that did not answer and each vaccination history
/// `subject` or its record makes unavailable.
///
/// # Errors
///
/// The `500` of a document that could not be named by a signed URL.
#[expect(
    clippy::disallowed_methods,
    reason = "a random version 4 UUID here is non-key randomness"
)]
fn entries(
    federation: &Federation,
    (fhir, caller): (&FhirSettings, &Caller),
    (gathered, read): (&Gathered, &ListRequest),
    (listing, subject): (Listing<'_>, Option<&Result<(), String>>),
    logged: &str,
) -> Result<super::written::Listed, Response> {
    let (system, value) = (listing.system, listing.value);
    let minted = || format!("urn:uuid:{}", uuid::Uuid::new_v4());
    let located = |id: &FaceId| format!("{}/DocumentReference/{}", fhir.absolute, id.as_str());
    // NOTE: §7.1, §11.3: the gateway writes a summary only from a member the patient resolved
    // at, so a list naming every member unresolved lists none.
    let mut matches = Vec::new();
    if read.admits_summaries() && !gathered.resolved.is_empty() {
        let id = fhir.ids.document((SUMMARY_HOLDER, listing.patient));
        // NOTE: IHE ITI TF-1 §18.3.3.1: an On-Demand Document Entry keeps its uniqueId, and each
        // document written from it on retrieve takes a new one, as `Patient/$summary` does.
        matches.push((
            located(&id),
            Match::Written(Box::new(list::on_demand(
                (id.as_str(), &id.urn()),
                listing,
                &fhir.operator,
            ))),
        ));
    }
    let mut outcomes = Vec::new();
    let natives = gathered.natives.iter().filter(|_| read.admits_summaries());
    for native in natives {
        let endpoint = native.chosen.native.as_str();
        match &native.answer {
            Answer::Document(document) => {
                let forwarded = document.forwarded();
                let read = (
                    document.timestamp().to_owned(),
                    document.profile().map(str::to_owned),
                );
                let fetched = match fetched((fhir, caller), native, (forwarded, read)) {
                    Ok(fetched) => fetched,
                    Err(unnamed) => {
                        tracing::error!(
                            request_id = logged,
                            endpoint,
                            error = %crate::chain(&unnamed),
                            "a member's document could not be named by a signed URL"
                        );
                        return Err(unlisted(federation, gathered, (system, value), "document"));
                    }
                };
                let custodian = gathered::organisation(federation.snapshot(), &native.chosen.node);
                let (held_system, held_value) = document.identifier();
                let id = fhir
                    .ids
                    .document((endpoint, &format!("{held_system}|{held_value}")));
                matches.push((
                    located(&id),
                    Match::Written(Box::new(list::native(
                        (id.as_str(), document.identifier()),
                        listing,
                        &custodian,
                        fetched,
                    ))),
                ));
            }
            Answer::Unread(engine::Answer::Absent) => {}
            Answer::Unusable { .. } => outcomes.push((minted(), list::unusable(endpoint))),
            silent @ Answer::Unread(_) => {
                outcomes.push((minted(), list::silent(endpoint, silent.status().as_str())));
            }
        }
    }
    let (reports, silent) =
        match super::written::listed(federation, (fhir, caller), gathered, (listing, subject)) {
            Ok(listed) => listed,
            Err(unsigned) => {
                tracing::error!(
                    request_id = logged,
                    error = %crate::chain(&unsigned),
                    "a written report could not be named by a signed URL"
                );
                return Err(unlisted(federation, gathered, (system, value), "report"));
            }
        };
    matches.extend(reports);
    outcomes.extend(silent);
    let (own, silent) = match super::own::listed(federation, (fhir, caller), gathered) {
        Ok(listed) => listed,
        Err(unnamed) => {
            tracing::error!(
                request_id = logged,
                error = %crate::chain(&unnamed),
                "a member's own report could not be named by a signed URL"
            );
            return Err(unlisted(federation, gathered, (system, value), "report"));
        }
    };
    matches.extend(own);
    outcomes.extend(silent);
    // NOTE: Federation Tier §11.3, §11.4: under best-effort, a member the resolver could not
    // answer for is named as a silent one, so the list never reads as complete.
    for endpoint in &gathered.unresolved {
        outcomes.push((
            minted(),
            list::silent(endpoint.as_str(), EndpointStatus::NotResolved.as_str()),
        ));
    }
    outcomes.extend(super::written::several(gathered));
    outcomes.extend(excluded(gathered));
    Ok((matches, outcomes))
}

/// An `outcome` entry for each member the consent pre-filter excluded, which
/// `gathered` holds only where the deployment discloses it (N27a).
pub(in crate::fhir) fn excluded(gathered: &Gathered) -> super::written::Outcomes {
    let status = EndpointStatus::ConsentDenied.as_str();
    gathered
        .excluded
        .iter()
        .map(|endpoint| {
            (
                super::written::minted_urn(),
                list::silent(endpoint.as_str(), status),
            )
        })
        .collect()
}

/// The patient `subject` names: its identifier as sent, or the identifier
/// the store holds for the patient id a `patient` reference names.
///
/// # Errors
///
/// The answer when no patient is resolved: the empty `searchset` with an
/// `outcome` entry saying the id is unknown or has expired (FHIR R4 search
/// §3.1.1.7), a `400` when the gateway has no store, and a `500` when the
/// store does not answer or its record does not open.
#[expect(
    clippy::disallowed_methods,
    reason = "a random version 4 UUID here is non-key randomness"
)]
pub(in crate::fhir) async fn named(
    store: Option<&crate::store::Store>,
    fhir: &FhirSettings,
    (subject, mode): (&Subject, Mode),
) -> Result<(String, String), Response> {
    let absolute = format!("{}/Patient/", fhir.absolute);
    let id = match subject {
        Subject::Identifier { system, value } => return Ok((system.clone(), value.clone())),
        // NOTE: FHIR R4 search §3.1.1.4.11: a reference is `[id]`, `Patient/[id]` or the absolute
        // URL; an id of another server's or of another form names no patient the face answered.
        Subject::Patient(reference) => reference
            .strip_prefix(&absolute)
            .or_else(|| reference.strip_prefix("Patient/"))
            .unwrap_or(reference),
        Subject::Document(id) => id,
    };
    let resolved = match FaceId::parse(id) {
        Some(id) => super::face_id::resolved(store, fhir, &id).await,
        None => Ok(None),
    };
    match resolved {
        Ok(Some(patient)) => Ok(patient),
        Ok(None) => {
            let unknown = list::unknown_id();
            let mut response = match mode {
                Mode::Search => {
                    let entry = (format!("urn:uuid:{}", uuid::Uuid::new_v4()), unknown);
                    fhir_json(StatusCode::OK, &list::searchset(Vec::new(), vec![entry]))
                }
                // NOTE: FHIR R4 http.html#read: an id the gateway holds no record of is a 404.
                Mode::Read => fhir_json(StatusCode::NOT_FOUND, &unknown),
            };
            response.extensions_mut().insert(NoAccess);
            Err(response)
        }
        Err(Unresolved::NoStore) => {
            let mut response = outcome(
                StatusCode::BAD_REQUEST,
                "not-supported",
                &Unresolved::NoStore.to_string(),
            );
            response.extensions_mut().insert(NoAccess);
            Err(response)
        }
        Err(failure) => {
            tracing::error!(error = %crate::chain(&failure), "a patient id could not be resolved");
            let mut response = outcome(
                StatusCode::INTERNAL_SERVER_ERROR,
                "exception",
                "the patient id could not be resolved",
            );
            response.extensions_mut().insert(NoAccess);
            Err(response)
        }
    }
}

/// The `matches` every search parameter of `read` selects.
// NOTE: MyHealth@EU NCPeH API 10.0.0-ci; the gateway evaluates every DocumentReference search
// parameter on each entry it lists, whichever node holds the document (#1950).
fn selected(
    matches: Vec<(String, Match)>,
    read: &ListRequest,
) -> Result<Vec<(String, Match)>, serde_json::Error> {
    let now = jiff::Timestamp::now();
    let mut selected = Vec::with_capacity(matches.len());
    for (url, listed) in matches {
        if read.selects(&list::json(&listed)?, now) {
            selected.push((url, listed));
        }
    }
    Ok(selected)
}

/// The `500` of a list that could not name a member's `what` by a signed URL,
/// with the access it records for the patient `system`|`value`.
fn unlisted(
    federation: &Federation,
    gathered: &Gathered,
    (system, value): (&str, &str),
    what: &str,
) -> Response {
    let mut response = outcome(
        StatusCode::INTERNAL_SERVER_ERROR,
        "exception",
        &format!("a member's {what} could not be listed"),
    );
    let accessed =
        gathered::access::accessed(federation, gathered, (system, value), (Scope::List, None));
    attach(&mut response, accessed);
    response
}

/// The document `forwarded` carries, as `native`'s entry names it: its
/// media type, the URL signed for `caller` it is read at, the SHA-1 digest
/// of its bytes in base64, their number, its `creation` and the `profile`
/// it claims, or `None` when they are too many for an `unsignedInt` or the
/// URL cannot be signed.
fn fetched(
    (fhir, caller): (&FhirSettings, &Caller),
    native: &Native,
    (forwarded, (creation, profile)): (&Forwarded, (String, Option<String>)),
) -> Result<Fetched, Unnamed> {
    let bytes = forwarded.body();
    let size = u32::try_from(bytes.len()).map_err(Unnamed::Size)?;
    let token = super::binary::mint(fhir, caller, &native.chosen).map_err(Unnamed::Unsigned)?;
    // NOTE: RFC 9110 §8.3; a member that names no media type is read as sending octets.
    let content_type = forwarded
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or(OCTET_STREAM)
        .to_owned();
    // NOTE: FHIR R4 Attachment `hash`: the base64 of the SHA-1 of the data.
    let hash = digest(&SHA1_FOR_LEGACY_USE_ONLY, bytes);
    Ok(Fetched {
        content_type,
        url: format!("Binary/{token}"),
        hash: STANDARD.encode(hash.as_ref()),
        size,
        creation,
        profile,
    })
}

/// Why a member's document cannot be named in the list, which fails the
/// list with a `500`; no specification governs this: our own design.
#[derive(Debug, thiserror::Error)]
pub(super) enum Unnamed {
    /// The document has more bytes than an `unsignedInt` counts (FHIR R4
    /// `Attachment.size`).
    #[error("the document has more bytes than Attachment.size can count")]
    Size(#[source] std::num::TryFromIntError),
    /// The URL that names it could not be signed.
    #[error("the URL that names the document could not be signed")]
    Unsigned(#[source] ferrohealth_smart::jws::JwsError),
}
