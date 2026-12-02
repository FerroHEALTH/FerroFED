// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! `meta.federation.row_endpoints[]` (§9.5.1, N45, CP-42): one non-empty
//! entry per row, index-aligned with `rows` after the Tier's `ORDER BY` and
//! `LIMIT`, every contributor of a merged row once in the order of
//! `endpoints[]`, the surviving copy after dedup, and `[]` with no rows; the
//! wire type refuses an entry that breaks any of it.

use openehr_federation::envelope;
use openehr_federation::error::WireError;
use openehr_federation::id::EndpointId;
use openehr_federation::meta::FederationMeta;
use openehr_federation::outcome::{EndpointOutcome, ErrorDetail, Outcome};

use crate::support::{RESULT_SET_SCHEMA, validate_text};

fn id(text: &str) -> EndpointId {
    EndpointId::new(text).expect("a registry id")
}

fn ids(texts: &[&str]) -> Vec<EndpointId> {
    texts.iter().map(|text| id(text)).collect()
}

/// `node_1` and `node_2` answered, `node_3` timed out, reported in that
/// order.
fn record() -> FederationMeta {
    let active = |name: &str| EndpointOutcome::new(id(name), Outcome::Active { latency_ms: 5 });
    FederationMeta::new(vec![
        active("node_1"),
        active("node_2"),
        EndpointOutcome::new(
            id("node_3"),
            Outcome::TimeOut {
                latency_ms: 900,
                error: ErrorDetail::Text("late".to_owned()),
            },
        ),
    ])
    .expect("three distinct endpoints")
}

