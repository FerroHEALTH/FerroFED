// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The bounded record of the federated queries this replica answered, which
//! the operator surface lists (`GET {base}/operator/queries`).
//!
//! The record holds the last [`WINDOW`] of queries and at most [`CAPACITY`]
//! of them, dropping the oldest first; the hourly counts of the window are
//! kept beside it, so a burst past the capacity still counts every query.
//! The median, the 95th percentile and the runs of each stored query are
//! read from the records kept. Each
//! replica keeps its own record, and every answer names the replica. A
//! record holds what [`ferrofed_operator_api::query`] admits and no patient
//! identifier, parameter value or row (§5.4.1, N33). No specification
//! governs the record: our own design.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use ferrofed_operator_api::operator::{Page, PageRequest};
use ferrofed_operator_api::query::{
    HourCount, QueryFilter, QueryRecord, QueryResult, QuerySummary,
};
use jiff::{SignedDuration, Timestamp};

/// The most records a replica keeps.
pub const CAPACITY: usize = 10_000;

/// How long a record is kept, and the window the summary counts.
pub const WINDOW: SignedDuration = SignedDuration::from_hours(24);

/// The seconds of one hour.
const HOUR: i64 = 3600;

/// How many hours the summary counts.
const HOURS: i64 = 24;

/// The record of the queries this replica answered.
#[derive(Debug, Default)]
pub struct QueryLog {
    held: Mutex<Held>,
}

/// What the log holds under its lock.
#[derive(Debug, Default)]
struct Held {
    /// The records, oldest first, each with when it arrived.
    records: VecDeque<(Timestamp, QueryRecord)>,
    /// How many queries arrived in each hour of the window, by the hour's
    /// number since the epoch.
    hours: BTreeMap<i64, u64>,
    /// How many queries of the window settled each way, by hour.
    results: BTreeMap<i64, BTreeMap<QueryResult, u64>>,
}

/// The number of the hour `at` falls in, counted from the epoch.
fn hour_of(at: Timestamp) -> i64 {
    at.as_second().div_euclid(HOUR)
}

impl Held {
    /// Drops what fell out of the window ending at `now`, and the oldest
    /// records past the capacity.
    fn prune(&mut self, now: Timestamp) {
        let oldest = now.checked_sub(WINDOW).unwrap_or(Timestamp::MIN);
        while self
            .records
            .front()
            .is_some_and(|(at, _)| *at < oldest || self.records.len() > CAPACITY)
        {
            self.records.pop_front();
        }
        let first_hour = hour_of(now).saturating_sub(HOURS.saturating_sub(1));
        self.hours.retain(|hour, _| *hour >= first_hour);
        self.results.retain(|hour, _| *hour >= first_hour);
    }
}

impl QueryLog {
    /// Keeps `record` of a query that arrived `at`.
    pub fn record(&self, at: Timestamp, record: QueryRecord) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let hour = hour_of(at);
        let counted = held.hours.entry(hour).or_default();
        *counted = counted.saturating_add(1);
        let settled = held
            .results
            .entry(hour)
            .or_default()
            .entry(record.result)
            .or_default();
        *settled = settled.saturating_add(1);
        held.records.push_back((at, record));
        held.prune(at);
    }

    /// One page of the records `filter` admits, newest first, and the
    /// summary of the window ending at `now`.
    pub fn listed(
        &self,
        now: Timestamp,
        request: PageRequest,
        filter: &QueryFilter,
    ) -> (Page<QueryRecord>, QuerySummary) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.prune(now);
        let admitted: Vec<QueryRecord> = held
            .records
            .iter()
            .rev()
            .filter(|(_, record)| filter.admits(record))
            .map(|(_, record)| record.clone())
            .collect();
        (Page::of(admitted, request), summary(&held, now))
    }

    /// The record of the query `query_id`, while it is kept.
    pub fn find(&self, now: Timestamp, query_id: &str) -> Option<QueryRecord> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.prune(now);
        held.records
            .iter()
            .rev()
            .find(|(_, record)| record.query_id == query_id)
            .map(|(_, record)| record.clone())
    }
}

/// The summary of what `held` counts in the window ending at `now`.
fn summary(held: &Held, now: Timestamp) -> QuerySummary {
    let last = hour_of(now);
    let first = last.saturating_sub(HOURS.saturating_sub(1));
    let hourly = (first..=last)
        .map(|hour| HourCount {
            hour: Timestamp::from_second(hour.saturating_mul(HOUR))
                .unwrap_or(Timestamp::UNIX_EPOCH)
                .to_string(),
            queries: held.hours.get(&hour).copied().unwrap_or(0),
        })
        .collect();
    let mut results: BTreeMap<QueryResult, u64> =
        QueryResult::ALL.iter().map(|result| (*result, 0)).collect();
    for by_result in held.results.values() {
        for (result, count) in by_result {
            let total = results.entry(*result).or_default();
            *total = total.saturating_add(*count);
        }
    }
    let mut durations: Vec<u64> = held
        .records
        .iter()
        .map(|(_, record)| record.duration_ms)
        .collect();
    durations.sort_unstable();
    let mut stored: BTreeMap<String, u64> = BTreeMap::new();
    for ran in held
        .records
        .iter()
        .filter_map(|(_, record)| record.stored.as_ref())
    {
        let runs = stored.entry(ran.name.clone()).or_default();
        *runs = runs.saturating_add(1);
    }
    QuerySummary {
        queries: held
            .hours
            .values()
            .fold(0, |sum, count| sum.saturating_add(*count)),
        results,
        median_ms: percentile(&durations, 50),
        p95_ms: percentile(&durations, 95),
        hourly,
        stored,
    }
}

