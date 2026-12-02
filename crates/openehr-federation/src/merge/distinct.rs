// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `SELECT DISTINCT` at the Tier (N13, CP-8).
//!
//! A row is a duplicate when another row has the same value in every column
//! the client selected (AQL 1.1.0 §DISTINCT), the ENDPOINT attributes the
//! gateway adds among them (§9.3), so rows of two endpoints whose attributes
//! differ are two values. Each node removed its own
//! duplicates; the Tier removes the ones across nodes. Two cells hold the same
//! value when the Tier comparator puts neither before the other (no
//! specification governs it: our own design): numbers by value, so `2` and
//! `2.0` are one value; date-times by instant and then as written, so two
//! spellings of one instant stay two values, and a zoned and an unzoned
//! date-time never meet; data values by `openehr-rm`'s `less_than` and then
//! by canonical JSON, members in key order.
//!
//! Of the rows equal under DISTINCT, the one first in the Tier order is kept:
//! the first under the `ORDER BY` keys, then by `endpoint_id`. Its cells and
//! the node it came from are the ones the answer carries.

use std::cmp::Ordering;

use super::cell::Cell;
use super::compare::cmp_cell;

/// The Tier order of two DISTINCT tuples, `Equal` exactly when the rows are
/// duplicates.
fn cmp_tuple(a: &[Cell], b: &[Cell]) -> Ordering {
    a.iter()
        .zip(b)
        .map(|(x, y)| cmp_cell(x, y))
        .find(|ordering| *ordering != Ordering::Equal)
        .unwrap_or_else(|| a.len().cmp(&b.len()))
}

/// The positions of `tuples` sorted by value, ties kept in their given order.
fn by_value(tuples: &[&[Cell]]) -> Vec<usize> {
    let mut positions: Vec<usize> = (0..tuples.len()).collect();
    positions.sort_by(|x, y| match (tuples.get(*x), tuples.get(*y)) {
        (Some(a), Some(b)) => cmp_tuple(a, b),
        _ => Ordering::Equal,
    });
    positions
}

/// Whether two of `tuples` are duplicates under the Tier equality.
pub(super) fn has_duplicates(tuples: &[&[Cell]]) -> bool {
    by_value(tuples).windows(2).any(|pair| match pair {
        [x, y] => match (tuples.get(*x), tuples.get(*y)) {
            (Some(a), Some(b)) => cmp_tuple(a, b) == Ordering::Equal,
            _ => false,
        },
        _ => false,
    })
}

/// Keeps the first row of every set of duplicates, `rows` being in the Tier
/// order, and returns the kept rows in that order, each having absorbed its
/// duplicates through `absorb`.
///
/// The result is what DISTINCT and then `ORDER BY` give, because the copies
/// of one value are ordered among themselves by the same Tier order that
/// picks the kept one. Collapsing again changes nothing. `absorb` sees every
/// duplicate once, after the row it collapses into, which is how a kept row
/// learns every endpoint that contributed its value (§9.5.1).
pub(super) fn collapse<T>(
    rows: Vec<T>,
    tuple: impl Fn(&T) -> &[Cell],
    mut absorb: impl FnMut(&mut T, T),
) -> Vec<T> {
    let tuples: Vec<&[Cell]> = rows.iter().map(&tuple).collect();
    let mut leader: Vec<usize> = (0..rows.len()).collect();
    let mut kept: Option<(usize, &[Cell])> = None;
    for position in by_value(&tuples) {
        let Some(current) = tuples.get(position).copied() else {
            continue;
        };
        match kept {
            Some((first, value)) if cmp_tuple(value, current) == Ordering::Equal => {
                if let Some(slot) = leader.get_mut(position) {
                    *slot = first;
                }
            }
            _ => kept = Some((position, current)),
        }
    }
    let mut out: Vec<T> = Vec::new();
    let mut placed: Vec<Option<usize>> = vec![None; leader.len()];
    for (position, row) in rows.into_iter().enumerate() {
        let first = leader.get(position).copied().unwrap_or(position);
        match placed.get(first).copied().flatten() {
            Some(index) if first != position => {
                if let Some(into) = out.get_mut(index) {
                    absorb(into, row);
                }
            }
            _ => {
                if let Some(slot) = placed.get_mut(position) {
                    *slot = Some(out.len());
                }
                out.push(row);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{collapse, has_duplicates};
    use crate::merge::cell::{Cell, decode};
    use serde_json::json;

    #[test]
    fn the_first_copy_in_the_given_order_is_kept() {
        let rows = vec![
            ("b", vec![decode(&json!(2))]),
            ("a", vec![decode(&json!(1))]),
            ("c", vec![decode(&json!(2.0))]),
        ];
        let kept: Vec<&str> = collapse(rows, |(_, tuple)| tuple, |_, _| {})
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(kept, ["b", "a"], "2 and 2.0 are one value, b is first");
    }

    #[test]
    fn a_kept_row_absorbs_each_of_its_duplicates_once() {
        let rows = vec![
            (vec!["b"], vec![decode(&json!(2))]),
            (vec!["a"], vec![decode(&json!(1))]),
            (vec!["c"], vec![decode(&json!(2.0))]),
            (vec!["d"], vec![decode(&json!(2))]),
        ];
        let kept: Vec<Vec<&str>> = collapse(
            rows,
            |(_, tuple)| tuple,
            |kept, (names, _)| kept.0.extend(names),
        )
        .into_iter()
        .map(|(names, _)| names)
        .collect();
        assert_eq!(kept, [vec!["b", "c", "d"], vec!["a"]]);
    }

    #[test]
    fn an_empty_tuple_leaves_one_row() {
        let rows: Vec<Vec<Cell>> = vec![Vec::new(), Vec::new()];
        assert_eq!(collapse(rows, Vec::as_slice, |_, _| {}).len(), 1);
    }

    #[test]
    fn duplicates_are_found_wherever_they_sit() {
        let tuples = [
            vec![decode(&json!(1))],
            vec![decode(&json!(3))],
            vec![decode(&json!(1.0))],
        ];
        let borrowed: Vec<&[Cell]> = tuples.iter().map(Vec::as_slice).collect();
        assert!(has_duplicates(&borrowed));
        assert!(!has_duplicates(borrowed.get(..2).unwrap_or_default()));
    }
}