#[test]
fn a_record_with_no_rows_attributes_none_and_still_carries_the_member() {
    let text = serde_json::to_string(&record()).expect("encodes");
    assert!(text.contains(r#""row_endpoints":[]"#), "{text}");
}

#[test]
fn a_merged_row_lists_each_contributor_once_in_the_order_of_endpoints() {
    let federation = record()
        .with_row_endpoints(vec![ids(&["node_2"]), ids(&["node_2", "node_1", "node_2"])])
        .expect("every value is reported");
    assert_eq!(
        federation.row_endpoints(),
        [ids(&["node_2"]), ids(&["node_1", "node_2"])]
    );
}

#[test]
fn an_entry_naming_no_endpoint_is_refused() {
    let refused = record().with_row_endpoints(vec![ids(&["node_1"]), Vec::new()]);
    assert!(
        matches!(refused, Err(WireError::RowWithoutEndpoint { row: 1 })),
        "{refused:?}"
    );
}

#[test]
fn an_entry_naming_an_endpoint_endpoints_does_not_report_is_refused() {
    let refused = record().with_row_endpoints(vec![ids(&["node_9"])]);
    assert!(
        matches!(&refused, Err(WireError::RowEndpointUnreported { row: 0, id }) if id == "node_9"),
        "{refused:?}"
    );
}

#[test]
fn the_reader_requires_the_member_and_refuses_another_order() {
    let endpoints = r#"[{"id":"node_1","status":"active","latency_ms":5},{"id":"node_2","status":"active","latency_ms":5}]"#;
    let absent = format!(r#"{{"complete":true,"endpoints":{endpoints}}}"#);
    let refused = serde_json::from_str::<FederationMeta>(&absent).expect_err("required");
    assert!(refused.to_string().contains("row_endpoints"), "{refused}");
    for entries in [
        r#"[["node_2","node_1"]]"#,
        r#"[["node_1","node_1"]]"#,
        "[[]]",
        r#"[["node_9"]]"#,
    ] {
        let text =
            format!(r#"{{"complete":true,"endpoints":{endpoints},"row_endpoints":{entries}}}"#);
        assert!(
            serde_json::from_str::<FederationMeta>(&text).is_err(),
            "{entries} is refused"
        );
    }
    let text = format!(
        r#"{{"complete":true,"endpoints":{endpoints},"row_endpoints":[["node_1","node_2"],["node_2"]]}}"#
    );
    let read: FederationMeta = serde_json::from_str(&text).expect("a conformant record");
    assert_eq!(
        read.row_endpoints(),
        [ids(&["node_1", "node_2"]), ids(&["node_2"])]
    );
}

#[test]
fn the_attribution_must_have_one_entry_per_row() {
    let federation = record()
        .with_row_endpoints(vec![ids(&["node_1"]), ids(&["node_2"])])
        .expect("reported");
    assert!(envelope::aligned(&federation, 2).is_ok());
    let refused = envelope::aligned(&federation, 3);
    assert!(
        matches!(
            refused,
            Err(WireError::RowEndpointsMisaligned {
                rows: 3,
                entries: 2
            })
        ),
        "{refused:?}"
    );
}

#[test]
fn clearing_the_attribution_leaves_the_record_of_an_answer_with_no_rows() {
    let mut federation = record()
        .with_row_endpoints(vec![ids(&["node_1"])])
        .expect("reported");
    federation.clear_row_endpoints();
    assert_eq!(federation.row_endpoints(), Vec::<Vec<EndpointId>>::new());
    assert!(envelope::aligned(&federation, 0).is_ok());
}

#[test]
fn an_attributed_envelope_validates_against_the_vendored_schema() {
    let federation = record()
        .with_row_endpoints(vec![ids(&["node_1"]), ids(&["node_1", "node_2"])])
        .expect("reported");
    let text = format!(
        r##"{{"q":"SELECT c/uid/value FROM EHR e CONTAINS COMPOSITION c","columns":[{{"name":"#0","path":"c/uid/value"}}],"rows":[["a"],["b"]],"meta":{{"federation":{}}}}}"##,
        serde_json::to_string(&federation).expect("encodes")
    );
    validate_text(RESULT_SET_SCHEMA, &text).expect("valid under 1.1.0");
    let without = r#"{"q":"SELECT 1","columns":[],"rows":[],"meta":{"federation":{"complete":true,"endpoints":[]}}}"#;
    assert!(
        validate_text(RESULT_SET_SCHEMA, without).is_err(),
        "the schema requires row_endpoints"
    );
}

#[cfg(feature = "merge")]
mod merged {
    //! The attribution the merge computes, for each shape of CP-42 (Track 1
    //! of `testing.adoc`).

    use openehr_federation::aggregate::{Recombination, Recombine};
    use openehr_federation::merge::{Merged, NodeAnswer, combine, merge};
    use openehr_federation::order::{Direction, ResultOrder, SortKey};
    use serde_json::json;

    fn attribution(merged: &Merged) -> Vec<Vec<&str>> {
        merged
            .row_endpoints()
            .iter()
            .map(|entry| entry.iter().map(String::as_str).collect())
            .collect()
    }

    #[test]
    fn a_plain_fan_out_attributes_every_row_to_its_node() {
        let order = ResultOrder::new(Vec::new(), Vec::new(), None);
        let merged = merge(
            vec![
                NodeAnswer::new("node_2", vec![vec![json!("b1")]]),
                NodeAnswer::new("node_1", vec![vec![json!("a1")], vec![json!("a2")]]),
            ],
            &order,
        );
        assert_eq!(merged.rows().len(), merged.row_endpoints().len());
        assert_eq!(
            attribution(&merged),
            [vec!["node_1"], vec!["node_1"], vec!["node_2"]]
        );
    }

    #[test]
    fn the_attribution_follows_the_rows_after_order_by_and_limit() {
        let order = ResultOrder::new(
            vec![SortKey::new(0, Direction::Ascending)],
            vec![1],
            Some(3),
        );
        let merged = merge(
            vec![
                NodeAnswer::new(
                    "node_1",
                    vec![
                        vec![json!(1), json!("a1")],
                        vec![json!(4), json!("a2")],
                        vec![json!(5), json!("a3")],
                    ],
                ),
                NodeAnswer::new(
                    "node_2",
                    vec![
                        vec![json!(2), json!("b1")],
                        vec![json!(3), json!("b2")],
                        vec![json!(6), json!("b3")],
                    ],
                ),
            ],
            &order,
        );
        assert!(merged.refused().is_empty(), "{:?}", merged.refused());
        assert_eq!(
            merged.rows(),
            [
                vec![json!(1), json!("a1")],
                vec![json!(2), json!("b1")],
                vec![json!(3), json!("b2")],
            ]
        );
        assert_eq!(
            attribution(&merged),
            [vec!["node_1"], vec!["node_2"], vec!["node_2"]]
        );
    }

    #[test]
    fn a_distinct_row_two_nodes_returned_lists_both() {
        let order = ResultOrder::new(vec![SortKey::new(0, Direction::Ascending)], vec![0], None)
            .with_distinct(vec![0]);
        let merged = merge(
            vec![
                NodeAnswer::new("node_2", vec![vec![json!("shared")], vec![json!("two")]]),
                NodeAnswer::new("node_1", vec![vec![json!("one")], vec![json!("shared")]]),
            ],
            &order,
        );
        assert!(merged.refused().is_empty(), "{:?}", merged.refused());
        assert_eq!(
            merged.rows(),
            [
                vec![json!("one")],
                vec![json!("shared")],
                vec![json!("two")]
            ]
        );
        assert_eq!(
            attribution(&merged),
            [vec!["node_1"], vec!["node_1", "node_2"], vec!["node_2"]]
        );
    }

    #[test]
    fn a_decomposed_count_lists_every_node_it_recombines() {
        let recombination = Recombination::new(vec![Recombine::Count { column: 0 }]);
        let order = ResultOrder::new(Vec::new(), Vec::new(), None);
        let merged = combine(
            vec![
                NodeAnswer::new("node_2", vec![vec![json!(0)]]),
                NodeAnswer::new("node_1", vec![vec![json!(3)]]),
            ],
            &recombination,
            &order,
        )
        .expect("a count recombines exactly");
        assert_eq!(merged.rows(), [vec![json!(3)]]);
        assert_eq!(attribution(&merged), [vec!["node_1", "node_2"]]);
    }

    #[test]
    fn a_deduplicated_row_names_the_surviving_copy_only() {
        let uid = "8849a2f0-1d3c-4e5f-9a7b-000000000001::cdr1.example.org::1";
        let order = ResultOrder::new(Vec::new(), Vec::new(), None).with_version_key(0);
        let merged = merge(
            vec![
                NodeAnswer::new("node_0", vec![vec![json!(uid), json!("copy")]])
                    .with_system_id("cdr0.example.org"),
                NodeAnswer::new("node_1", vec![vec![json!(uid), json!("original")]])
                    .with_system_id("cdr1.example.org"),
            ],
            &order,
        );
        assert!(merged.refused().is_empty(), "{:?}", merged.refused());
        assert_eq!(merged.rows(), [vec![json!(uid), json!("original")]]);
        assert_eq!(attribution(&merged), [vec!["node_1"]]);
        assert_eq!(merged.suppressed().endpoints(), ["node_0"]);
    }
}
