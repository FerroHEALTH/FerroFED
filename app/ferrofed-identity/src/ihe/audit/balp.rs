// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit recorders of the FHIR profiles' transactions.
//!
//! PIXm ITI-83, PDQm ITI-78 and ITI-119, mCSD ITI-90 and ITI-91, and PMIR
//! ITI-93 and ITI-94 are each recorded as the BALP `AuditEvent` its profile
//! fixes (PIXm §2:3.83.5.1.1, PDQm §2:3.78.5.1 and §2:3.119.5.1.1, mCSD
//! §2:3.90.5.1 and §2:3.91.5.1, PMIR §2:3.93.5.1 and §2:3.94.5.1).
//!
//! [`FeedAudit`] sends each record to an ATNA Audit Record Repository over
//! the ATX: FHIR Feed Option of ITI-20 (BALP §1:52.1.1.1; the `RESTful` ATNA
//! supplement, ITI TF-2 §3.20.4.2). The record is stored in the spool and
//! delivered from there in order by `ihe_iti`'s forwarder; it counts as
//! recorded once it is stored, a repository that cannot be reached delays
//! its delivery, and a spool that is full, cannot be written, or does not
//! store the record within its write bound refuses the record, which fails
//! the transaction closed, as the ITI-55 audit trail does. A record's place
//! can be reserved in the spool before its exchange is made, so a write
//! whose record has no room is refused before it reaches anyone.
//!
//! [`LogFeedAudit`] writes each record as a structured event at the
//! [`AUDIT_TARGET`] log target, for a deployment
//! that routes its log to its audit repository, without a patient identifier
//! or the request that carries one.
//!
//! A [`Noted`] hook given with [`FeedAudit::noting`] sees each record once
//! the spool has stored it, so the gateway can read back from the repository
//! what it delivered.
//!
//! A record names the patient, so it leaves this module only for the spool,
//! the repository connection and the [`Noted`] hook; no log line and no
//! error carries it. A
//! record made for a verified caller names them as its user agent (PIXm
//! §2:3.83.5.2.1), and that identity takes the same path alone:
//! [`LogFeedAudit`] says whose behalf a record was made on, never who.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use ihe_atna::atna::forwarder::Forwarder;
use ihe_atna::atna::spool::reserve::Reservation;
use ihe_atna::balp::{AuditError, AuditRecorder, Direction, Entity, Exchange, Observer, Reserved};
#[cfg(feature = "ihe")]
use ihe_atna::user::{PurposeOfUse, User};
use secrecy::ExposeSecret as _;

use crate::ihe::audit::AUDIT_TARGET;
use crate::ihe::audit::delivery::Delivery;
#[cfg(feature = "ihe")]
use crate::role::behalf::OnBehalfOf;

/// Returns `on_behalf` as `ihe_iti`'s audited clients take it: a verified
/// caller is the user of the exchange, and the gateway its own system.
#[cfg(feature = "ihe")]
pub(crate) fn audited_as(on_behalf: &OnBehalfOf) -> ihe_atna::user::OnBehalfOf {
    match on_behalf {
        OnBehalfOf::Caller(caller) => ihe_atna::user::OnBehalfOf::User(
            User::new(
                caller.issuer().to_owned(),
                caller.subject().to_owned(),
                caller.client_id().to_owned(),
            )
            .with_audience(caller.audience().map(str::to_owned))
            .with_purposes(
                caller
                    .purposes()
                    .iter()
                    // NOTE: the caller's token names each purpose by system and code alone, so the
                    // record states no text.
                    .map(|purpose| PurposeOfUse {
                        system: purpose.system.clone(),
                        code: purpose.code.clone(),
                        text: None,
                    })
                    .collect(),
            ),
        ),
        OnBehalfOf::Gateway => ihe_atna::user::OnBehalfOf::System,
    }
}

/// What a log line says of `on_behalf`: whose behalf, never who.
pub(crate) fn logged_as(on_behalf: &ihe_atna::user::OnBehalfOf) -> &'static str {
    match on_behalf {
        ihe_atna::user::OnBehalfOf::System => "gateway",
        ihe_atna::user::OnBehalfOf::User(_) => "caller",
        _ => "other",
    }
}

/// What sees each record a [`FeedAudit`] stores in its spool.
///
/// [`Noted::noted`] reads the record before it is stored and returns what to
/// do once it is, so a record the spool refuses is never noted. No
/// specification governs this: our own design.
pub trait Noted: Send + Sync {
    /// Reads `record`, the BALP `AuditEvent` as FHIR JSON bytes, and returns
    /// the step to take once the spool stored it, or `None` when this record
    /// is of no interest.
    fn noted(&self, record: &[u8]) -> Option<Kept>;
}

/// The step a [`Noted`] hook takes once the spool stored its record.
pub type Kept = Box<dyn FnOnce() + Send>;

/// The recorder over one FHIR Feed repository and its spool.
pub struct FeedAudit {
    delivery: Delivery,
    observer: Observer,
    noted: Option<Arc<dyn Noted>>,
}

