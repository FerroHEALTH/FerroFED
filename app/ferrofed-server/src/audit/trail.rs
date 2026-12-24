// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit trail the operator surface reads back from the Audit Record
//! Repository, and the recorder the operator actions are written through.
//!
//! The repository of `[audit.repository]` is the one record of every access
//! the gateway intermediated and every write action an operator ran; the
//! gateway keeps no copy. A listing searches it with ITI-81 (IHE `RESTful`
//! ATNA §3.81.4.1.2) for the range, by `source.identifier`, the gateway's
//! audit source id, and one record is a FHIR R4 read of its `AuditEvent`.
//! Every record leaves through [`allowed`], an allow-list that copies no
//! entity but the gateway's request id and the members it reached, so the
//! data subject, the query, the data accessed, an `ehr_id` and the identity
//! of the person who asked never reach the answer (§5.4.1, N33). A gateway
//! whose records go to the log or nowhere says so with
//! [`AuditTrail::NotKept`]. No specification governs the read: our own
//! design.

use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::sync::Arc;

use ehds_logging::balp::EMERGENCY_ENTITY;
use ehds_logging::detail::{DELIVERED, NODE, STATUS, STORED_QUERY};
use ferrofed_operator_api::audit::{
    AuditCoding, AuditDestination, AuditEntry, AuditKind, AuditListRequest, AuditOperator,
    AuditOrigin, AuditOutcome, AuditRecord, AuditRevision, AuditTrail, MAX_RANGE_RECORDS,
};
use ferrofed_operator_api::operator::Page;
use ferrohealth_smart::client::outbound::OutboundClient;
use fhir_types::r4::audit_event::{
    AuditEvent, AuditEventAgent, AuditEventEntity, AuditEventEntityDetailValue,
};
use fhir_types::r4::codeable_concept::CodeableConcept;
use fhir_types::r4::coding::Coding;
use fhir_types::r4::reference::Reference;
use ihe_atna::balp::{
    APPLICATION, AuditRecorder, Coded, NetworkAddress, PROVIDER_ORGANISATION, REQUEST_ID,
};
use jiff::{SignedDuration, Timestamp};
use url::Url;

use super::operator::{OPERATION, OPERATOR_ENTITY, REVISION, REVISION_EVENT};
use super::read_back::search::{self, SearchError};
use super::{AuditTrailError, feed_trail, recorder};
use crate::config::audit::AuditDestination as Destination;
use crate::config::settings::Settings;

/// The range a listing reads when the request names no start: 24 hours.
const DAY: SignedDuration = SignedDuration::from_hours(24);

/// The entity the access record keeps its categories and counts on.
// NOTE: no specification governs this: our own design; ehds-logging names it so.
const CATEGORIES_ENTITY: &str = "ehds-categories";

/// The entity of one origin an access reached.
// NOTE: no specification governs this: our own design; ehds-logging names it so.
const ORIGIN_ENTITY: &str = "origin";

/// The longest FHIR R4 resource id (FHIR R4 Datatypes §2.24.0.1, `id`).
const ID_LENGTH: usize = 64;

/// Where the gateway's audit records go and how the operator surface reads
/// them back.
#[derive(Default)]
pub struct Trail {
    /// The recorder every operator action is written through, when the
    /// records go anywhere.
    recorder: Option<Arc<dyn AuditRecorder>>,
    /// The gateway as an operator action's record names it.
    endpoint: Option<NetworkAddress>,
    /// How the records are read back.
    read: Read,
}

/// How the records are read back.
enum Read {
    /// From the Audit Record Repository.
    Repository(Box<Repository>),
    /// Not at all: the records go to the log or nowhere.
    NotKept(AuditDestination),
}

/// The Audit Record Repository the records are read back from, by the
/// gateway's audit source id.
struct Repository {
    /// The outbound client of `[audit.repository.endpoint]`.
    client: OutboundClient,
    /// The repository's FHIR base.
    base: Url,
    /// The gateway's audit source id.
    source: String,
}

impl Default for Read {
    fn default() -> Self {
        Self::NotKept(AuditDestination::Off)
    }
}

