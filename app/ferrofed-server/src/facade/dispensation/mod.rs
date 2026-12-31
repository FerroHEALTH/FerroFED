// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A dispensation received on the FHIR face, written to the one member that
//! owns the prescription it names (Regulation (EU) 2025/327 Art 14(1)(c);
//! Federation Tier §2.3, §12.4, N23).
//!
//! The patient is resolved from every identifier of the dispensation's
//! `subject` in a namespace `fhir.receive_namespaces` names, as the face
//! resolves any patient ([`super::located`]), and every identifier must name
//! the same `{node, ehr_id}` set. Every member the deployment declares for
//! prescriptions that holds the patient is then asked for the patient's
//! prescriptions at its own endpoint, by its own `ehr_id` alone (§5.4.1,
//! N33), and the prescriptions the dispensation names are found among the
//! answers at the gateway ([`lookup`]), so no prescription identifier reaches
//! a member. Every such member must answer, since a silent one could be the
//! owner. The dispensation is then created at the owner's own endpoint, once
//! ([`ferrofed_engine::single_node::native_create`]), its body as the client
//! sent it but for the codings a translation into the owner's own code
//! systems adds, when `[[fhir.serve]]` names any (`back_translated`). Before
//! that, the owner is asked for the patient's dispensations of the received
//! one's business identifier, and a dispensation it already holds is refused
//! `409` with nothing written ([`duplicate`]). The member decides whether its state still admits the
//! dispensation; the gateway holds no lock and never sends a write again.
//!
//! An `openEHR-federation-endpoint` header is a check only: one that names an
//! endpoint of another member than the owner refuses the dispensation. The
//! derivation of the owner, the answers of no owner and of two, and the check
//! are our own design: no specification governs a new object written at the
//! owner of the object it names (§12.4, N23 name an explicitly chosen node).

mod answer;
mod duplicate;
mod lookup;
mod mapped;
pub(crate) mod withdrawal;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Instant;

use axum::response::Response;
use eehrxf::category::Category;
use ferrofed_eehrxf::back_translation::{self, Untranslated};
use ferrofed_eehrxf::dispensations::{RESOURCE, Received};
use ferrofed_engine::dispatch::DispatchOptions;
use ferrofed_engine::hygiene::Withheld;
use ferrofed_engine::single_node::native_create::{CreateAsked, UpdateAsked};
use ferrofed_registry::id::{EhrId, EndpointId, NodeId};
use ferrofed_registry::snapshot::RegistrySnapshot;
use http::StatusCode;
use openehr_federation::status::EndpointStatus;

use crate::config::fhir::FhirSettings;
use crate::error::Code;
use crate::facade::answer::Failure;
use crate::facade::confined;
use crate::facade::located::{Located, located, unlocalized};
use crate::facade::native::{self, Chosen};
use crate::facade::prescriptions;
use crate::facade::request::Arrived;
use crate::facade::summary::Unsummarised;
use crate::federation::Federation;
use crate::metrics::dispensations::Outcome;
use crate::security::logged;

use answer::{Lookup, refused, refused_after};
use lookup::Owned;

/// The face's id of a dispensation the owner created, which the answer
/// carries as an extension so the FHIR face can record who dispensed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dispensed(pub(crate) String);

/// The operation an access record names for a received dispensation: the
/// FHIR R4 `create` interaction on `MedicationDispense`.
pub(crate) const OPERATION: &str = "create MedicationDispense";

/// The text a dispensation whose patient identifiers name different
/// patients is refused with.
const DISAGREE: &str =
    "the identifiers of the dispensation's subject do not name one patient at every member";

/// The one text every dispensation with no owner is answered with, whether
/// no member holds its patient, none may say so, or none holds the
/// prescription (RFC 9110 §15.5.5; Federation Tier §11.3).
pub(crate) const UNOWNED: &str =
    "no member holds the prescription this dispensation names for its patient";

