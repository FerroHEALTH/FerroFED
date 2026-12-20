// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit record of a write action an operator ran on the admin listener.
//!
//! It is written through the same recorder as the access records, so the
//! Audit Record Repository holds both and the operator surface reads both
//! back ([`super::trail`]).
//!
//! An administrative action is an ATNA Security Alert (ITI TF-2 §3.20.6:
//! "security administrative actions create, modify, delete, query, and
//! display ... configuration and other changes"): DICOM `110113`, with the
//! Security Alert Type `110131` Software Configuration for a configuration
//! revision event and `110132` Use of Restricted Function for every other
//! action (DICOM PS3.16 CID 403), action `E`, its outcome derived from the
//! HTTP answer. No BALP pattern describes an administrative action that is
//! no FHIR interaction, so the record claims no BALP profile. The operator
//! is the user, by issuer and subject; the route template, and for a
//! revision its event and id, ride in one entity named [`OPERATOR_ENTITY`].
//! No body, header, path value or reason is recorded. No specification
//! governs the entity and its details: our own design.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};

use http::StatusCode;
use ihe_atna::balp::pattern::SECURITY_ALERT;
use ihe_atna::balp::{
    AuditError, AuditRecorder, Coded, DCM, DESTINATION_ROLE, Described, Detail, Direction, Entity,
    EventKind, Exchange, NetworkAddress, OTHER, Outcome, Peer, REQUEST_ID, Reserved, SOURCE_ROLE,
    What,
};
use ihe_atna::user::{OnBehalfOf, User};
use jiff::Timestamp;

use crate::auth::operator::Operator;

/// The name of the entity an operator action's record carries.
pub const OPERATOR_ENTITY: &str = "ferrofed-operator-action";

/// The `detail` of the method and route template of the action.
pub const OPERATION: &str = "operation";

/// The `detail` of the configuration revision event the action made.
pub const REVISION_EVENT: &str = "revision-event";

/// The `detail` of the configuration revision the event names.
pub const REVISION: &str = "revision";

/// The Security Alert Type of a configuration revision event.
pub const SOFTWARE_CONFIGURATION: Coded = Coded::fixed(DCM, "110131", "Software Configuration");

/// The Security Alert Type of every other operator action.
pub const RESTRICTED_FUNCTION: Coded = Coded::fixed(DCM, "110132", "Use of Restricted Function");

