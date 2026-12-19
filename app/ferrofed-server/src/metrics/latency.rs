// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The recent answer times of each member endpoint.
//!
//! The median and the 95th percentile over the last [`WINDOW`] requests the
//! gateway sent an endpoint are what `OPTIONS {base}/` reports as
//! `latency_ms_p50` and `latency_ms_p95` (§7a.2, N30), and what
//! `GET {base}/operator/nodes` reports beside when the endpoint last
//! answered and an hourly series over the last [`SERIES_HOURS`] hours.
//!
//! Every request [`NodeRequests`](crate::metrics::nodes::NodeRequests) times
//! is recorded here too, the ask-all probes and the operator's probes among
//! them, whether or not the metrics surface is on, so the self-description
//! never depends on `[metrics]`. A sample is a duration, whether the node
//! answered, and when, and nothing else: no request, caller or answer
//! reaches it (§5.4.1, N33). The record lives as long as the process,
//! across registry reloads, and holds at most [`WINDOW`] samples and
//! [`SERIES_HOURS`] hours per endpoint id. No specification governs the
//! window, the series or the percentile method: our own design.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use ferrofed_operator_api::nodes::{Hour, LastAnswer, SERIES_HOURS};
use ferrofed_registry::id::EndpointId;
use jiff::Timestamp;

/// How many of an endpoint's most recent requests its percentiles are
/// computed over.
pub const WINDOW: usize = 100;

/// The seconds of one hour of the series.
const HOUR_SECONDS: i64 = 3600;

/// The median and the 95th percentile of an endpoint's recent requests, in
/// whole milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Percentiles {
    /// The median, `latency_ms_p50`.
    pub p50: u64,
    /// The 95th percentile, `latency_ms_p95`.
    pub p95: u64,
}

/// One timed request: how long it took, whether the node answered, and
/// when it ended.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// How long the request took.
    pub elapsed: Duration,
    /// Whether the node answered it, whatever the answer; `false` for a
    /// node that could not be reached or gave no answer in time.
    pub answered: bool,
    /// When the request ended.
    pub at: Timestamp,
}

/// What the record holds of one endpoint.
#[derive(Debug, Default)]
struct Kept {
    /// The last [`WINDOW`] latencies in milliseconds, oldest first.
    recent: VecDeque<u64>,
    /// The last answer.
    last: Option<LastAnswer>,
    /// The hours of the series, oldest first.
    hours: VecDeque<Counted>,
}

/// One hour of the series and the total time of its answered requests,
/// which its mean is taken from.
#[derive(Debug)]
struct Counted {
    /// The hour as the report gives it.
    hour: Hour,
    /// The total milliseconds of its answered requests.
    total_ms: u64,
}

impl Counted {
    /// An hour starting at `start` with no request counted yet.
    const fn starting(start: Timestamp) -> Self {
        Self {
            hour: Hour {
                start,
                answered: 0,
                unanswered: 0,
                mean_ms: None,
                max_ms: None,
            },
            total_ms: 0,
        }
    }

    /// Counts one request: `answered_ms` is its time when the node answered
    /// it.
    fn count(&mut self, answered_ms: Option<u64>) {
        let hour = &mut self.hour;
        let Some(ms) = answered_ms else {
            hour.unanswered = hour.unanswered.saturating_add(1);
            return;
        };
        hour.answered = hour.answered.saturating_add(1);
        hour.max_ms = Some(hour.max_ms.map_or(ms, |max| max.max(ms)));
        self.total_ms = self.total_ms.saturating_add(ms);
        hour.mean_ms = self.total_ms.checked_div(hour.answered);
    }
}

/// The recent answer times of each member endpoint.
#[derive(Debug, Default)]
pub struct Latencies {
    kept: Mutex<BTreeMap<EndpointId, Kept>>,
}

impl Latencies {
    /// Records one request to `endpoint`, dropping the oldest sample once
    /// the window is full and every hour older than the series.
    pub fn record(&self, endpoint: &EndpointId, sample: Sample) {
        let ms = whole_ms(sample.elapsed);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = kept.entry(endpoint.clone()).or_default();
        if kept.recent.len() >= WINDOW {
            kept.recent.pop_front();
        }
        kept.recent.push_back(ms);
        if sample.answered {
            kept.last = Some(LastAnswer {
                at: sample.at,
                latency_ms: ms,
            });
        }
        // NOTE: no specification governs this: our own design; an instant jiff cannot
        // place in an hour is left out of the series and kept in the window.
        let Some(hour) = hour_of(sample.at) else {
            return;
        };
        if kept
            .hours
            .back()
            .is_none_or(|current| current.hour.start != hour)
        {
            kept.hours.push_back(Counted::starting(hour));
        }
        if let Some(current) = kept.hours.back_mut() {
            current.count(sample.answered.then_some(ms));
        }
        let oldest = first_hour(hour);
        while kept
            .hours
            .front()
            .is_some_and(|front| oldest.is_none_or(|oldest| front.hour.start < oldest))
        {
            kept.hours.pop_front();
        }
    }