/// The refusal of a dispensation while a member of `prescribing`, which could
/// hold its prescription, is one the patient `located` is unresolved at.
fn unresolved(
    snapshot: &RegistrySnapshot,
    located: &Located,
    prescribing: &BTreeSet<String>,
) -> Option<Response> {
    let unresolved: Vec<&EndpointId> = located
        .targets
        .unresolved
        .iter()
        .filter(|endpoint| {
            snapshot
                .endpoint(endpoint)
                .is_some_and(|held| prescribing.contains(held.node().as_str()))
        })
        .collect();
    if unresolved.is_empty() {
        return None;
    }
    Outcome::Silent.record();
    let named: Vec<&str> = unresolved
        .iter()
        .map(|endpoint| endpoint.as_str())
        .collect();
    if let Some(member) = unresolved
        .iter()
        .find(|endpoint| located.targets.former.contains(endpoint))
    {
        return Some(refused(
            StatusCode::FAILED_DEPENDENCY,
            "processing",
            &format!(
                "the dispensation was not written: the patient index names a former record of the patient at {}, one no longer in use, and that member could hold the prescription",
                member.as_str()
            ),
        ));
    }
    Some(refused(
        StatusCode::SERVICE_UNAVAILABLE,
        "transient",
        &format!(
            "the dispensation was not written: the patient could not be resolved at {}, which could hold the prescription (§11.3)",
            named.join(", ")
        ),
    ))
}

/// Writes the dispensation `received`, whose text is `body`, as `arrived`
/// asks on the face `fhir`, checking the owner against the endpoints
/// `targeted` names when the request names any.
pub(crate) async fn dispense(
    federation: &Arc<Federation>,
    fhir: &FhirSettings,
    arrived: &Arrived<'_>,
    (received, body): (&Received, &[u8]),
    targeted: &BTreeSet<EndpointId>,
) -> Response {
    let logged = arrived.outbound.to_string();
    let named: Vec<(&str, &str)> = received
        .patient
        .iter()
        .filter(|(system, _)| {
            fhir.receive_namespaces
                .iter()
                .any(|namespace| namespace.as_str() == system)
        })
        .map(|(system, value)| (system.as_str(), value.as_str()))
        .collect();
    let Some(&first) = named.first() else {
        return refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "required",
            "the dispensation's subject carries no identifier in a namespace the gateway resolves",
        );
    };
    logged::document_subject_consumed(&logged);
    let none = BTreeSet::new();
    let prescribing = fhir
        .serving
        .members_of(Category::Prescription)
        .unwrap_or(&none);
    let located = match resolved(federation, arrived, &named, prescribing).await {
        Ok(located) => located,
        Err(response) => return response,
    };
    let Some((located, withheld)) = located else {
        return unowned(&logged);
    };
    let snapshot = federation.snapshot();
    if let Some(refusal) = unresolved(snapshot, &located, prescribing) {
        return refusal;
    }
    let chosen: Vec<Chosen> =
        native::chosen_for(snapshot, &located.targets, Category::Prescription.code())
            .into_iter()
            .filter(|member| {
                prescribing.contains(member.node.as_str())
                    && !fhir.mapped.contains_key(member.node.as_str())
            })
            .collect();
    let asked = prescribed(
        (federation, fhir, arrived),
        (&located, first),
        chosen,
        Arc::clone(&withheld),
    );
    let members = match asked.await {
        Ok(members) if members.is_empty() => return unowned(&logged),
        Ok(members) => members,
        Err(prescriptions::Unprescribed::Failure(failure)) => {
            return failure.respond(arrived.request_id, arrived.outbound);
        }
        Err(other) => {
            tracing::error!(request_id = logged, error = %other, "the prescription lookup could not be run");
            return crate::error::fixed(Code::Internal, arrived.request_id);
        }
    };
    let lookup = Lookup {
        patient: first,
        members: &members,
        set_aside: &located.targets.set_aside,
    };
    owned(
        (federation, fhir, arrived),
        (received, body),
        (&lookup, targeted, &located),
        withheld,
    )
    .await
}

