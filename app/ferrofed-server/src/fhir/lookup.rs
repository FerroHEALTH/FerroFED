// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `GET {fhir-base}/Patient?identifier=system|value`: the patient lookup of
//! the FHIR face (Regulation (EU) 2025/327 Annex II 2.1; Xt-EHR D5.1 §3.4.6
//! `api-producer-patient`), and `POST {fhir-base}/Patient/$match`, the
//! demographic identification that ends in it (IHE PDQm ITI-119).
//!
//! The caller is admitted and confined as for a summary, and the identity
//! binding's demographics service is asked for the patient first. The
//! patient is then located over the members as any subject is: localized,
//! checked against the consent pre-filter and resolved at the gateway (§5.2),
//! and no member is asked anything, so no patient identifier travels to a
//! node (§5.4.1, N33). When the patient resolved at a member, the answer is a
//! `searchset` with the one `Patient` the demographics service holds; an
//! identifier no member holds and a patient no member may disclose answer
//! alike, with the empty `searchset` (§11.3). Under `partial`, a member the
//! resolver could not answer for is named in an `outcome` entry (§11.4). A
//! lookup that finds the patient is recorded, naming the members the patient
//! resolved at (Annex II 3.2).

use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Instant;

use axum::body::Bytes;
use axum::response::Response;
use ferrofed_eehrxf::lookup::{self, LookupRequest};
use ferrofed_eehrxf::matching::{self, MatchRequest};
use ferrofed_eehrxf::summary::resources::header_patient;
use ferrofed_identity::role::header::PatientHeader;
use http::{StatusCode, Uri};
use secrecy::ExposeSecret as _;

use super::admission::{Admitted, Asked};
use super::attach;
use super::patient_summary::{Headless, header_of, refused, unheaded_outcome};
use crate::access::NoAccess;
use crate::facade::demographics::{self, Found, Unheaded};
use crate::facade::request::Arrived;
use crate::facade::summary::own::Wanted;
use crate::facade::summary::{self as gathered, Gathered, Scope, Unsummarised};
use crate::federation::Federation;
use crate::fhir_wire::fhir_json;
use crate::ids::FaceId;

/// `GET {fhir-base}/Patient?identifier=system|value`.
pub(super) async fn patients(asked: Asked, uri: Uri) -> Response {
    let read = LookupRequest::from_query(uri.query());
    super::searched(
        (&asked, Instant::now()),
        read,
        UNADMITTED,
        |_| ControlFlow::Continue(()),
        async |read, admitted, arrived| {
            looked_up(
                &asked,
                admitted,
                arrived,
                (read.system(), read.value()),
                Asking::Lookup,
            )
            .await
        },
    )
    .await
}

/// `POST {fhir-base}/Patient/$match` with the PDQm Match Input Parameters:
/// the one person a demographics service is certain the demographics name,
/// looked up as the lookup by identifier looks a patient up.
///
/// The identity binding's demographics service is asked with ITI-119 and
/// `onlyCertainMatches` (§2:3.119.4.1.2), and its master identity is then
/// looked up by identifier. No person, several, one the service is not
/// certain of, one no member holds and one no member may disclose answer
/// alike, with the empty `searchset` (§2:3.119.4.1.3 Cases 4, 5 and 7,
/// Federation Tier §11.3). A caller confined to one patient names it by its
/// identifier, so the identification is refused to it before the service is
/// asked.
pub(super) async fn matched(asked: Asked, body: Bytes) -> Response {
    if !super::fhir_json_body(&asked.headers) {
        return super::outcome(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "not-supported",
            "a Parameters body is sent as application/fhir+json",
        );
    }
    let read = MatchRequest::from_body(&body);
    super::searched(
        (&asked, Instant::now()),
        read,
        UNADMITTED,
        |_| ControlFlow::Continue(()),
        async |read, admitted, arrived| {
            let federation = &admitted.federation;
            // NOTE: no specification governs this: our own design; a grant confined to one
            // patient names it by its identifier, so its demographics would only probe others'.
            if arrived.conveyance.confinement().is_some() {
                return refused_to_confined();
            }
            let deadline = arrived
                .started
                .checked_add(federation.budget().overall())
                .unwrap_or(arrived.started);
            match demographics::find(federation, (read.person(), arrived.on_behalf), deadline)
                .await
            {
                Found::Person(master, score) => {
                    let value = master.withheld();
                    let patient = (master.namespace().as_str(), value.expose_secret());
                    looked_up(&asked, admitted, arrived, patient, Asking::Match(score)).await
                }
                // NOTE: ITI-119 §2:3.119.4.1.3 Cases 4, 5 and 7: no person, several and one not
                // certain answer the zero result set, as an unknown patient answers (§11.3).
                Found::NoOne => empty(),
                Found::Refused(reason) => {
                    let mut response = super::outcome(
                        StatusCode::BAD_REQUEST,
                        "invalid",
                        &format!("the demographics cannot be asked: {reason}"),
                    );
                    response.extensions_mut().insert(NoAccess);
                    response
                }
                Found::NoBinding => {
                    let mut response = super::outcome(
                        StatusCode::NOT_IMPLEMENTED,
                        "not-supported",
                        "this deployment's demographics service finds no person by demographics: Patient/$match needs [pdqm] transaction = \"iti-119\"",
                    );
                    response.extensions_mut().insert(NoAccess);
                    response
                }
                Found::Unavailable { failure, timed_out } => unfound(Headless::Unheaded(
                    Unheaded::Unavailable { failure, timed_out },
                )),
            }
        },
    )
    .await
}