    /// Returns the percentiles of the recent requests of `endpoints`
    /// together, or `None` when the gateway has sent none of them any
    /// since the process started.
    #[must_use]
    pub fn of<'a>(
        &self,
        endpoints: impl IntoIterator<Item = &'a EndpointId>,
    ) -> Option<Percentiles> {
        let mut sorted: Vec<u64> = {
            let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            endpoints
                .into_iter()
                .filter_map(|endpoint| kept.get(endpoint))
                .flat_map(|kept| kept.recent.iter().copied())
                .collect()
        };
        sorted.sort_unstable();
        Some(Percentiles {
            p50: nearest_rank(&sorted, 50)?,
            p95: nearest_rank(&sorted, 95)?,
        })
    }

    /// Returns the last answer `endpoint` gave, or `None` before it gave
    /// one.
    #[must_use]
    pub fn last_answer(&self, endpoint: &EndpointId) -> Option<LastAnswer> {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(endpoint).and_then(|kept| kept.last)
    }

    /// Returns the hours of `endpoint`'s series that fall in the last
    /// [`SERIES_HOURS`] hours up to `now`, oldest first.
    #[must_use]
    pub fn series(&self, endpoint: &EndpointId, now: Timestamp) -> Vec<Hour> {
        let oldest = hour_of(now).and_then(first_hour);
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.get(endpoint).map_or_else(Vec::new, |kept| {
            kept.hours
                .iter()
                .filter(|counted| oldest.is_some_and(|oldest| counted.hour.start >= oldest))
                .map(|counted| counted.hour)
                .collect()
        })
    }
}

