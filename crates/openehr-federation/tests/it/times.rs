// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! Dates and times of several nodes in one order (#2582): a time with an
//! offset, or of a node whose zone is declared, stands at its instant, a
//! partial date at its first moment, and where the zone of a time is not
//! known the answer says whether its order and its `LIMIT` depend on it
//! (FerroFED's own; ITS-REST 1.1.0, Datetime format: "the local timezone is
//! assumed").
#![cfg(feature = "merge")]

use jiff::tz::TimeZone;
use openehr_federation::aggregate::{Recombination, Recombine};
use openehr_federation::merge::{Disagreement, Merged, NodeAnswer, combine, merge};
use openehr_federation::order::{Direction, ResultOrder, SortKey};
use openehr_its::rest::generated::query::ResultSetRow;
use serde_json::json;

/// Newest first by the date of column 0, cut at `limit`.
fn newest(limit: Option<u64>) -> ResultOrder {
    ResultOrder::new(vec![SortKey::new(0, Direction::Descending)], vec![1], limit).with_dates([0])
}

/// The answer of `endpoint` holding `times`, each with its text as its uid.
fn node(endpoint: &str, times: &[&str]) -> NodeAnswer {
    let rows: Vec<ResultSetRow> = times
        .iter()
        .map(|time| vec![json!(time), json!(format!("{endpoint} {time}"))])
        .collect();
    NodeAnswer::new(endpoint, rows)
}

fn amsterdam() -> TimeZone {
    TimeZone::get("Europe/Amsterdam").expect("a zone of the time zone database")
}

/// The times of `merged`, in its order.
fn times(merged: &Merged) -> Vec<&str> {
    merged
        .rows()
        .iter()
        .filter_map(|row| row.first()?.as_str())
        .collect()
}

fn uncertain(merged: &Merged) -> Vec<&str> {
    merged.uncertain().endpoints().collect()
}

#[test]
fn newer_results_are_not_cut_off_by_times_without_an_offset() {
    let merged = merge(
        vec![
            node("node-a", &["2026-03-02T10:00:00Z", "2026-03-01T10:00:00Z"]),
            node("node-b", &["2024-01-02T10:00:00", "2024-01-01T10:00:00"]),
        ],
        &newest(Some(2)),
    );
    assert_eq!(
        times(&merged),
        ["2026-03-02T10:00:00Z", "2026-03-01T10:00:00Z"],
        "two years apart, no offset puts node-b's times first"
    );
    assert_eq!(
        uncertain(&merged),
        Vec::<&str>::new(),
        "the order is proven"
    );
}

#[test]
fn a_declared_zone_places_a_local_time_at_its_instant() {
    let answers = |zone: Option<TimeZone>| {
        let local = node("node-b", &["2026-07-01T11:30:00"]);
        vec![
            node("node-a", &["2026-07-01T10:00:00Z"]),
            match zone {
                Some(zone) => local.with_time_zone(zone),
                None => local,
            },
        ]
    };
    let placed = merge(answers(Some(amsterdam())), &newest(None));
    assert_eq!(
        times(&placed),
        ["2026-07-01T10:00:00Z", "2026-07-01T11:30:00"],
        "11:30 in Amsterdam in summer is 09:30Z"
    );
    assert!(placed.uncertain().is_empty());

    let unplaced = merge(answers(None), &newest(None));
    assert_eq!(
        uncertain(&unplaced),
        ["node-b"],
        "within a day of each other, the zone decides"
    );
    assert!(
        !unplaced.uncertain().cut(),
        "with no LIMIT no row can be missing"
    );
}

#[test]
fn a_cut_that_depends_on_the_zone_is_said() {
    let answers = || {
        vec![
            node("node-a", &["2026-07-01T10:00:00Z"]),
            node("node-b", &["2026-07-01T11:30:00"]),
        ]
    };
    let merged = merge(answers(), &newest(Some(1)));
    assert_eq!(uncertain(&merged), ["node-b"]);
    assert!(
        merged.uncertain().cut(),
        "the row left out may be the newest"
    );
}

#[test]
fn two_nodes_without_a_zone_are_each_uncertain_against_the_other() {
    let merged = merge(
        vec![
            node("node-a", &["2026-07-01T11:00:00"]),
            node("node-b", &["2026-07-01T12:00:00"]),
        ],
        &newest(None),
    );
    assert_eq!(uncertain(&merged), ["node-a", "node-b"]);

    let alone = merge(
        vec![node(
            "node-a",
            &["2026-07-01T12:00:00", "2026-07-01T11:00:00"],
        )],
        &newest(Some(2)),
    );
    assert!(
        alone.uncertain().is_empty(),
        "one node's local times are in one zone"
    );
}

#[test]
fn a_partial_date_stands_at_its_first_moment() {
    let merged = merge(
        vec![
            node("node-a", &["2026-03-02T10:00:00Z", "2019-05-01T00:00:00Z"]),
            node("node-b", &["2024-05", "2019"]).with_time_zone(TimeZone::UTC),
        ],
        &newest(None),
    );
    assert_eq!(
        times(&merged),
        [
            "2026-03-02T10:00:00Z",
            "2024-05",
            "2019-05-01T00:00:00Z",
            "2019"
        ]
    );
    assert!(merged.uncertain().is_empty());
}

#[test]
fn a_string_column_keeps_a_year_a_string() {
    let order = ResultOrder::new(vec![SortKey::new(0, Direction::Ascending)], vec![1], None);
    let merged = merge(
        vec![node("node-a", &["2019", "1e"]), node("node-b", &["202"])],
        &order,
    );
    assert_eq!(times(&merged), ["1e", "2019", "202"], "by code point");
}

#[test]
fn a_node_that_mixes_both_forms_at_its_cut_is_not_refused_for_it() {
    let merged = merge(
        vec![node(
            "node-a",
            &["2026-07-01T10:00:00Z", "2026-07-01T11:30:00"],
        )],
        &newest(Some(2)),
    );
    assert_eq!(
        merged.refused(),
        [],
        "the node knows its own zone, so its order may be right"
    );
    assert_eq!(uncertain(&merged), ["node-a"]);
}

/// The one cell `MAX` over the date column gives for `nodes`.
fn latest(nodes: Vec<NodeAnswer>) -> Merged {
    let recombination = Recombination::new(vec![Recombine::Max { column: 0 }]).with_dates([0]);
    combine(nodes, &recombination, &ResultOrder::default()).expect("a representable value")
}

#[test]
fn an_extreme_over_partial_dates_is_the_stored_value() {
    let merged = latest(vec![
        node("node-a", &["2019-05-01T00:00:00Z"]),
        node("node-b", &["2024-05"]),
    ]);
    assert_eq!(merged.refused(), []);
    assert_eq!(times(&merged), ["2024-05"], "partial as it was written");
}

#[test]
fn an_extreme_the_zone_decides_is_refused() {
    let merged = latest(vec![
        node("node-a", &["2026-07-01T10:00:00Z"]),
        node("node-b", &["2026-07-01T11:30:00"]),
    ]);
    let refused: Vec<_> = merged
        .refused()
        .iter()
        .map(|refused| (refused.endpoint(), refused.reason()))
        .collect();
    assert_eq!(
        refused,
        [
            ("node-a", Disagreement::AggregateKinds),
            ("node-b", Disagreement::AggregateKinds)
        ],
        "§11.6.3: the result must be exactly correct"
    );
}
