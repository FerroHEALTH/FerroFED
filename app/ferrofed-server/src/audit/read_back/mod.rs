// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The read-back of the access records from the Audit Record Repository.
//!
//! The gateway hands each access record to the deployment's repository,
//! which keeps it for the period the record states and limits who reads it
//! by the labels it carries (Regulation (EU) 2025/327 Art 9(2), Annex II
//! 3.3 and 3.4). A repository that drops a record before its time, or
//! changes its period or its labels, is a fault the delivery cannot see, so
//! the gateway reads its records back:
//!
//! - each access record the spool stores is noted in the [`ledger`] by its
//!   request id, with its period and labels and nothing else;
//! - every `read_back_every` it searches the repository with ITI-81 (IHE
//!   `RESTful` ATNA §3.81) for the records written since the last
//!   read-back, once they are `read_back_settle` old, and for one day of
//!   the older ones, walking the ledger from its oldest entry so every
//!   record is read again while it is kept;
//! - a record the repository no longer holds, or holds with another period
//!   or other labels, is a fault: the health report shows
//!   `audit_read_back` degraded with the fault's class, the metrics count
//!   it, and it stays until a read-back finds the record whole again.
//!
//! A read-back waits while the spool holds records the repository has not
//! taken, so a record still on its way is never counted lost. A fault
//! refuses no access: the records the gateway wrote were stored when the
//! access was answered, and a repository that loses one later is a fault in
//! another system, which the deployment corrects. No specification governs
//! the read-back: our own design, with ITI-81 the search it sends.

pub mod ledger;
pub mod record;
pub mod search;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ferrofed_identity::ihe::audit::balp::FeedAudit;
use ferrofed_operator_api::health::{Indication, Observed};
use ferrohealth_smart::client::outbound::OutboundClient;
use jiff::{SignedDuration, Timestamp};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use url::Url;

use crate::config::audit::ReadBackSettings;
use crate::health::dependencies::Indicator;

use ledger::{Key, Ledger, LedgerError, Settled};
use record::Mark;
use search::SearchError;

/// How often the noted records are written to the ledger.
// NOTE: no specification governs this: our own design; a second bounds what a crash loses.
const FLUSH: Duration = Duration::from_secs(1);

/// How much of the older ledger one read-back reads again: one day.
const SWEEP: i64 = 86_400_000_000;

/// The margin around a searched window, for a repository that keeps a
/// coarser `recorded` than the record states: one second.
const MARGIN: i64 = 1_000_000;

/// The most faulted entries one read-back searches again.
// NOTE: no specification governs this: our own design; one search each, so a repository
// that lost many records is read again a hundred at a time.
const RECHECKED: usize = 100;

/// The shortest period a record is kept, which the configuration refuses
/// to go under (Regulation (EU) 2025/327 Art 9(2)): no entry recorded
/// later can have reached its date.
const KEPT_AT_LEAST: SignedDuration = SignedDuration::from_hours(3 * 366 * 24);

/// The cursor of the records written since the last read-back.
const FRESH: &str = "fresh";

/// The cursor of the walk over the older records.
const SWEPT: &str = "swept";

/// How one record read back compares with what the gateway wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    /// The repository does not hold it.
    Missing,
    /// It holds it with other security labels.
    Relabelled,
    /// It holds it with another period.
    PeriodChanged,
}

impl Fault {
    /// The class the health report and the ledger name it by.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "record-missing",
            Self::Relabelled => "record-relabelled",
            Self::PeriodChanged => "record-period-changed",
        }
    }
}

/// How the last read-back went, for the health report and the metrics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The read-backs that ran to the end.
    pub rounds: u64,
    /// The read-backs that failed.
    pub failures: u64,
    /// The records whose read-back last found a fault.
    pub faulted: u64,
    /// The records noted while the ledger's buffer was full, never read
    /// back.
    pub unnoted: u64,
    /// The worst fault the ledger holds, by class.
    pub fault: Option<&'static str>,
    /// Why the last read-back failed, when it did.
    pub failed: Option<&'static str>,
}