/// `elapsed` in whole milliseconds, saturating at `u64::MAX`.
fn whole_ms(elapsed: Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// The start of the hour `at` falls in, or `None` when jiff cannot hold it.
fn hour_of(at: Timestamp) -> Option<Timestamp> {
    let seconds = at
        .as_second()
        .div_euclid(HOUR_SECONDS)
        .checked_mul(HOUR_SECONDS)?;
    Timestamp::from_second(seconds).ok()
}

/// The first hour of a series whose last hour starts at `hour`, or `None`
/// when jiff cannot hold it.
fn first_hour(hour: Timestamp) -> Option<Timestamp> {
    let back = i64::try_from(SERIES_HOURS)
        .ok()?
        .checked_sub(1)?
        .checked_mul(HOUR_SECONDS)?;
    Timestamp::from_second(hour.as_second().checked_sub(back)?).ok()
}
/// The `percent` percentile of `sorted` by the nearest-rank method: the
/// smallest sample at least `percent` per cent of the samples do not
/// exceed, or `None` for no samples.
// NOTE: no specification governs this: our own design; nearest rank reports a latency that was
// observed, never one interpolated between two requests.
fn nearest_rank(sorted: &[u64], percent: usize) -> Option<u64> {
    let rank = sorted.len().checked_mul(percent)?.div_ceil(100).max(1);
    sorted.get(rank.checked_sub(1)?).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(id: &str) -> EndpointId {
        EndpointId::new(id).expect("a valid endpoint id")
    }

    /// The instant `text` names.
    fn at(text: &str) -> Timestamp {
        text.parse().expect("an RFC 3339 instant")
    }

    /// A request answered in `ms` at a fixed instant.
    fn answered(ms: u64) -> Sample {
        Sample {
            elapsed: Duration::from_millis(ms),
            answered: true,
            at: at("2026-12-19T09:30:00Z"),
        }
    }

    #[test]
    fn an_endpoint_never_asked_has_no_percentiles() {
        let latencies = Latencies::default();
        latencies.record(&endpoint("node_b"), answered(40));
        assert_eq!(None, latencies.of([&endpoint("node_a")]));
    }

    #[test]
    fn one_sample_is_both_percentiles() {
        let latencies = Latencies::default();
        latencies.record(&endpoint("node_a"), answered(42));
        assert_eq!(
            Some(Percentiles { p50: 42, p95: 42 }),
            latencies.of([&endpoint("node_a")])
        );
    }

    #[test]
    fn a_slow_tail_raises_the_95th_percentile_and_not_the_median() {
        let latencies = Latencies::default();
        let node = endpoint("node_a");
        for _ in 0..90 {
            latencies.record(&node, answered(20));
        }
        for _ in 0..10 {
            latencies.record(&node, answered(3000));
        }
        assert_eq!(
            Some(Percentiles { p50: 20, p95: 3000 }),
            latencies.of([&node])
        );
    }

    #[test]
    fn the_window_keeps_only_the_most_recent_requests() {
        let latencies = Latencies::default();
        let node = endpoint("node_a");
        for _ in 0..WINDOW {
            latencies.record(&node, answered(5000));
        }
        for _ in 0..WINDOW {
            latencies.record(&node, answered(30));
        }
        assert_eq!(
            Some(Percentiles { p50: 30, p95: 30 }),
            latencies.of([&node])
        );
    }

    #[test]
    fn nearest_rank_picks_an_observed_sample() {
        let sorted: Vec<u64> = (1..=20).collect();
        assert_eq!(Some(10), nearest_rank(&sorted, 50));
        assert_eq!(Some(19), nearest_rank(&sorted, 95));
        assert_eq!(None, nearest_rank(&[], 50));
    }

    #[test]
    fn the_percentiles_of_several_endpoints_are_taken_over_their_requests_together() {
        let latencies = Latencies::default();
        let (a, b) = (endpoint("node_a"), endpoint("node_b"));
        latencies.record(&a, answered(10));
        latencies.record(&b, answered(30));
        latencies.record(&b, answered(50));
        assert_eq!(
            Some(Percentiles { p50: 30, p95: 50 }),
            latencies.of([&a, &b])
        );
    }

    #[test]
    fn the_last_answer_is_the_last_request_the_node_answered() {
        let latencies = Latencies::default();
        let node = endpoint("node_a");
        assert_eq!(None, latencies.last_answer(&node));
        latencies.record(&node, answered(120));
        latencies.record(
            &node,
            Sample {
                elapsed: Duration::from_millis(2000),
                answered: false,
                at: at("2026-12-19T09:45:00Z"),
            },
        );
        assert_eq!(
            Some(LastAnswer {
                at: at("2026-12-19T09:30:00Z"),
                latency_ms: 120,
            }),
            latencies.last_answer(&node),
            "a request with no answer leaves the last answer as it was"
        );
    }

    #[test]
    fn an_hour_counts_its_answered_and_unanswered_requests_apart() {
        let latencies = Latencies::default();
        let node = endpoint("node_a");
        for (ms, answered, minute) in [(100, true, "05"), (300, true, "20"), (2000, false, "40")] {
            latencies.record(
                &node,
                Sample {
                    elapsed: Duration::from_millis(ms),
                    answered,
                    at: at(&format!("2026-12-19T09:{minute}:00Z")),
                },
            );
        }
        assert_eq!(
            vec![Hour {
                start: at("2026-12-19T09:00:00Z"),
                answered: 2,
                unanswered: 1,
                mean_ms: Some(200),
                max_ms: Some(300),
            }],
            latencies.series(&node, at("2026-12-19T09:59:00Z"))
        );
    }

    #[test]
    fn the_series_keeps_the_last_24_hours_and_drops_older_ones() {
        let latencies = Latencies::default();
        let node = endpoint("node_a");
        let first = at("2026-12-18T00:10:00Z");
        for hour in 0..30_i64 {
            latencies.record(
                &node,
                Sample {
                    elapsed: Duration::from_millis(50),
                    answered: true,
                    at: Timestamp::from_second(first.as_second() + hour * HOUR_SECONDS)
                        .expect("an instant jiff holds"),
                },
            );
        }
        let now = at("2026-12-19T05:30:00Z");
        let series = latencies.series(&node, now);
        assert_eq!(SERIES_HOURS, series.len());
        assert_eq!(
            Some(at("2026-12-18T06:00:00Z")),
            series.first().map(|hour| hour.start)
        );
        assert_eq!(
            Some(at("2026-12-19T05:00:00Z")),
            series.last().map(|hour| hour.start)
        );
        assert!(
            latencies
                .series(&node, at("2026-12-20T06:00:00Z"))
                .is_empty(),
            "a day later every hour is past"
        );
    }
}
