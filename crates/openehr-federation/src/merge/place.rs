// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Where a date or a time stands among the instants of a federated answer,
//! and whether the order of the answer depends on a zone nobody stated
//! (#2582). No specification governs this: our own design.
//!
//! - A value with an offset is one instant.
//! - A value without one is local to its node (ITS-REST 1.1.0, Datetime
//!   format: "the local timezone is assumed"). With the node's zone declared
//!   it is one instant, or the two an hour the clocks change by leaves open.
//!   Without it, it is somewhere in the 26 hours the offsets of the world
//!   span, and it is placed as if it were UTC.
//! - A partial date is placed at its first moment, as `2024` is at the start
//!   of 1 January.
//!
//! Two values whose spans overlap have no order the gateway can prove, unless
//! one node wrote both without an offset. [`uncertain`] finds whether any
//! such pair touches the rows of the answer.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};

use super::cell::{Cell, Temporal};
use super::compare::cmp_cell;
use super::decode::Placed;
use crate::order::{Direction, ResultOrder};

/// The nanoseconds of an hour.
const HOUR: i128 = 3_600_000_000_000;

/// The greatest offset ahead of UTC in use, `+14:00`.
const AHEAD: i128 = 14 * HOUR;

/// The greatest offset behind UTC in use, `-12:00`.
const BEHIND: i128 = 12 * HOUR;

/// The span a local time of `local` nanoseconds lies in when nobody stated
/// its zone.
pub(super) fn anywhere(local: i128) -> (i128, i128) {
    (local.saturating_sub(AHEAD), local.saturating_add(BEHIND))
}

/// `cell` with a time without an offset placed in the time zone `zone` of
/// the node that wrote it; any other cell, and one of a node with no zone,
/// as it is.
pub(super) fn in_zone(cell: Cell, zone: Option<&TimeZone>) -> Cell {
    match (cell, zone) {
        (Cell::Temporal(local), Some(zone)) if !local.zoned => {
            Cell::Temporal(match offsets(local.nanos, zone) {
                Some((first, second)) => {
                    let at = |offset: Offset| {
                        let shift = i128::from(offset.seconds()).saturating_mul(1_000_000_000);
                        local.nanos.saturating_sub(shift)
                    };
                    let (one, other) = (at(first), at(second));
                    let earliest = one.min(other);
                    Temporal {
                        nanos: earliest,
                        earliest,
                        latest: one.max(other),
                        ..local
                    }
                }
                // NOTE: a time jiff cannot hold (a year past 9999) has no offset to look up, so
                // it keeps the span of a time in no known zone.
                None => local,
            })
        }
        (other, _) => other,
    }
}

/// The offsets `zone` had at the local time of `local` nanoseconds: one
/// twice, or the two around a change of the clocks.
fn offsets(local: i128, zone: &TimeZone) -> Option<(Offset, Offset)> {
    let read_as_utc = Timestamp::from_nanosecond(local).ok()?;
    let written = TimeZone::UTC.to_datetime(read_as_utc);
    Some(match zone.to_ambiguous_timestamp(written).offset() {
        AmbiguousOffset::Unambiguous { offset } => (offset, offset),
        AmbiguousOffset::Gap { before, after } | AmbiguousOffset::Fold { before, after } => {
            (before, after)
        }
    })
}

/// Whether `value` is one known instant.
fn known(value: &Temporal) -> bool {
    value.earliest == value.latest
}

/// Whether the spans of `a` and `b` overlap, at least one of them no known
/// instant, so that which of the two comes first cannot be proven.
pub(super) fn overlap(a: &Temporal, b: &Temporal) -> bool {
    !(known(a) && known(b)) && a.earliest <= b.latest && b.earliest <= a.latest
}