/// Why one read-back failed.
#[derive(Debug, thiserror::Error)]
enum RoundError {
    /// The ledger could not be read or written.
    #[error(transparent)]
    Ledger(#[from] LedgerError),
    /// The repository could not be searched.
    #[error(transparent)]
    Search(#[from] SearchError),
    /// The ledger's thread did not finish.
    #[error("the audit read-back ledger's thread did not finish")]
    Join(#[source] tokio::task::JoinError),
}

impl RoundError {
    /// The class the health report names it by.
    fn class(&self) -> &'static str {
        match self {
            Self::Ledger(_) | Self::Join(_) => "read-back-ledger",
            Self::Search(error) => error.class(),
        }
    }
}

/// The read-back of one repository's access records.
pub struct ReadBack {
    ledger: Arc<Ledger>,
    feed: Arc<FeedAudit>,
    client: OutboundClient,
    base: Url,
    settings: ReadBackSettings,
    status: Mutex<Status>,
    rounds: AtomicU64,
    failures: AtomicU64,
    running: Mutex<Option<(watch::Sender<bool>, JoinHandle<()>)>>,
}

impl std::fmt::Debug for ReadBack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReadBack")
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

impl ReadBack {
    /// The read-back of the records `feed` delivers to the repository at
    /// `base`, searched through `client`, over `ledger`.
    #[must_use]
    pub fn new(
        ledger: Arc<Ledger>,
        feed: Arc<FeedAudit>,
        client: OutboundClient,
        base: Url,
        settings: ReadBackSettings,
    ) -> Self {
        Self {
            ledger,
            feed,
            client,
            base,
            settings,
            status: Mutex::new(Status::default()),
            rounds: AtomicU64::new(0),
            failures: AtomicU64::new(0),
            running: Mutex::new(None),
        }
    }

    /// Starts the read-back on the running Tokio runtime, unless it runs
    /// already or no runtime is running.
    pub fn start(self: &Arc<Self>) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.is_some() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (stop, stopped) = watch::channel(false);
        let task = runtime.spawn(Arc::clone(self).run(stopped));
        *running = Some((stop, task));
    }

    /// Stops the read-back, writing what it noted to the ledger, and
    /// returns once it has ended.
    pub async fn stop(&self) {
        let running = self
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some((stop, task)) = running {
            // NOTE: no specification governs this: our own design; a task already ended has
            // dropped its receiver, and its end is what stopping waits for.
            let _ended = stop.send(true);
            if let Err(error) = task.await {
                tracing::warn!(target: "ferrofed::audit", error = %error, "the audit read-back did not end cleanly");
            }
        }
    }

    /// The client and the FHIR base the repository is searched with.
    #[must_use]
    pub fn searching(&self) -> (&OutboundClient, &Url) {
        (&self.client, &self.base)
    }

    /// How the read-back went.
    #[must_use]
    pub fn status(&self) -> Status {
        let mut status = self
            .status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        status.rounds = self.rounds.load(Ordering::Relaxed);
        status.failures = self.failures.load(Ordering::Relaxed);
        status.unnoted = self.ledger.unnoted();
        status
    }

    /// The task: writes the noted records every [`FLUSH`], and reads back
    /// every `read_back_every`, until `stopped`.
    async fn run(self: Arc<Self>, mut stopped: watch::Receiver<bool>) {
        let mut flush = tokio::time::interval(FLUSH);
        let mut round = tokio::time::interval_at(
            tokio::time::Instant::now() + self.settings.every,
            self.settings.every,
        );
        flush.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        round.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = stopped.changed() => break,
                _ = flush.tick() => self.flush().await,
                _ = round.tick() => self.round().await,
            }
        }
        self.flush().await;
    }

    /// Writes the noted records to the ledger.
    async fn flush(&self) {
        let ledger = Arc::clone(&self.ledger);
        match tokio::task::spawn_blocking(move || ledger.flush()).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                tracing::warn!(target: "ferrofed::audit", error = %error, "the audit read-back ledger could not be written");
            }
            Err(error) => {
                tracing::warn!(target: "ferrofed::audit", error = %error, "the audit read-back ledger's thread did not finish");
            }
        }
    }

    /// Runs one read-back, unless the spool holds records the repository
    /// has not taken, and records how it went.
    async fn round(&self) {
        if self.feed.delivery().status().depth.messages > 0 {
            return;
        }
        self.flush().await;
        let outcome = self.read_back(Timestamp::now()).await;
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        match outcome {
            Ok((faulted, worst)) => {
                self.rounds.fetch_add(1, Ordering::Relaxed);
                status.faulted = faulted;
                status.fault = worst;
                status.failed = None;
            }
            Err(error) => {
                self.failures.fetch_add(1, Ordering::Relaxed);
                tracing::warn!(target: "ferrofed::audit", error = %error, class = error.class(), "the audit read-back failed");
                status.failed = Some(error.class());
            }
        }
    }

    /// Reads back the records due at `now`, records the faults and moves
    /// the cursors, and returns how many records are faulted and the worst
    /// fault's class.
    async fn read_back(&self, now: Timestamp) -> Result<(u64, Option<&'static str>), RoundError> {
        let settle = SignedDuration::try_from(self.settings.settle).unwrap_or(SignedDuration::MAX);
        let horizon = now
            .checked_sub(settle)
            .unwrap_or(Timestamp::MIN)
            .as_microsecond();
        let (fresh, swept, faulted) = self
            .ledger_call(|ledger| {
                Ok((
                    ledger.cursor(FRESH)?,
                    ledger.cursor(SWEPT)?,
                    ledger.faulted()?,
                ))
            })
            .await?;
        let fresh_from = fresh.unwrap_or(i64::MIN);
        let mut found: Vec<(Key, &'static str)> = Vec::new();
        let mut whole: Vec<Key> = Vec::new();
        for (key, _) in faulted.iter().take(RECHECKED) {
            let start = key.0;
            let checked = self.check(start, start.saturating_add(1)).await?;
            match checked.into_iter().find(|(checked, _)| checked == key) {
                Some((_, Some(fault))) => found.push((key.clone(), fault.as_str())),
                Some((_, None)) | None => whole.push(key.clone()),
            }
        }
        for (key, fault) in self.check(fresh_from, horizon).await? {
            if let Some(fault) = fault {
                found.push((key, fault.as_str()));
            }
        }
        let sweep_from = swept.unwrap_or(i64::MIN);
        let next = self
            .ledger_call(move |ledger| ledger.first_from(sweep_from))
            .await?
            .filter(|first| *first < fresh_from);
        let swept = match next {
            Some(first) => {
                let end = first.saturating_add(SWEEP).min(fresh_from);
                for (key, fault) in self.check(first, end).await? {
                    if let Some(fault) = fault {
                        found.push((key, fault.as_str()));
                    }
                }
                if end >= fresh_from { i64::MIN } else { end }
            }
            None => i64::MIN,
        };
        let before = now
            .checked_sub(KEPT_AT_LEAST)
            .unwrap_or(Timestamp::MIN)
            .as_microsecond();
        let today = jiff::tz::Offset::UTC.to_datetime(now).date().to_string();
        let cursors = [(FRESH, horizon.max(fresh_from)), (SWEPT, swept)];
        self.ledger_call(move |ledger| {
            ledger.settle(&Settled {
                found: &found,
                whole: &whole,
                cursors: &cursors,
                before,
                today: &today,
            })?;
            let faulted = ledger.faulted()?;
            let worst = faulted
                .values()
                .filter_map(|class| {
                    [Fault::Missing, Fault::Relabelled, Fault::PeriodChanged]
                        .into_iter()
                        .find(|fault| fault.as_str() == class)
                })
                .min()
                .map(Fault::as_str);
            Ok((u64::try_from(faulted.len()).unwrap_or(u64::MAX), worst))
        })
        .await
    }

    /// Reads back the ledger's entries recorded in `[from, to)`, and returns
    /// each with its fault, `None` when the repository holds it whole.
    async fn check(&self, from: i64, to: i64) -> Result<Vec<(Key, Option<Fault>)>, RoundError> {
        let expected = self
            .ledger_call(move |ledger| ledger.between(from, to))
            .await?;
        let (Some(first), Some(last)) = (expected.keys().next(), expected.keys().next_back())
        else {
            return Ok(Vec::new());
        };
        let start =
            Timestamp::from_microsecond(first.0.saturating_sub(MARGIN)).unwrap_or(Timestamp::MIN);
        let end = Timestamp::from_microsecond(last.0.saturating_add(MARGIN).saturating_add(1))
            .unwrap_or(Timestamp::MAX);
        let held = search::held(&self.client, &self.base, start, end).await?;
        Ok(expected
            .into_iter()
            .map(|(key, marks)| {
                let fault = compared(&marks, held.get(&key.1).map_or(&[][..], Vec::as_slice));
                (key, fault)
            })
            .collect())
    }

    /// `call` over the ledger, on a thread that may block.
    async fn ledger_call<T: Send + 'static>(
        &self,
        call: impl FnOnce(&Ledger) -> Result<T, LedgerError> + Send + 'static,
    ) -> Result<T, RoundError> {
        let ledger = Arc::clone(&self.ledger);
        tokio::task::spawn_blocking(move || call(&ledger))
            .await
            .map_err(RoundError::Join)?
            .map_err(RoundError::Ledger)
    }
}

