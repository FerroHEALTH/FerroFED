// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The 24-hour window a replica's own records keep for the operator surface.
//!
//! It holds the records of the window, at most a capacity of them and the oldest
//! dropped first, and hourly counts beside them, so a burst past the
//! capacity still counts every event. The query record
//! ([`crate::query_log`]) and the consent record ([`crate::consent_log`])
//! keep theirs in it. No specification governs the window: our own design.

use std::collections::{BTreeMap, VecDeque};

use jiff::{SignedDuration, Timestamp};

/// How long a record is kept, and the window the counts cover.
pub const WINDOW: SignedDuration = SignedDuration::from_hours(24);

/// The seconds of one hour.
const HOUR: i64 = 3600;

/// How many hours the counts cover.
const HOURS: i64 = 24;

/// The number of the hour `at` falls in, counted from the epoch.
fn hour_of(at: Timestamp) -> i64 {
    at.as_second().div_euclid(HOUR)
}

/// The number of the first hour of the window ending at `now`.
fn first_hour(now: Timestamp) -> i64 {
    hour_of(now).saturating_sub(HOURS.saturating_sub(1))
}

/// The records of the window, oldest first, at most `CAPACITY` of them.
#[derive(Debug)]
pub struct Kept<R, const CAPACITY: usize> {
    records: VecDeque<(Timestamp, R)>,
}

impl<R, const CAPACITY: usize> Default for Kept<R, CAPACITY> {
    fn default() -> Self {
        Self {
            records: VecDeque::new(),
        }
    }
}

impl<R, const CAPACITY: usize> Kept<R, CAPACITY> {
    /// Keeps `record`, made `at`, and drops what that pushes out.
    pub fn push(&mut self, at: Timestamp, record: R) {
        self.records.push_back((at, record));
        self.prune(at);
    }

    /// Drops the records older than the window ending at `now`, and the
    /// oldest past the capacity.
    pub fn prune(&mut self, now: Timestamp) {
        let oldest = now.checked_sub(WINDOW).unwrap_or(Timestamp::MIN);
        while self
            .records
            .front()
            .is_some_and(|(at, _)| *at < oldest || self.records.len() > CAPACITY)
        {
            self.records.pop_front();
        }
    }

    /// The records, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &R> {
        self.records.iter().rev().map(|(_, record)| record)
    }
}

/// The counts of the window by hour and by key.
#[derive(Debug)]
pub struct Hourly<K> {
    counts: BTreeMap<i64, BTreeMap<K, u64>>,
}

impl<K> Default for Hourly<K> {
    fn default() -> Self {
        Self {
            counts: BTreeMap::new(),
        }
    }
}

impl<K: Ord + Copy> Hourly<K> {
    /// Counts `count` of `key` in the hour `at` falls in, and drops the
    /// hours that fell out of the window ending `at`.
    pub fn add(&mut self, at: Timestamp, key: K, count: u64) {
        let counted = self
            .counts
            .entry(hour_of(at))
            .or_default()
            .entry(key)
            .or_default();
        *counted = counted.saturating_add(count);
        self.prune(at);
    }

    /// Drops the hours that fell out of the window ending at `now`.
    pub fn prune(&mut self, now: Timestamp) {
        let first = first_hour(now);
        self.counts.retain(|hour, _| *hour >= first);
    }

    /// The count of each key over the window.
    #[must_use]
    pub fn totals(&self) -> BTreeMap<K, u64> {
        let mut totals = BTreeMap::new();
        for by_key in self.counts.values() {
            for (key, count) in by_key {
                let total: &mut u64 = totals.entry(*key).or_default();
                *total = total.saturating_add(*count);
            }
        }
        totals
    }

    /// The count of every key together in each hour of the window ending at
    /// `now`, oldest first, the current hour last: 24 hours, each named by
    /// its start.
    #[must_use]
    pub fn per_hour(&self, now: Timestamp) -> Vec<(Timestamp, u64)> {
        (first_hour(now)..=hour_of(now))
            .map(|hour| {
                let start = Timestamp::from_second(hour.saturating_mul(HOUR))
                    .unwrap_or(Timestamp::UNIX_EPOCH);
                let count = self.counts.get(&hour).map_or(0, |by_key| {
                    by_key
                        .values()
                        .fold(0_u64, |sum, count| sum.saturating_add(*count))
                });
                (start, count)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use jiff::{SignedDuration, Timestamp};

    use super::{Hourly, Kept};

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(seconds).expect("a timestamp")
    }

    #[test]
    fn kept_drops_the_oldest_past_the_capacity_and_the_window() {
        let mut kept: Kept<&str, 2> = Kept::default();
        kept.push(at(0), "a");
        kept.push(at(60), "b");
        kept.push(at(120), "c");
        assert_eq!(
            vec!["c", "b"],
            kept.newest_first().copied().collect::<Vec<_>>()
        );
        let later = at(120)
            .checked_add(SignedDuration::from_hours(25))
            .expect("a timestamp");
        kept.prune(later);
        assert_eq!(0, kept.newest_first().count());
    }

    #[test]
    fn hourly_counts_each_key_and_every_hour_of_the_window() {
        let mut hourly: Hourly<u8> = Hourly::default();
        hourly.add(at(0), 1, 2);
        hourly.add(at(3600), 2, 3);
        assert_eq!(Some(&2), hourly.totals().get(&1));
        let hours = hourly.per_hour(at(3600));
        assert_eq!(24, hours.len());
        assert_eq!(Some(&(at(3600), 3)), hours.last());
        let later = at(0)
            .checked_add(SignedDuration::from_hours(25))
            .expect("a timestamp");
        hourly.add(later, 1, 1);
        assert_eq!(Some(&1), hourly.totals().get(&1));
        assert_eq!(None, hourly.totals().get(&2));
    }
}