impl fmt::Debug for FeedAudit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeedAudit")
            .field("observer", &self.observer)
            .field("delivery", &self.delivery)
            .field("noted", &self.noted.is_some())
            .finish_non_exhaustive()
    }
}

impl FeedAudit {
    /// The recorder that writes each record as `observer`, delivering
    /// through `forwarder`.
    #[must_use]
    pub fn new(forwarder: Arc<Forwarder>, observer: Observer) -> Self {
        Self {
            delivery: Delivery::new(forwarder),
            observer,
            noted: None,
        }
    }

    /// This recorder, with `noted` seeing each record it stores.
    #[must_use]
    pub fn noting(self, noted: Arc<dyn Noted>) -> Self {
        Self {
            noted: Some(noted),
            ..self
        }
    }

    /// The delivery of the spool to the repository.
    #[must_use]
    pub fn delivery(&self) -> &Delivery {
        &self.delivery
    }
}

#[async_trait]
impl AuditRecorder for FeedAudit {
    async fn record(&self, exchange: Exchange) -> Result<(), AuditError> {
        self.delivery.start();
        let record = exchange
            .audit_event(&self.observer)
            .map_err(|error| AuditError(Box::new(error)))?;
        let record = record.into_bytes();
        let kept = self
            .noted
            .as_ref()
            .and_then(|noted| noted.noted(record.expose_secret()));
        self.delivery
            .forwarder()
            .submit(record)
            .await
            .map_err(|error| AuditError(Box::new(error)))?;
        if let Some(kept) = kept {
            kept();
        }
        Ok(())
    }

    async fn reserve(&self) -> Result<Option<Box<dyn Reserved>>, AuditError> {
        self.delivery.start();
        let reservation = self
            .delivery
            .forwarder()
            .reserve(RESERVED_BYTES)
            .map_err(|error| AuditError(Box::new(error)))?;
        Ok(Some(Box::new(FeedPlace {
            reservation,
            observer: self.observer.clone(),
            noted: self.noted.clone(),
        })))
    }
}

/// The bytes a record's place holds before the record is written: a record
/// larger than this still needs room in the spool for the rest.
// NOTE: no specification governs this: our own design; it covers an access record with
// its query text and origins, and a larger one is refused only when the spool is that full.
const RESERVED_BYTES: u64 = 64 * 1024;

/// The place of one record [`FeedAudit`] took in its spool.
struct FeedPlace {
    reservation: Reservation,
    observer: Observer,
    noted: Option<Arc<dyn Noted>>,
}

impl fmt::Debug for FeedPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeedPlace")
            .field("reservation", &self.reservation)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Reserved for FeedPlace {
    async fn record(self: Box<Self>, exchange: Exchange) -> Result<(), AuditError> {
        let record = exchange
            .audit_event(&self.observer)
            .map_err(|error| AuditError(Box::new(error)))?;
        let record = record.into_bytes();
        let kept = self
            .noted
            .as_ref()
            .and_then(|noted| noted.noted(record.expose_secret()));
        self.reservation
            .push(record)
            .await
            .map_err(|error| AuditError(Box::new(error)))?;
        if let Some(kept) = kept {
            kept();
        }
        Ok(())
    }
}

/// The recorder that writes each record as a structured `tracing` event at
/// [`AUDIT_TARGET`].
///
/// The event carries the record's profile, subtypes, action, outcome, the
/// other party's name, whether it was made for a caller or by the gateway on
/// its own behalf, and the count of each kind of entity; it never carries a
/// patient identifier, a patient reference, the request, which may name one,
/// or the caller's identity. It accepts every record.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogFeedAudit;

#[async_trait]
impl AuditRecorder for LogFeedAudit {
    async fn record(&self, exchange: Exchange) -> Result<(), AuditError> {
        let subtypes: Vec<&str> = exchange
            .kind
            .subtypes
            .iter()
            .map(|subtype| subtype.code.as_ref())
            .collect();
        // NOTE: Regulation (EU) 2025/327 Annex II 3.2: a client that sent a request may be
        // the application of the person who accessed data, so a log line names no client.
        let (direction, peer) = match &exchange.direction {
            Direction::Sent { server } => ("sent", server.who.as_str()),
            Direction::Received { .. } => ("received", ""),
            _ => ("other", ""),
        };
        let (mut patients, mut queries, mut resources) = (0_usize, 0_usize, 0_usize);
        for entity in &exchange.entities {
            match entity {
                Entity::Patient { .. } | Entity::PatientReference(_) => {
                    patients = patients.saturating_add(1);
                }
                Entity::Query(_) => queries = queries.saturating_add(1),
                _ => resources = resources.saturating_add(1),
            }
        }
        tracing::info!(
            target: AUDIT_TARGET,
            profile = exchange.kind.profile,
            subtypes = ?subtypes,
            action = exchange.kind.action,
            recorded = %exchange.recorded,
            outcome = exchange.outcome.code(),
            direction,
            peer,
            on_behalf = logged_as(&exchange.on_behalf),
            patients,
            queries,
            resources,
            entities = "recorded, not logged",
            "BALP audit record"
        );
        Ok(())
    }
}