/// The nearest-rank `percent`th percentile of the ascending `sorted`, or
/// `None` when it is empty.
fn percentile(sorted: &[u64], percent: usize) -> Option<u64> {
    let rank = sorted.len().saturating_mul(percent).div_ceil(100);
    sorted.get(rank.saturating_sub(1)).copied()
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::operator::PageRequest;
    use ferrofed_operator_api::query::{QueryFilter, QueryRecord, QueryResult, StoredRef};
    use jiff::{SignedDuration, Timestamp};

    use super::{CAPACITY, QueryLog, percentile};

    fn record(id: &str, result: QueryResult, duration_ms: u64) -> QueryRecord {
        QueryRecord {
            query_id: id.to_owned(),
            at: String::new(),
            stored: None,
            aql: None,
            parameters: 0,
            client: None,
            purposes: Vec::new(),
            status: 200,
            code: None,
            result,
            duration_ms,
            budget_ms: 5000,
            rows: 0,
            nodes: Vec::new(),
        }
    }

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).expect("a timestamp")
    }

    #[test]
    fn the_newest_record_is_listed_first_a_page_at_a_time() {
        let log = QueryLog::default();
        for (second, id) in [(0, "a"), (60, "b"), (120, "c")] {
            log.record(at(second), record(id, QueryResult::Complete, 10));
        }
        let (page, summary) = log.listed(
            at(180),
            PageRequest {
                offset: 1,
                limit: 1,
            },
            &QueryFilter::default(),
        );
        let ids: Vec<&str> = page.items.iter().map(|r| r.query_id.as_str()).collect();
        assert_eq!(vec!["b"], ids);
        assert_eq!(3, page.total);
        assert_eq!(3, summary.queries);
        assert_eq!(24, summary.hourly.len());
        assert_eq!(Some(3), summary.hourly.last().map(|hour| hour.queries));
    }

    #[test]
    fn a_record_older_than_the_window_is_dropped() {
        let log = QueryLog::default();
        log.record(at(0), record("old", QueryResult::Partial, 10));
        let later = at(0)
            .checked_add(SignedDuration::from_hours(25))
            .expect("a timestamp");
        log.record(later, record("new", QueryResult::Complete, 10));
        assert_eq!(None, log.find(later, "old"));
        assert!(log.find(later, "new").is_some());
        let (_, summary) = log.listed(later, PageRequest::default(), &QueryFilter::default());
        assert_eq!(1, summary.queries);
        assert_eq!(Some(&0), summary.results.get(&QueryResult::Partial));
    }

    #[test]
    fn the_record_holds_at_most_its_capacity_and_still_counts_every_query() {
        let log = QueryLog::default();
        let count = CAPACITY.saturating_add(5);
        for index in 0..count {
            log.record(at(0), record(&index.to_string(), QueryResult::Complete, 1));
        }
        let (page, summary) = log.listed(at(1), PageRequest::default(), &QueryFilter::default());
        assert_eq!(CAPACITY, usize::try_from(page.total).expect("a count"));
        assert_eq!(
            u64::try_from(count).expect("a count"),
            summary.queries,
            "every query counts"
        );
        assert_eq!(None, log.find(at(1), "0"), "the oldest went first");
    }

    #[test]
    fn the_summary_counts_each_result_and_reads_the_answer_times() {
        let log = QueryLog::default();
        for (index, (result, ms)) in [
            (QueryResult::Complete, 100),
            (QueryResult::Complete, 300),
            (QueryResult::Refused, 5),
            (QueryResult::TimedOut, 5000),
        ]
        .into_iter()
        .enumerate()
        {
            log.record(at(0), record(&index.to_string(), result, ms));
        }
        let (_, summary) = log.listed(at(0), PageRequest::default(), &QueryFilter::default());
        assert_eq!(Some(&2), summary.results.get(&QueryResult::Complete));
        assert_eq!(Some(&0), summary.results.get(&QueryResult::Failed));
        assert_eq!(Some(100), summary.median_ms);
        assert_eq!(Some(5000), summary.p95_ms);
    }

    #[test]
    fn a_filter_selects_the_records_listed_and_leaves_the_summary_whole() {
        let log = QueryLog::default();
        log.record(at(0), record("q-1", QueryResult::Complete, 1));
        log.record(at(0), record("q-2", QueryResult::Refused, 1));
        let filter = QueryFilter {
            result: Some(QueryResult::Refused),
            ..QueryFilter::default()
        };
        let (page, summary) = log.listed(at(0), PageRequest::default(), &filter);
        assert_eq!(1, page.total);
        assert_eq!(2, summary.queries);
    }

    #[test]
    fn the_summary_counts_the_runs_of_each_stored_query_by_name() {
        let log = QueryLog::default();
        for (id, version) in [
            ("q-1", Some("1.0.0")),
            ("q-2", Some("1.1.0")),
            ("q-3", None),
        ] {
            let mut ran = record(id, QueryResult::Complete, 1);
            ran.stored = version.map(|version| StoredRef {
                name: "org.example::vitals".to_owned(),
                version: version.to_owned(),
            });
            log.record(at(0), ran);
        }
        let (_, summary) = log.listed(at(0), PageRequest::default(), &QueryFilter::default());
        assert_eq!(
            vec![("org.example::vitals", 2)],
            summary
                .stored
                .iter()
                .map(|(name, runs)| (name.as_str(), *runs))
                .collect::<Vec<_>>(),
            "both versions count, the ad hoc query does not"
        );
    }

    #[test]
    fn a_percentile_of_nothing_is_none() {
        assert_eq!(None, percentile(&[], 50));
        assert_eq!(Some(7), percentile(&[7], 95));
    }
}