/// The configuration revision event an action made, which its handler
/// notes and its record carries.
///
/// The admin listener puts one in every write action's request
/// extensions; a handler that changes the revisions notes its event in it.
#[derive(Debug, Clone, Default)]
pub struct RevisionNote(Arc<Mutex<Option<(&'static str, String)>>>);

impl RevisionNote {
    /// Notes `event` on `revision`.
    pub fn note(&self, event: &'static str, revision: String) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((event, revision));
    }

    /// The event noted, once.
    fn take(&self) -> Option<(&'static str, String)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// The place an operator action's record will take: reserved in a bounded
/// recorder before the action runs, or the recorder itself when it holds
/// no bounded store.
enum Place {
    /// A reserved place.
    Reserved(Box<dyn Reserved>),
    /// A recorder that takes every record.
    Unbounded(Arc<dyn AuditRecorder>),
}

impl Place {
    /// Records `exchange` in this place.
    async fn record(self, exchange: Exchange) -> Result<(), AuditError> {
        match self {
            Self::Reserved(reserved) => reserved.record(exchange).await,
            Self::Unbounded(recorder) => recorder.record(exchange).await,
        }
    }
}

/// The record of one admitted write action, from its admission to its
/// answer.
///
/// [`Recording::finish`] records the action with its answer. A recording
/// dropped before that, its client gone or its handler panicking, records
/// the action as abandoned from a task of its own.
pub struct Recording {
    /// The place the record takes, until it is recorded.
    place: Option<Place>,
    /// What the record names but its outcome.
    action: Action,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("pending", &self.place.is_some())
            .finish_non_exhaustive()
    }
}

/// What an operator action's record names but its outcome.
struct Action {
    operator: Operator,
    operation: String,
    request_id: Option<String>,
    peer: Option<SocketAddr>,
    endpoint: NetworkAddress,
    note: RevisionNote,
}

impl Recording {
    /// Takes the place of the record of `operator` running `operation`
    /// with the gateway's `request_id`, from `peer`, at `endpoint`, in
    /// `recorder`, before the action runs; `note` is where its handler
    /// notes a revision event.
    ///
    /// # Errors
    ///
    /// An [`AuditError`] when the recorder has no room for the record.
    pub async fn begin(
        recorder: &Arc<dyn AuditRecorder>,
        endpoint: NetworkAddress,
        (operator, operation): (Operator, String),
        (request_id, peer): (Option<String>, Option<SocketAddr>),
        note: RevisionNote,
    ) -> Result<Self, AuditError> {
        let place = match recorder.reserve().await? {
            Some(reserved) => Place::Reserved(reserved),
            None => Place::Unbounded(Arc::clone(recorder)),
        };
        Ok(Self {
            place: Some(place),
            action: Action {
                operator,
                operation,
                request_id,
                peer,
                endpoint,
                note,
            },
        })
    }

    /// Records the action, answered with `status`.
    ///
    /// # Errors
    ///
    /// An [`AuditError`] when the record could not be stored even in its
    /// place.
    pub async fn finish(mut self, status: StatusCode) -> Result<(), AuditError> {
        match self.place.take() {
            Some(place) => place.record(self.action.exchange(Some(status))).await,
            None => Ok(()),
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let Some(place) = self.place.take() else {
            return;
        };
        let exchange = self.action.exchange(None);
        // NOTE: no specification governs this: our own design; a drop cannot wait, so the
        // abandoned action is recorded from a task, which outlives the request it ended.
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                if let Err(failure) = place.record(exchange).await {
                    tracing::error!(
                        target: crate::security::TARGET,
                        error = crate::chain(&failure),
                        "an abandoned operator action could not be recorded"
                    );
                }
            });
        }
    }
}

impl Action {
    /// The exchange of the action answered with `status`, or abandoned with
    /// none.
    fn exchange(&self, status: Option<StatusCode>) -> Exchange {
        let revision = self.note.take();
        let subtype = if revision.is_some() {
            SOFTWARE_CONFIGURATION
        } else {
            RESTRICTED_FUNCTION
        };
        let mut details = vec![Detail::new(OPERATION, self.operation.clone())];
        if let Some((event, id)) = revision {
            details.push(Detail::new(REVISION_EVENT, event));
            details.push(Detail::new(REVISION, id));
        }
        let mut entities = vec![Entity::Described(Described {
            what: None,
            kind: OTHER,
            role: None,
            name: Some(OPERATOR_ENTITY.to_owned()),
            description: None,
            details,
            security_labels: Vec::new(),
        })];
        if let Some(request_id) = &self.request_id {
            entities.push(Entity::Described(Described {
                what: Some(What::Identifier {
                    system: None,
                    value: request_id.clone(),
                }),
                kind: REQUEST_ID,
                role: None,
                name: None,
                description: None,
                details: Vec::new(),
                security_labels: Vec::new(),
            }));
        }
        let on_behalf = match (self.operator.issuer(), self.operator.subject()) {
            (issuer, Some(subject)) => OnBehalfOf::User(
                User::local(subject.to_owned()).with_issuer(issuer.map(str::to_owned)),
            ),
            (_, None) => OnBehalfOf::System,
        };
        Exchange {
            kind: EventKind {
                profile: "",
                event_type: SECURITY_ALERT,
                subtypes: vec![subtype],
                action: "E",
                client: SOURCE_ROLE,
                server: DESTINATION_ROLE,
            },
            recorded: Timestamp::now(),
            outcome: Outcome::of_answer(status),
            outcome_description: status
                .map_or_else(|| String::from("abandoned"), |status| status.to_string())
                .into(),
            direction: Direction::Received {
                client: Peer {
                    who: String::from("operator"),
                    network: self.peer.map_or_else(
                        || NetworkAddress::MachineName(String::from("unknown")),
                        |peer| NetworkAddress::Ip(peer.ip()),
                    ),
                },
                endpoint: self.endpoint.clone(),
            },
            on_behalf,
            entities,
            security: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::audit::{AuditKind, AuditOutcome, AuditRevision};
    use http::StatusCode;
    use ihe_atna::balp::{NetworkAddress, Observer};

    use super::{Action, RevisionNote};
    use crate::audit::trail::allowed;
    use crate::auth::operator::Operator;

    /// The record of `action` answered with `status`, as the operator
    /// surface lists it back.
    fn listed(
        action: &Action,
        status: Option<StatusCode>,
    ) -> Option<ferrofed_operator_api::audit::AuditRecord> {
        let observer = Observer {
            source_id: "ferrofed-test".to_owned(),
            site: None,
            host: NetworkAddress::MachineName("gateway.example.org".to_owned()),
            source_types: Vec::new(),
        };
        let mut event = action
            .exchange(status)
            .audit_event_resource(&observer)
            .into_resource();
        event.id = Some("1".to_owned());
        allowed(&event, "ferrofed-test")
    }

    fn action(note: RevisionNote) -> Action {
        Action {
            operator: Operator::DevelopmentLoopback,
            operation: "POST /admin/config/revisions/{id}/approve".to_owned(),
            request_id: Some("req-1".to_owned()),
            peer: None,
            endpoint: NetworkAddress::MachineName("gateway.example.org".to_owned()),
            note,
        }
    }

    #[test]
    fn a_revision_event_is_a_software_configuration_alert_naming_the_revision() {
        let note = RevisionNote::default();
        note.note("revision-approved", "42".to_owned());
        let record = listed(&action(note), Some(StatusCode::OK)).expect("the gateway's record");
        assert_eq!(AuditKind::Operator, record.kind);
        assert_eq!("110113", record.event.code, "a Security Alert");
        assert_eq!(
            vec!["110131"],
            record
                .subtypes
                .iter()
                .map(|it| it.code.as_str())
                .collect::<Vec<_>>()
        );
        assert_eq!(AuditOutcome::Success, record.outcome);
        assert_eq!(
            Some(AuditRevision {
                event: "revision-approved".to_owned(),
                id: "42".to_owned()
            }),
            record.revision
        );
        assert_eq!(Some("req-1"), record.request_id.as_deref());
    }

    #[test]
    fn an_abandoned_action_is_a_serious_failure_of_a_restricted_function() {
        let record = listed(&action(RevisionNote::default()), None).expect("the gateway's record");
        assert_eq!("110132", record.subtypes[0].code);
        assert_eq!(AuditOutcome::SeriousFailure, record.outcome);
        assert_eq!(Some("abandoned"), record.outcome_description.as_deref());
        assert_eq!(None, record.revision);
        assert_eq!(None, record.operator, "the loopback operator names no one");
    }

    #[test]
    fn a_record_of_another_source_is_not_the_gateways() {
        let observer = Observer {
            source_id: "another-system".to_owned(),
            site: None,
            host: NetworkAddress::MachineName("other.example.org".to_owned()),
            source_types: Vec::new(),
        };
        let mut event = action(RevisionNote::default())
            .exchange(Some(StatusCode::OK))
            .audit_event_resource(&observer)
            .into_resource();
        event.id = Some("1".to_owned());
        assert_eq!(None, allowed(&event, "ferrofed-test"));
    }
}