/// How the records the repository holds under one request id, `held`,
/// compare with the ones the gateway wrote, `written`: the worst fault, or
/// `None` when each written record is held whole.
fn compared(written: &[Mark], held: &[Mark]) -> Option<Fault> {
    written
        .iter()
        .filter(|mark| !held.contains(mark))
        .map(|mark| {
            if held.is_empty() {
                Fault::Missing
            } else if held.iter().any(|other| other.labels == mark.labels) {
                Fault::PeriodChanged
            } else {
                Fault::Relabelled
            }
        })
        .min()
}

/// The read-back of `[audit.repository]`, indicated as `audit_read_back`
/// with its fault as `audit_read_back_fault`.
#[derive(Debug)]
pub struct ReadBackIndicator(pub Arc<ReadBack>);

impl Indicator for ReadBackIndicator {
    fn indicate(&self) -> Vec<(&'static str, Indication)> {
        let status = self.0.status();
        let observed = if status.fault.is_some() || status.failed.is_some() {
            Observed::Degraded
        } else if status.rounds == 0 {
            Observed::Unknown
        } else {
            Observed::Up
        };
        let mut indications = vec![("audit_read_back", Indication::State(observed))];
        if let Some(class) = status.fault.or(status.failed) {
            indications.push(("audit_read_back_fault", Indication::Fault(class.to_owned())));
        }
        indications
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(ends: &str, labels: &[&str]) -> Mark {
        Mark {
            ends: ends.to_owned(),
            labels: labels.iter().map(|it| (*it).to_owned()).collect(),
        }
    }

    #[test]
    fn a_record_held_whole_is_no_fault() {
        let written = [mark("2029-12-04", &["a|1"])];
        assert_eq!(None, compared(&written, &[mark("2029-12-04", &["a|1"])]));
    }

    #[test]
    fn each_difference_is_its_own_fault_and_missing_is_the_worst() {
        let written = [mark("2029-12-04", &["a|1"])];
        assert_eq!(Some(Fault::Missing), compared(&written, &[]));
        assert_eq!(
            Some(Fault::PeriodChanged),
            compared(&written, &[mark("2028-12-04", &["a|1"])])
        );
        assert_eq!(
            Some(Fault::Relabelled),
            compared(&written, &[mark("2029-12-04", &["a|2"])])
        );
        let two = [mark("2029-12-04", &["a|1"]), mark("2029-12-04", &["b|1"])];
        assert_eq!(
            Some(Fault::Relabelled),
            compared(&two, &[mark("2029-12-04", &["a|1"])])
        );
    }
}
