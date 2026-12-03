// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The audit spool and read-back instruments on the metrics surface.
//!
//! They read every running audit trail at each collection, summed, with no
//! label at all, so a record's content never reaches a metric. No
//! specification governs metrics: our own design.

use ihe_atna::atna::forwarder::Status;

use super::read_back;
use opentelemetry::metrics::{Meter, ObservableCounter, ObservableGauge};

/// The ITI-20 audit messages waiting in the spool for the audit repository;
/// Prometheus `ferrofed_audit_spool_events`.
pub const AUDIT_SPOOL_EVENTS: &str = "ferrofed.audit.spool.events";

/// The bytes of those messages; Prometheus `ferrofed_audit_spool_bytes`.
pub const AUDIT_SPOOL_BYTES: &str = "ferrofed.audit.spool.bytes";

/// The ITI-20 audit messages delivered to the audit repository; Prometheus
/// `ferrofed_audit_delivered_total`.
pub const AUDIT_DELIVERED: &str = "ferrofed.audit.delivered";

/// The failed attempts to deliver to the audit repository, each followed by
/// a backoff; Prometheus `ferrofed_audit_retries_total`.
pub const AUDIT_RETRIES: &str = "ferrofed.audit.retries";

/// The ITI-20 audit messages held in the spool's quarantine; Prometheus
/// `ferrofed_audit_quarantined`.
pub const AUDIT_QUARANTINED: &str = "ferrofed.audit.quarantined";

/// The ITI-20 audit messages the spool refused for want of room, the
/// messages queued for a write counted with those stored; Prometheus
/// `ferrofed_audit_refused_total`.
pub const AUDIT_REFUSED: &str = "ferrofed.audit.refused";

/// The access records the last read-back of the audit repository found
/// missing, relabelled or with another period; Prometheus
/// `ferrofed_audit_read_back_faulted`.
pub const AUDIT_READ_BACK_FAULTED: &str = "ferrofed.audit.read_back.faulted";

/// The read-backs of the audit repository that ran to the end; Prometheus
/// `ferrofed_audit_read_back_rounds_total`.
pub const AUDIT_READ_BACK_ROUNDS: &str = "ferrofed.audit.read_back.rounds";

/// The read-backs of the audit repository that failed; Prometheus
/// `ferrofed_audit_read_back_failures_total`.
pub const AUDIT_READ_BACK_FAILURES: &str = "ferrofed.audit.read_back.failures";

/// The access records noted while the read-back ledger's buffer was full,
/// which are never read back; Prometheus
/// `ferrofed_audit_read_back_unnoted_total`.
pub const AUDIT_READ_BACK_UNNOTED: &str = "ferrofed.audit.read_back.unnoted";

/// The audit spool instruments, kept for the life of the provider: their
/// callbacks read the audit spools at each collection.
pub(crate) struct Instruments {
    _faulted: ObservableGauge<u64>,
    _rounds: ObservableCounter<u64>,
    _failures: ObservableCounter<u64>,
    _unnoted: ObservableCounter<u64>,
    _events: ObservableGauge<u64>,
    _bytes: ObservableGauge<u64>,
    _quarantined: ObservableGauge<u64>,
    _delivered: ObservableCounter<u64>,
    _retries: ObservableCounter<u64>,
    _refused: ObservableCounter<u64>,
}

impl Instruments {
    /// Returns the instruments over `meter`.
    pub(crate) fn new(meter: &Meter) -> Self {
        let gauge = |name: &'static str, description: &'static str, read: fn(&Status) -> u64| {
            meter
                .u64_observable_gauge(name)
                .with_description(description)
                .with_callback(move |observer| {
                    if let Some(total) = summed(read) {
                        observer.observe(total, &[]);
                    }
                })
                .build()
        };
        let counter = |name: &'static str, description: &'static str, read: fn(&Status) -> u64| {
            meter
                .u64_observable_counter(name)
                .with_description(description)
                .with_callback(move |observer| {
                    if let Some(total) = summed(read) {
                        observer.observe(total, &[]);
                    }
                })
                .build()
        };
        let read_back =
            |name: &'static str, description: &'static str, read: fn(&read_back::Status) -> u64| {
                meter
                    .u64_observable_counter(name)
                    .with_description(description)
                    .with_callback(move |observer| {
                        if let Some(total) = read_backs(read) {
                            observer.observe(total, &[]);
                        }
                    })
                    .build()
            };
        Self {
            _faulted: meter
                .u64_observable_gauge(AUDIT_READ_BACK_FAULTED)
                .with_description(
                    "Access records the last read-back found missing, relabelled or with another period",
                )
                .with_callback(|observer| {
                    if let Some(total) = read_backs(|status| status.faulted) {
                        observer.observe(total, &[]);
                    }
                })
                .build(),
            _rounds: read_back(
                AUDIT_READ_BACK_ROUNDS,
                "Read-backs of the audit repository that ran to the end",
                |status| status.rounds,
            ),
            _failures: read_back(
                AUDIT_READ_BACK_FAILURES,
                "Read-backs of the audit repository that failed",
                |status| status.failures,
            ),
            _unnoted: read_back(
                AUDIT_READ_BACK_UNNOTED,
                "Access records noted while the read-back ledger was full, never read back",
                |status| status.unnoted,
            ),
            _events: gauge(
                AUDIT_SPOOL_EVENTS,
                "ITI-20 audit messages waiting in the spool for the audit repository",
                |status| u64::try_from(status.depth.waiting()).unwrap_or(u64::MAX),
            ),
            _bytes: gauge(
                AUDIT_SPOOL_BYTES,
                "Bytes of the ITI-20 audit messages the spool holds, quarantine included",
                |status| status.depth.bytes,
            ),
            _quarantined: gauge(
                AUDIT_QUARANTINED,
                "ITI-20 audit messages held in the spool's quarantine",
                |status| u64::try_from(status.depth.quarantined).unwrap_or(u64::MAX),
            ),
            _delivered: counter(
                AUDIT_DELIVERED,
                "ITI-20 audit messages delivered to the audit repository",
                |status| status.delivered,
            ),
            _retries: counter(
                AUDIT_RETRIES,
                "Failed attempts to deliver to the audit repository, each followed by a backoff",
                |status| status.retries,
            ),
            _refused: counter(
                AUDIT_REFUSED,
                "ITI-20 audit messages the spool refused for want of room, queued writes counted",
                |status| status.refused,
            ),
        }
    }
}

/// `read` summed over every running audit trail, or `None` with none.
fn summed(read: fn(&Status) -> u64) -> Option<u64> {
    let statuses = super::statuses();
    (!statuses.is_empty()).then(|| statuses.iter().map(read).fold(0, u64::saturating_add))
}

/// `read` summed over every running read-back, or `None` with none.
fn read_backs(read: fn(&read_back::Status) -> u64) -> Option<u64> {
    let statuses = super::read_backs();
    (!statuses.is_empty()).then(|| statuses.iter().map(read).fold(0, u64::saturating_add))
}