/// Whether one node's own rows can carry `a` and `b` in either order: one is
/// a known instant, the other is not, and their spans overlap.
///
/// Two times one node wrote without an offset are in one zone, so their local
/// times order them.
pub(super) fn either_way(a: &Cell, b: &Cell) -> bool {
    match (a, b) {
        (Cell::Temporal(a), Cell::Temporal(b)) => known(a) != known(b) && overlap(a, b),
        _ => false,
    }
}

/// What the order of an answer leaves unproven, because a node wrote times
/// without an offset and no zone is declared for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uncertain {
    endpoints: BTreeSet<String>,
    cut: bool,
}

impl Uncertain {
    /// The endpoints whose times the order depends on, in endpoint order;
    /// empty when the order is certain.
    pub fn endpoints(&self) -> impl Iterator<Item = &str> {
        self.endpoints.iter().map(String::as_str)
    }

    /// Whether the order is certain.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.endpoints.is_empty()
    }

    /// Whether a row the `LIMIT` or the `OFFSET` left out may belong to the
    /// answer in place of one it holds.
    #[must_use]
    pub fn cut(&self) -> bool {
        self.cut
    }
}

/// The greatest `latest` seen of one writer's values, inside the answer and
/// outside it.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    inside: Option<i128>,
    outside: Option<i128>,
}

/// What the order of `rows`, sorted under `order` and not yet cut, leaves
/// unproven about the rows the `LIMIT` and the `OFFSET` keep.
///
/// Each date key is read within the rows that tie on every key before it.
/// Read in ascending order, a value is unproven against an earlier one of
/// another writer that may lie after its first moment. The writers are the
/// nodes, each for the times it wrote without an offset, and one for every
/// known instant.
pub(super) fn uncertain(rows: &[Placed], order: &ResultOrder) -> Uncertain {
    let mut found = Uncertain::default();
    let first = usize::try_from(order.offset()).unwrap_or(usize::MAX);
    let past = order.limit().map_or(usize::MAX, |limit| {
        usize::try_from(limit).unwrap_or(usize::MAX)
    });
    for (position, key) in order.keys().iter().enumerate() {
        let tied = |a: &Placed, b: &Placed| {
            a.1.keys
                .iter()
                .zip(&b.1.keys)
                .take(position)
                .all(|(x, y)| cmp_cell(x, y).is_eq())
        };
        let mut start = 0_usize;
        for run in rows.chunk_by(tied) {
            let numbered = run.iter().enumerate().map(|(index, row)| {
                let place = start.saturating_add(index);
                (row, (first..past).contains(&place))
            });
            match key.direction() {
                Direction::Ascending => read(numbered, position, &mut found),
                Direction::Descending => read(numbered.rev(), position, &mut found),
            }
            start = start.saturating_add(run.len());
        }
    }
    found
}

/// Reads `rows`, ascending on the key at `position`, each with whether the
/// answer keeps it, and adds what is unproven to `found`.
fn read<'a>(
    rows: impl Iterator<Item = (&'a Placed, bool)>,
    position: usize,
    found: &mut Uncertain,
) {
    let mut writers: BTreeMap<Option<&str>, Seen> = BTreeMap::new();
    for ((endpoint, row, _), inside) in rows {
        let Some(Cell::Temporal(value)) = row.keys.get(position) else {
            continue;
        };
        let writer = (!known(value)).then_some(&**endpoint);
        for (other, seen) in &writers {
            if *other == writer {
                continue;
            }
            let reaches = |latest: Option<i128>| latest.is_some_and(|at| at >= value.earliest);
            let (with_inside, with_outside) = (reaches(seen.inside), reaches(seen.outside));
            if with_inside || (inside && with_outside) {
                found
                    .endpoints
                    .extend([writer, *other].into_iter().flatten().map(str::to_owned));
                found.cut |= if inside { with_outside } else { with_inside };
            }
        }
        let seen = writers.entry(writer).or_default();
        let latest = if inside {
            &mut seen.inside
        } else {
            &mut seen.outside
        };
        *latest = Some(latest.map_or(value.latest, |at| at.max(value.latest)));
    }
}