/// The `403` a caller confined to one patient is answered the demographic
/// identification with.
fn refused_to_confined() -> Response {
    let mut response = super::outcome(
        StatusCode::FORBIDDEN,
        "forbidden",
        "a caller confined to one patient names it by its identifier; Patient/$match is not served to it",
    );
    response.extensions_mut().insert(NoAccess);
    response
}

/// What a lookup answers for.
#[derive(Debug, Clone, Copy)]
enum Asking {
    /// The lookup by identifier.
    Lookup,
    /// The demographic identification, with the demographics service's
    /// score of its match when it gave one.
    Match(Option<f64>),
}

/// The lookup of the patient `system`|`value`, for a lookup by identifier
/// or for the one person a demographic identification found, as `asking`
/// says.
async fn looked_up(
    asked: &Asked,
    admitted: &Admitted<'_>,
    arrived: Arrived<'_>,
    patient: (&str, &str),
    asking: Asking,
) -> Response {
    let federation = &admitted.federation;
    let (request_id, outbound, logged) = (admitted.request_id, admitted.outbound, &admitted.logged);
    let header = match header_of(federation, &arrived, patient, (request_id, logged)).await {
        Ok(header) => header,
        // NOTE: Xt-EHR D5.1 §3.4.6 asks for a lookup that identifies the patient, which a
        // Patient with no name still does; only a summary needs the name its profile requires.
        Err(Headless::Unheaded(Unheaded::Unnamed(header))) => *header,
        Err(headless) => return unfound(headless),
    };
    match gathered::gather(
        Arc::clone(federation),
        arrived,
        patient,
        (Scope::Lookup, Wanted::default()),
    )
    .await
    {
        Ok(gathered) => {
            // NOTE: §11.3: the patient is a match only where it resolved at a member, so
            // only then is its id recorded.
            let id = if gathered.resolved.is_empty() {
                None
            } else {
                let kept = asked.state.store().map(AsRef::as_ref);
                Some(super::face_id::recorded(kept, admitted.fhir, patient, logged).await)
            };
            found(
                federation,
                &gathered,
                (patient, &header),
                (id, &admitted.fhir.absolute, asking),
            )
        }
        // NOTE: FHIR R4 search, Federation Tier §11.3, Regulation (EU) 2025/327 Art 8: a patient
        // no member holds matches nothing, and one no member may disclose answers alike.
        Err(unsummarised) if unsummarised.reaches_no_member() => empty(),
        Err(Unsummarised::NotFound(gathered)) => {
            let mut response =
                fhir_json(StatusCode::OK, &lookup::searchset(Vec::new(), Vec::new()));
            let accessed = gathered.and_then(|gathered| {
                gathered::access::accessed(federation, &gathered, patient, (Scope::Lookup, None))
            });
            attach(&mut response, accessed);
            response
        }
        Err(unsummarised) => refused(
            federation,
            (unsummarised, Scope::Lookup),
            patient,
            (request_id, outbound),
        ),
    }
}

/// The text of the `OperationOutcome` a caller the gate did not admit to the
/// lookup is answered `403` with.
const UNADMITTED: &str = "the caller was not admitted to read the patient's EHRs";

/// The empty `searchset`, with the statement that no member was sent
/// anything.
fn empty() -> Response {
    let mut response = fhir_json(StatusCode::OK, &lookup::searchset(Vec::new(), Vec::new()));
    response.extensions_mut().insert(NoAccess);
    response
}

/// The answer to a lookup whose patient the identity binding gave no
/// header for, `headless`.
fn unfound(headless: Headless) -> Response {
    let mut response = match headless {
        Headless::Refused(refused) => *refused,
        // NOTE: Federation Tier §11.3; a patient the binding does not know answers as one no
        // member holds, the empty searchset.
        Headless::Unheaded(Unheaded::NoMatch) => return empty(),
        // The lookup answers a patient with no name before it gets here, so the summary's
        // refusal of one is never the lookup's answer.
        Headless::Unheaded(unheaded) => unheaded_outcome(unheaded, "Patient"),
    };
    response.extensions_mut().insert(NoAccess);
    response
}

/// The `searchset` `gathered` gives for the patient `system`|`value` the
/// identity binding describes in `header`: the `Patient` when the patient
/// resolved at a member, and an `outcome` entry for each member the resolver
/// could not answer for, with the access it records.
#[expect(
    clippy::disallowed_methods,
    reason = "a random version 4 UUID here is non-key randomness"
)]
fn found(
    federation: &Federation,
    gathered: &Gathered,
    ((system, value), header): ((&str, &str), &PatientHeader),
    (id, absolute, asking): (Option<FaceId>, &str, Asking),
) -> Response {
    let minted = || uuid::Uuid::new_v4().to_string();
    let mut matches = Vec::new();
    if let Some(id) = id {
        matches.push((
            format!("{absolute}/Patient/{}", id.as_str()),
            header_patient(id.as_str(), (system, value), header),
        ));
    }
    // NOTE: Federation Tier §11.3, §11.4: under best-effort, a member the resolver could not
    // answer for is named, so the lookup never reads as complete.
    let outcomes = gathered
        .unresolved
        .iter()
        .map(|endpoint| {
            (
                format!("urn:uuid:{}", minted()),
                lookup::unresolved(endpoint.as_str()),
            )
        })
        .collect();
    let bundle = match asking {
        Asking::Lookup => lookup::searchset(matches, outcomes),
        Asking::Match(score) => matching::certain(matches, outcomes, score),
    };
    let mut response = fhir_json(StatusCode::OK, &bundle);
    attach(
        &mut response,
        gathered::access::accessed(federation, gathered, (system, value), (Scope::Lookup, None)),
    );
    response
}