/// The patient's prescriptions at every member that may own the
/// dispensation's: those of `chosen` at their own endpoints, and every
/// map-mode member the plan of `located` reaches, the patient named by
/// `patient`, in endpoint order.
async fn prescribed(
    (federation, fhir, arrived): (&Arc<Federation>, &FhirSettings, &Arrived<'_>),
    (located, patient): (&Located, (&str, &str)),
    chosen: Vec<Chosen>,
    withheld: Arc<Withheld>,
) -> Result<Vec<prescriptions::Member>, prescriptions::Unprescribed> {
    let now = jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let (natives, maps) = tokio::join!(
        prescriptions::asked(federation, arrived, chosen, withheld),
        crate::facade::mapped::asked(
            federation,
            arrived,
            located,
            (patient, &now),
            (&fhir.mapped, &fhir.terminology)
        )
    );
    let mut members = natives?;
    members.extend(maps?);
    members.sort_by(|one, other| one.chosen.native.cmp(&other.chosen.native));
    Ok(members)
}

/// Writes the dispensation `received`, whose text is `body`, at the owner
/// `lookup` finds, once every member it asked answered, checking the owner
/// against `targeted`.
async fn owned(
    (federation, fhir, arrived): (&Arc<Federation>, &FhirSettings, &Arrived<'_>),
    (received, body): (&Received, &[u8]),
    (lookup, targeted, located): (&Lookup<'_>, &BTreeSet<EndpointId>, &Located),
    withheld: Arc<Withheld>,
) -> Response {
    let logged = arrived.outbound.to_string();
    let members = lookup.members;
    if let Some(silent) = members
        .iter()
        .find(|member| member.held.status() != EndpointStatus::Active)
    {
        Outcome::Silent.record();
        let status = silent.held.status();
        let (answer, code) = match status {
            EndpointStatus::TimeOut | EndpointStatus::Offline => {
                (StatusCode::GATEWAY_TIMEOUT, "timeout")
            }
            _ => (StatusCode::SERVICE_UNAVAILABLE, "transient"),
        };
        return refused_after(
            federation,
            lookup,
            (answer, code),
            &format!(
                "the dispensation was not written: the prescription lookup had no answer from {} ({}), which could hold the prescription (§11.3)",
                silent.chosen.native,
                status.as_str()
            ),
        );
    }
    let owner = match lookup::owner(&received.named, members, &fhir.absolute) {
        Owned::At(owner) => owner,
        unowned => return answer::unowned(federation, lookup, unowned, &logged),
    };
    let Some(member) = members.get(owner) else {
        return crate::error::fixed(Code::Internal, arrived.request_id);
    };
    if let Some(refusal) = held_to(federation, arrived, (lookup, targeted), &member.chosen) {
        return refusal;
    }
    let translated =
        match back_translated((federation, fhir, arrived), lookup, &member.chosen, body).await {
            Ok(translated) => translated,
            Err(refusal) => return refusal,
        };
    let body = translated.as_deref().map_or(body, str::as_bytes);
    if member.composed.is_some() {
        return mapped::written(
            (federation, fhir, arrived),
            (received, body),
            (lookup, member, located),
            withheld,
        )
        .await;
    }
    let Some(writing) = writing(federation, fhir, &member.chosen) else {
        Outcome::Failed.record();
        return refused_after(
            federation,
            lookup,
            (StatusCode::UNPROCESSABLE_ENTITY, "business-rule"),
            "the member that holds the prescription does not receive dispensations on this deployment",
        );
    };
    let Some((per_node, until)) = duplicate::budgeted(federation, arrived) else {
        return crate::error::fixed(Code::Internal, arrived.request_id);
    };
    let options = DispatchOptions::new(per_node, arrived.conveyance.clone())
        .with_request_id(arrived.outbound)
        .with_withheld(Arc::clone(&withheld));
    let (system, value) = (&received.identifier.0, &received.identifier.1);
    match duplicate::check(federation, &writing, (system, value), (&options, until)).await {
        duplicate::Checked::New => {}
        duplicate::Checked::Held(existing) => {
            Outcome::Failed.record();
            let named = existing.map_or_else(
                || String::from("under the same identifier"),
                |id| format!("as MedicationDispense/{id}"),
            );
            return refused_after(
                federation,
                lookup,
                (StatusCode::CONFLICT, "duplicate"),
                &format!(
                    "the owner already holds this dispensation {named}, so nothing was written; a dispensation sent again after a time-out is refused, never written twice"
                ),
            );
        }
        duplicate::Checked::Untold(status, code, diagnostics) => {
            Outcome::Failed.record();
            return refused_after(federation, lookup, (status, code), &diagnostics);
        }
    }
    let sent = (&writing, Sent::Create(body));
    let created = write(federation, arrived, sent, withheld).await;
    answer::written(
        federation,
        (received, lookup),
        (&writing, &created),
        fhir,
        &logged,
    )
}

/// `body` with its codes translated into the code systems the owner
/// `owner` records, when `fhir` names any, before anything reaches it
/// ([`ferrofed_eehrxf::back_translation`]); `None` when no coding was
/// added, so the body travels as it came.
///
/// # Errors
///
/// The `422` naming the element path and the code systems of a concept no
/// exact translation reaches, and the `502` of a terminology server that
/// refuses or does not answer, each after the lookup `lookup`, with nothing
/// written.
async fn back_translated(
    (federation, fhir, arrived): (&Arc<Federation>, &FhirSettings, &Arrived<'_>),
    lookup: &Lookup<'_>,
    owner: &Chosen,
    body: &[u8],
) -> Result<Option<String>, Response> {
    let Some(systems) = fhir.translating.get(owner.node.as_str()) else {
        return Ok(None);
    };
    let Ok(text) = std::str::from_utf8(body) else {
        return Err(refused_after(
            federation,
            lookup,
            (StatusCode::BAD_REQUEST, "invalid"),
            "the dispensation is no UTF-8 text",
        ));
    };
    let systems: Vec<&str> = systems.iter().map(String::as_str).collect();
    let untranslated = match back_translation::translated(text, &fhir.terminology, &systems).await {
        Ok(translated) => return Ok(translated),
        Err(untranslated) => untranslated,
    };
    Outcome::Failed.record();
    let (status, code) = match &untranslated {
        Untranslated::Unreached { .. } => (StatusCode::UNPROCESSABLE_ENTITY, "code-invalid"),
        // NOTE: no specification governs this: our own design; the terminology server is
        // the gateway's upstream, so its refusal or silence is a 502 naming its status.
        Untranslated::Terminology(_) => (StatusCode::BAD_GATEWAY, "transient"),
        _ => {
            tracing::error!(
                request_id = %arrived.outbound,
                error = %crate::chain(&untranslated),
                "a dispensation's codes could not be translated"
            );
            (StatusCode::UNPROCESSABLE_ENTITY, "processing")
        }
    };
    Err(refused_after(
        federation,
        lookup,
        (status, code),
        &format!(
            "the dispensation was not written: {}",
            crate::chain(&untranslated)
        ),
    ))
}

/// The refusal of a write to the owner `owner` that the targeting headers
/// `targeted` name another member than, or that the caller's grant does not
/// admit, after the lookup `lookup`; `None` when the write may go on.
fn held_to(
    federation: &Federation,
    arrived: &Arrived<'_>,
    (lookup, targeted): (&Lookup<'_>, &BTreeSet<EndpointId>),
    owner: &Chosen,
) -> Option<Response> {
    if let Some(other) = targeted
        .iter()
        .find(|endpoint| !of_node(federation, endpoint, &owner.node))
    {
        Outcome::Failed.record();
        return Some(refused_after(
            federation,
            lookup,
            (StatusCode::BAD_REQUEST, "business-rule"),
            &format!(
                "openEHR-federation-endpoint names {other}, which is no endpoint of the member that owns the prescription, so nothing was written (§8.4)"
            ),
        ));
    }
    if !confined::admits(arrived.conveyance, &owner.via, &owner.ehr_id) {
        Outcome::Failed.record();
        let logged = arrived.outbound.to_string();
        return Some(confined::refused(
            "dispensation",
            arrived.request_id,
            &logged,
        ));
    }
    None
}

/// The records of one patient, each with the member that holds it.
type Pairs = BTreeSet<(NodeId, EhrId)>;

/// The patient the identifiers `named` name, located once by the first and
/// held to name the same `{node, ehr_id}` set among `prescribing` by every
/// other, with every value the outbound gate withholds; `None` when no
/// member holds the patient or none may say so.
async fn resolved(
    federation: &Arc<Federation>,
    arrived: &Arrived<'_>,
    named: &[(&str, &str)],
    prescribing: &BTreeSet<String>,
) -> Result<Option<(Located, Arc<Withheld>)>, Response> {
    let mut first: Option<(Located, Pairs, Withheld)> = None;
    let mut unknown = false;
    for &patient in named {
        let held = match located(federation, arrived, patient).await {
            Ok(held) => Some(held),
            Err(Unsummarised::Failure(Failure::NoDestination)) => None,
            Err(Unsummarised::Failure(failure)) => {
                return Err(failure.respond(arrived.request_id, arrived.outbound));
            }
            Err(Unsummarised::Internal(what)) => {
                tracing::error!(request_id = %arrived.outbound, what, "a dispensation's patient could not be located");
                return Err(crate::error::fixed(Code::Internal, arrived.request_id));
            }
            Err(Unsummarised::Unlocalized(failure)) => {
                return Err(unlocalized(
                    &failure,
                    (arrived.request_id, arrived.outbound),
                ));
            }
            Err(
                Unsummarised::Excluded
                | Unsummarised::NotFound(_)
                | Unsummarised::Incomplete { .. },
            ) => {
                return Err(crate::error::fixed(Code::Internal, arrived.request_id));
            }
        };
        let Some(held) = held else {
            unknown = true;
            continue;
        };
        let pairs: Pairs = held
            .targets
            .resolved
            .iter()
            .filter(|(node, _)| prescribing.contains(node.as_str()))
            .cloned()
            .collect();
        let withheld = held.targets.plan.withheld();
        first = match first {
            None => Some((held, pairs, (*withheld).clone())),
            Some((kept, kept_pairs, kept_withheld)) => {
                if kept_pairs != pairs {
                    return Err(refused(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "business-rule",
                        DISAGREE,
                    ));
                }
                let joined = kept_withheld.joined(&withheld);
                Some((kept, kept_pairs, joined))
            }
        };
    }
    match (first, unknown) {
        (None, _) => Ok(None),
        // NOTE: Regulation (EU) 2025/327 Art 13(3): an identifier no member knows beside one a
        // member does may name another person, so nothing is written.
        (Some(_), true) => Err(refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "business-rule",
            DISAGREE,
        )),
        (Some((located, _, withheld)), false) => Ok(Some((located, Arc::new(withheld)))),
    }
}

/// The answer to a dispensation whose patient no member serving
/// prescriptions holds, or none may say so, counted with no value.
fn unowned(logged: &str) -> Response {
    tracing::info!(
        request_id = logged,
        "a dispensation's patient is held by no member serving prescriptions"
    );
    Outcome::Unowned.record();
    refused(StatusCode::NOT_FOUND, "not-found", UNOWNED)
}

/// The owner `chosen`, as the dispensation reaches it: its own endpoint for
/// dispensations, when the deployment declares it for them and the registry
/// holds one.
fn writing(federation: &Federation, fhir: &FhirSettings, chosen: &Chosen) -> Option<Chosen> {
    let declared = fhir.serving.members_of(Category::Dispensation)?;
    if !declared.contains(chosen.node.as_str()) {
        return None;
    }
    let native = federation
        .snapshot()
        .native_for(&chosen.node, Category::Dispensation.code())?;
    Some(Chosen {
        via: chosen.via.clone(),
        node: chosen.node.clone(),
        native: native.id().clone(),
        ehr_id: chosen.ehr_id.clone(),
    })
}

/// Whether `endpoint` is a Query API or an own endpoint of `node`.
fn of_node(federation: &Federation, endpoint: &EndpointId, node: &NodeId) -> bool {
    let snapshot = federation.snapshot();
    snapshot
        .endpoint(endpoint)
        .map(|held| held.node() == node)
        .or_else(|| {
            snapshot
                .native_endpoint(endpoint)
                .map(|held| held.node() == node)
        })
        .unwrap_or(false)
}

/// What a write sends to a member.
#[derive(Debug, Clone, Copy)]
enum Sent<'a> {
    /// A create of the dispensation, its body as the client sent it.
    Create(&'a [u8]),
    /// An update of the dispensation of the member's own id `id`, its
    /// body as the client sent it with that `id`.
    Update {
        /// The member's own id of the dispensation.
        id: &'a str,
        /// The dispensation.
        body: &'a [u8],
    },
}

/// Writes `sent` at `writing`, once, under the budget of the request
/// `arrived`, refusing to send anything carrying one of `withheld` outside
/// the body.
async fn write(
    federation: &Federation,
    arrived: &Arrived<'_>,
    (writing, sent): (&Chosen, Sent<'_>),
    withheld: Arc<Withheld>,
) -> answer::Written {
    let budget = federation.budget();
    let Some(overall) = arrived.started.checked_add(budget.overall()) else {
        return answer::Written::Unsent;
    };
    let per_node = Instant::now()
        .checked_add(budget.per_node())
        .map_or(overall, |at| at.min(overall));
    let options = DispatchOptions::new(per_node, arrived.conveyance.clone())
        .with_request_id(arrived.outbound)
        .with_withheld(withheld);
    let snapshot = federation.snapshot();
    let (Some(client), Some(native)) = (
        federation.clients().get(&writing.via),
        snapshot.native_endpoint(&writing.native),
    ) else {
        return answer::Written::Unsent;
    };
    let until = tokio::time::Instant::from_std(overall);
    let ehr_id = &writing.ehr_id;
    answer::Written::Sent(match sent {
        Sent::Create(body) => {
            let asked = CreateAsked {
                native,
                ehr_id,
                resource: RESOURCE,
                body,
            };
            client.native_create(asked, &options, until).await
        }
        Sent::Update { id, body } => {
            let asked = UpdateAsked {
                native,
                ehr_id,
                resource: RESOURCE,
                id,
                body,
            };
            client.native_update(asked, &options, until).await
        }
    })
}