impl std::fmt::Debug for Trail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let read = match &self.read {
            Read::Repository(_) => "repository",
            Read::NotKept(AuditDestination::Log) => "log",
            Read::NotKept(AuditDestination::Off) => "off",
        };
        f.debug_struct("Trail")
            .field("records", &self.recorder.is_some())
            .field("read", &read)
            .finish_non_exhaustive()
    }
}

/// Why the trail could not be read.
#[derive(Debug, thiserror::Error)]
pub enum TrailError {
    /// `from` or `to` is no RFC 3339 instant.
    #[error("from and to are RFC 3339 instants")]
    Instant(#[source] jiff::Error),
    /// `from` is not before `to`, or a day before `to` is out of range.
    #[error("from is before to")]
    Range,
    /// The repository could not be searched or read.
    #[error(transparent)]
    Repository(#[from] SearchError),
}

impl Trail {
    /// The trail `settings` describe: the FHIR Feed trail of
    /// `[audit.repository]`, started or the one running, the log, or none.
    ///
    /// # Errors
    ///
    /// The [`AuditTrailError`] of a trail that cannot start.
    pub fn of(settings: &Settings) -> Result<Self, AuditTrailError> {
        let audit = &settings.audit;
        let read = match (audit.destination, &audit.repository) {
            (Destination::Repository, Some(repository)) => {
                let trail = feed_trail(repository)?;
                let (client, base) = trail.read_back.searching();
                Read::Repository(Box::new(Repository {
                    client: client.clone(),
                    base: base.clone(),
                    source: repository.observer.source_id.clone(),
                }))
            }
            (Destination::Log, _) => Read::NotKept(AuditDestination::Log),
            (Destination::Repository | Destination::Off, _) => Read::NotKept(AuditDestination::Off),
        };
        Ok(Self {
            recorder: recorder(audit)?,
            endpoint: Some(NetworkAddress::uri(&super::gateway(settings))),
            read,
        })
    }

    /// The recorder every operator action is written through, with the
    /// gateway's address, when the records go anywhere.
    #[must_use]
    pub fn recorder(&self) -> Option<(&Arc<dyn AuditRecorder>, NetworkAddress)> {
        Some((self.recorder.as_ref()?, self.endpoint.clone()?))
    }

    /// The page of the records the request's range and filter admit,
    /// newest first, at `now`.
    ///
    /// # Errors
    ///
    /// [`TrailError::Instant`] or [`TrailError::Range`] for a range that does
    /// not read, and
    /// [`TrailError::Repository`] for a repository that cannot be searched.
    pub async fn listed(
        &self,
        request: &AuditListRequest,
        now: Timestamp,
    ) -> Result<AuditTrail, TrailError> {
        let (from, to) = range(request, now)?;
        let (client, base, source) = match &self.read {
            Read::Repository(repository) => {
                (&repository.client, &repository.base, &repository.source)
            }
            Read::NotKept(destination) => {
                return Ok(AuditTrail::NotKept {
                    destination: *destination,
                });
            }
        };
        let bound = usize::try_from(MAX_RANGE_RECORDS).unwrap_or(usize::MAX);
        let mut held: Vec<AuditRecord> = Vec::new();
        let mut too_many = false;
        let more = [("source.identifier", source.as_str())];
        search::each(client, base, (from, to, &more), |event| {
            if let Some(record) = allowed(&event, source) {
                if held.len() == bound {
                    too_many = true;
                    return ControlFlow::Break(());
                }
                held.push(record);
            }
            ControlFlow::Continue(())
        })
        .await?;
        if too_many {
            return Ok(AuditTrail::TooMany {
                limit: MAX_RANGE_RECORDS,
            });
        }
        let purposes: BTreeMap<String, AuditCoding> = held
            .iter()
            .flat_map(|record| &record.purposes)
            .map(|coding| (coding.code.clone(), coding.clone()))
            .collect();
        held.retain(|record| request.admits(record));
        held.sort_by(|a, b| b.recorded.cmp(&a.recorded).then_with(|| b.id.cmp(&a.id)));
        Ok(AuditTrail::Kept {
            page: Page::of(held, request.page()),
            purposes: purposes.into_values().collect(),
        })
    }

    /// The record the repository holds as `id`, when it is one of the
    /// gateway's; `None` otherwise.
    ///
    /// # Errors
    ///
    /// [`TrailError::Repository`] for a repository that cannot be read.
    pub async fn entry(&self, id: &str) -> Result<Option<AuditEntry>, TrailError> {
        let (client, base, source) = match &self.read {
            Read::Repository(repository) => {
                (&repository.client, &repository.base, &repository.source)
            }
            Read::NotKept(destination) => {
                return Ok(Some(AuditEntry::NotKept {
                    destination: *destination,
                }));
            }
        };
        // NOTE: FHIR R4 Datatypes §2.24.0.1: an id is 1 to 64 of [A-Za-z0-9.-], so any other
        // text names no record, and is never joined into the repository's address.
        let is_id = !id.is_empty()
            && id.len() <= ID_LENGTH
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.');
        if !is_id {
            return Ok(None);
        }
        let event = search::read(client, base, id).await?;
        Ok(event
            .as_ref()
            .and_then(|event| allowed(event, source))
            .map(|record| AuditEntry::Kept {
                record: Box::new(record),
            }))
    }
}

/// The range `request` names at `now`: `to` or now, and `from` or a day
/// before `to`.
fn range(request: &AuditListRequest, now: Timestamp) -> Result<(Timestamp, Timestamp), TrailError> {
    let instant = |text: &str| text.parse::<Timestamp>().map_err(TrailError::Instant);
    let to = request.to.as_deref().map_or(Ok(now), instant)?;
    let from = match request.from.as_deref() {
        Some(from) => instant(from)?,
        None => to.checked_sub(DAY).map_err(TrailError::Instant)?,
    };
    if from < to {
        Ok((from, to))
    } else {
        Err(TrailError::Range)
    }
}

/// The record `event` is as the operator surface lists it, when it is one
/// of the gateway's, `source`'s, with an id and an outcome.
///
/// Only the members named here are copied: no entity but the request id,
/// the stored query, the counts and each origin's node and status, and of
/// the person who asked only the roles they acted in. An operator action
/// names the operator, who is never a data subject.
// NOTE: no specification governs this: our own design; a record of the gateway's own
// source with no id or outcome is not one it wrote, and is legitimately not listed.
#[must_use]
pub fn allowed(event: &AuditEvent, source: &str) -> Option<AuditRecord> {
    let observer = event
        .source
        .observer
        .identifier
        .as_ref()
        .and_then(|identifier| identifier.value.as_ref())
        .and_then(|value| value.value.as_deref());
    if observer != Some(source) {
        return None;
    }
    let outcome = AuditOutcome::of_code(event.outcome.as_ref()?.value.as_deref()?)?;
    let operator_entity = entity(event, OPERATOR_ENTITY);
    let requestor = event
        .agent
        .iter()
        .find(|agent| agent.requestor.value == Some(true));
    let mut record = AuditRecord {
        id: event.id.clone()?,
        recorded: event.recorded.value.clone()?,
        kind: if operator_entity.is_some() {
            AuditKind::Operator
        } else {
            AuditKind::Access
        },
        event: coding(&event.r#type)?,
        subtypes: event.subtype.iter().filter_map(coding).collect(),
        action: event.action.as_ref().and_then(|code| code.value.clone()),
        outcome,
        outcome_description: event
            .outcome_desc
            .as_ref()
            .and_then(|text| text.value.clone()),
        purposes: event.purpose_of_event.iter().flat_map(codings).collect(),
        client: agent(event, &APPLICATION).and_then(|agent| what_identifier(agent.who.as_ref()?)),
        roles: requestor.map_or_else(Vec::new, |agent| {
            agent.role.iter().flat_map(codings).collect()
        }),
        organisation: agent(event, &PROVIDER_ORGANISATION)
            .and_then(|agent| agent.who.as_ref()?.display.as_ref()?.value.clone()),
        emergency: entity(event, EMERGENCY_ENTITY).is_some(),
        request_id: event
            .entity
            .iter()
            .find(|entity| {
                entity
                    .r#type
                    .as_ref()
                    .is_some_and(|kind| same(kind, &REQUEST_ID))
            })
            .and_then(|entity| what_identifier(entity.what.as_ref()?)),
        stored_query: None,
        delivered: None,
        origins: Vec::new(),
        operator: None,
        operation: None,
        revision: None,
        site: event
            .source
            .site
            .as_ref()
            .and_then(|site| site.value.clone()),
    };
    match operator_entity {
        Some(operator) => operator_facts(&mut record, operator, requestor),
        None => access_facts(&mut record, event),
    }
    Some(record)
}

/// Adds to `record` what an access record names of its stored query, its
/// rows and the members it reached.
fn access_facts(record: &mut AuditRecord, event: &AuditEvent) {
    let categories = entity(event, CATEGORIES_ENTITY);
    record.stored_query = categories.and_then(|entity| detail(entity, STORED_QUERY));
    record.delivered = categories
        .and_then(|entity| detail(entity, DELIVERED))
        // NOTE: no specification governs this: our own design; a count that does not read
        // is legitimately left out, since the record's other members stand without it.
        .and_then(|count| count.parse().ok());
    record.origins = event
        .entity
        .iter()
        .filter(|entity| named(entity, ORIGIN_ENTITY))
        .filter_map(|entity| {
            Some(AuditOrigin {
                node: detail(entity, NODE)?,
                status: detail(entity, STATUS),
            })
        })
        .collect();
}

/// Adds to `record` the operator who ran the action, its route and the
/// revision event it made, from its `entity` and the `requestor` agent.
fn operator_facts(
    record: &mut AuditRecord,
    entity: &AuditEventEntity,
    requestor: Option<&AuditEventAgent>,
) {
    record.operator = requestor.and_then(|agent| {
        let identifier = agent.who.as_ref()?.identifier.as_ref()?;
        Some(AuditOperator {
            issuer: identifier.system.as_ref().and_then(|it| it.value.clone()),
            subject: identifier.value.as_ref()?.value.clone()?,
        })
    });
    record.operation = detail(entity, OPERATION);
    record.revision = detail(entity, REVISION_EVENT)
        .zip(detail(entity, REVISION))
        .map(|(event, id)| AuditRevision { event, id });
}

/// The first entity of `event` named `name`.
fn entity<'a>(event: &'a AuditEvent, name: &str) -> Option<&'a AuditEventEntity> {
    event.entity.iter().find(|entity| named(entity, name))
}

/// The first agent of `event` typed `kind`.
fn agent<'a>(event: &'a AuditEvent, kind: &Coded) -> Option<&'a AuditEventAgent> {
    event.agent.iter().find(|agent| {
        agent
            .r#type
            .as_ref()
            .is_some_and(|concept| concept.coding.iter().any(|it| same(it, kind)))
    })
}

