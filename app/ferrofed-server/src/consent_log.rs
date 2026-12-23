// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The bounded record of the consent pre-filter's decisions this replica
//! made, which the operator surface lists (`GET {base}/operator/consent`).
//!
//! Every time the pre-filter is asked about a request's candidates counts as
//! one decision; a decision that refused the request, excluded members or
//! had its denials set aside for an emergency adds a record. The record
//! holds the decisions of the last 24 hours, at most [`CAPACITY`] of them
//! ([`crate::window`]), and the counts beside them cover every decision.
//! Each replica keeps its own record, and every answer names the replica. A
//! record holds what [`ferrofed_operator_api::consent`] admits and no
//! patient identifier (§5.4.1, N33). No specification governs the record:
//! our own design.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use ferrofed_operator_api::consent::{
    ConsentListRequest, ConsentOutcome, ConsentRecord, ConsentSummary,
};
use ferrofed_operator_api::operator::Page;
use jiff::Timestamp;

use crate::window::{Hourly, Kept};

/// The most records a replica keeps.
pub const CAPACITY: usize = 10_000;

/// What the hourly counts count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Counted {
    /// One time the pre-filter was asked.
    Decision,
    /// One decision that came to an outcome.
    Outcome(ConsentOutcome),
    /// One member denied and never sent a request.
    NodeExcluded,
}

/// The record of the pre-filter's decisions this replica made.
#[derive(Debug, Default)]
pub struct ConsentLog {
    held: Mutex<Held>,
}

/// What the log holds under its lock.
#[derive(Debug, Default)]
struct Held {
    /// The records of the window.
    records: Kept<ConsentRecord, CAPACITY>,
    /// The counts of the window, by hour.
    counts: Hourly<Counted>,
}

impl ConsentLog {
    /// Counts one decision made `at` that came to no outcome: the pre-filter
    /// denied no candidate.
    pub fn decided(&self, at: Timestamp) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.counts.add(at, Counted::Decision, 1);
    }

    /// Counts one decision made `at` and keeps its `record`.
    pub fn record(&self, at: Timestamp, record: ConsentRecord) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.counts.add(at, Counted::Decision, 1);
        held.counts.add(at, Counted::Outcome(record.outcome), 1);
        if record.outcome != ConsentOutcome::Emergency {
            let nodes = u64::try_from(record.nodes.len()).unwrap_or(u64::MAX);
            held.counts.add(at, Counted::NodeExcluded, nodes);
        }
        held.records.push(at, record);
    }

    /// One page of the records `request` admits, newest first, and the
    /// summary of the window ending at `now`.
    pub fn listed(
        &self,
        now: Timestamp,
        request: &ConsentListRequest,
    ) -> (Page<ConsentRecord>, ConsentSummary) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.records.prune(now);
        held.counts.prune(now);
        let admitted: Vec<ConsentRecord> = held
            .records
            .newest_first()
            .filter(|record| request.admits(record))
            .cloned()
            .collect();
        let mut clients: BTreeMap<String, u64> = BTreeMap::new();
        for client in held
            .records
            .newest_first()
            .filter_map(|record| record.client.as_ref())
        {
            let named = clients.entry(client.clone()).or_default();
            *named = named.saturating_add(1);
        }
        let totals = held.counts.totals();
        let count = |counted: Counted| totals.get(&counted).copied().unwrap_or(0);
        let outcomes: BTreeMap<ConsentOutcome, u64> = ConsentOutcome::ALL
            .iter()
            .map(|outcome| (*outcome, count(Counted::Outcome(*outcome))))
            .collect();
        let summary = ConsentSummary {
            decisions: count(Counted::Decision),
            outcomes,
            nodes_excluded: count(Counted::NodeExcluded),
            clients,
        };
        (Page::of(admitted, request.page()), summary)
    }
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::consent::{ConsentListRequest, ConsentOutcome, ConsentRecord};
    use jiff::{SignedDuration, Timestamp};

    use super::{CAPACITY, ConsentLog};

    fn record(id: &str, outcome: ConsentOutcome, nodes: &[&str]) -> ConsentRecord {
        ConsentRecord {
            query_id: id.to_owned(),
            at: String::new(),
            client: Some("epd".to_owned()),
            purposes: vec!["TREAT".to_owned()],
            outcome,
            nodes: nodes.iter().map(|node| (*node).to_owned()).collect(),
            candidates: 3,
        }
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).expect("a timestamp")
    }

    #[test]
    fn the_summary_counts_every_decision_each_outcome_and_the_members_excluded() {
        let log = ConsentLog::default();
        log.decided(at(0));
        log.record(
            at(10),
            record("q-1", ConsentOutcome::Refused, &["a", "b", "c"]),
        );
        log.record(at(20), record("q-2", ConsentOutcome::Excluded, &["b"]));
        log.record(at(30), record("q-3", ConsentOutcome::Emergency, &["c"]));
        let (page, summary) = log.listed(at(40), &ConsentListRequest::default());
        let ids: Vec<&str> = page.items.iter().map(|r| r.query_id.as_str()).collect();
        assert_eq!(vec!["q-3", "q-2", "q-1"], ids, "newest first");
        assert_eq!(4, summary.decisions);
        assert_eq!(Some(&1), summary.outcomes.get(&ConsentOutcome::Refused));
        assert_eq!(Some(&1), summary.outcomes.get(&ConsentOutcome::Excluded));
        assert_eq!(Some(&1), summary.outcomes.get(&ConsentOutcome::Emergency));
        assert_eq!(
            4, summary.nodes_excluded,
            "a member whose denial was set aside was asked"
        );
    }

    #[test]
    fn a_filter_selects_the_records_listed_and_leaves_the_summary_whole() {
        let log = ConsentLog::default();
        log.record(at(0), record("q-1", ConsentOutcome::Refused, &["a"]));
        log.record(at(0), record("q-2", ConsentOutcome::Excluded, &["b"]));
        let request = ConsentListRequest {
            outcome: Some(ConsentOutcome::Excluded),
            ..ConsentListRequest::default()
        };
        let (page, summary) = log.listed(at(0), &request);
        assert_eq!(1, page.total);
        assert_eq!(2, summary.decisions);
    }

    #[test]
    fn a_decision_older_than_the_window_is_dropped() {
        let log = ConsentLog::default();
        log.record(at(0), record("old", ConsentOutcome::Refused, &["a"]));
        let later = at(0)
            .checked_add(SignedDuration::from_hours(25))
            .expect("a timestamp");
        let (page, summary) = log.listed(later, &ConsentListRequest::default());
        assert_eq!(0, page.total);
        assert_eq!(0, summary.decisions);
        assert_eq!(Some(&0), summary.outcomes.get(&ConsentOutcome::Refused));
    }

    #[test]
    fn the_record_holds_at_most_its_capacity_and_still_counts_every_decision() {
        let log = ConsentLog::default();
        let count = CAPACITY.saturating_add(5);
        for index in 0..count {
            log.record(
                at(0),
                record(&index.to_string(), ConsentOutcome::Excluded, &["a"]),
            );
        }
        let (page, summary) = log.listed(at(1), &ConsentListRequest::default());
        assert_eq!(CAPACITY, usize::try_from(page.total).expect("a count"));
        assert_eq!(u64::try_from(count).expect("a count"), summary.decisions);
    }
}