/// The value of `what.identifier`.
fn what_identifier(what: &Reference) -> Option<String> {
    what.identifier.as_ref()?.value.as_ref()?.value.clone()
}

/// Whether `entity` is named `name`.
fn named(entity: &AuditEventEntity, name: &str) -> bool {
    entity.name.as_ref().and_then(|it| it.value.as_deref()) == Some(name)
}

/// The value of the `detail` of `entity` named `name`, when it is text.
fn detail(entity: &AuditEventEntity, name: &str) -> Option<String> {
    entity
        .detail
        .iter()
        .find(|detail| detail.r#type.value.as_deref() == Some(name))
        .and_then(|detail| match &detail.value {
            AuditEventEntityDetailValue::String(value) => value.value.clone(),
            AuditEventEntityDetailValue::Base64Binary(_) => None,
        })
}

/// Whether `coding` is the code `kind` names.
fn same(coding: &Coding, kind: &Coded) -> bool {
    coding.system.as_ref().and_then(|it| it.value.as_deref()) == Some(kind.system.as_ref())
        && coding.code.as_ref().and_then(|it| it.value.as_deref()) == Some(kind.code.as_ref())
}

/// `coding` as the operator surface writes it, when it has a code.
fn coding(coding: &Coding) -> Option<AuditCoding> {
    Some(AuditCoding {
        system: coding.system.as_ref().and_then(|it| it.value.clone()),
        code: coding.code.as_ref()?.value.clone()?,
        display: coding.display.as_ref().and_then(|it| it.value.clone()),
    })
}

/// Every coding of `concept` that has a code.
fn codings(concept: &CodeableConcept) -> impl Iterator<Item = AuditCoding> + '_ {
    concept.coding.iter().filter_map(coding)
}
