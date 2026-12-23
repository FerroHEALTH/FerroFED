// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The integrity incidents as the Integrity page and the Overview draw them.
//!
//! Read from `GET {base}/operator/incidents`: the incidents the replica
//! keeps, the clears the operator made, and each kind's count since the
//! replica started. An incident is an event the gateway never withdraws, so
//! one is open until a clear names it among the incidents it resolved, and
//! the resolved ones are the clears. An incident is shown by its number,
//! kind, time and the members and routing ids it names, never by its
//! `ehr_id` or its description, which can carry one (§5.4.1, N33). No
//! specification governs the console's model: our own design.

use ferrofed_operator_api::operator::{
    ClearedEhrId, HeldBefore, IncidentReport, RecordedClear, RecordedIncident,
};
use ferrofed_operator_api::revision::Author;
use serde::{Deserialize, Serialize};

/// The kinds of incident a clear resolves: those about an `ehr_id`.
const CLEARABLE: [&str; 2] = ["EhrIdCollision", "IndexInsertCollision"];

/// One incident the replica keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Incident {
    /// Its number among the replica's incidents, by which it is cleared.
    pub sequence: u64,
    /// Its kind, such as `EhrIdCollision`, which the page names in words.
    pub kind: String,
    /// When it was emitted, RFC 3339.
    pub at: String,
    /// The nodes it names.
    pub nodes: Vec<String>,
    /// The endpoints it names.
    pub endpoints: Vec<String>,
    /// The `creating_system_id` a routing conflict is about.
    pub creating_system_id: Option<String>,
    /// How the gateway found an `ehr_id` collision.
    pub detection: Option<String>,
    /// Whether the operator's clear resolves it.
    pub clearable: bool,
}

impl From<&RecordedIncident> for Incident {
    fn from(recorded: &RecordedIncident) -> Self {
        Self {
            sequence: recorded.sequence,
            kind: recorded.kind.clone(),
            at: recorded.at.clone(),
            nodes: recorded.nodes.clone(),
            endpoints: recorded.endpoints.clone(),
            creating_system_id: recorded.creating_system_id.clone(),
            detection: recorded.detection.clone(),
            clearable: CLEARABLE.contains(&recorded.kind.as_str()),
        }
    }
}

/// Who made a clear.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Clearer {
    /// An operator, by the subject their issuer gave them.
    Operator {
        /// The operator's subject.
        subject: String,
    },
    /// A loopback peer of a development deployment.
    Loopback,
    /// Anyone else the gateway names.
    Other,
}

impl From<&Author> for Clearer {
    fn from(author: &Author) -> Self {
        match author {
            Author::Operator { subject, .. } => Self::Operator {
                subject: subject.clone(),
            },
            Author::DevelopmentLoopback => Self::Loopback,
            _ => Self::Other,
        }
    }
}

/// One clear of a collision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    /// When it was made, RFC 3339.
    pub at: String,
    /// The incidents it resolved, by number.
    pub incidents: Vec<u64>,
    /// The kinds of those the replica still keeps, each once.
    pub kinds: Vec<String>,
    /// The members the replica held the `ehr_id` at.
    pub claimants: Vec<String>,
    /// Who made it.
    pub by: Clearer,
    /// Why, as the operator wrote it.
    pub reason: String,
}

/// How many incidents of one kind the replica emitted since it started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Count {
    /// The kind.
    pub kind: String,
    /// How many.
    pub count: u64,
}

/// The Integrity page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integrity {
    /// The replica whose incidents these are.
    pub replica: Option<String>,
    /// When that replica started, RFC 3339, since when it keeps them.
    pub started: Option<String>,
    /// How many incidents of each kind the replica counted and no longer
    /// keeps, so that none of these lists holds them.
    pub unlisted: Vec<Count>,
    /// The incidents no clear resolved, newest first.
    pub open: Vec<Incident>,
    /// The clears, newest first.
    pub resolved: Vec<Resolution>,
    /// Each kind's count, the largest first.
    pub counts: Vec<Count>,
}

/// The incidents of `report` no clear resolved, newest first.
#[must_use]
pub fn open(report: &IncidentReport) -> Vec<Incident> {
    report
        .recent
        .iter()
        .rev()
        .filter(|recorded| {
            !report
                .cleared
                .iter()
                .any(|clear| clear.incidents.contains(&recorded.sequence))
        })
        .map(Incident::from)
        .collect()
}

impl Resolution {
    /// The clear `clear`, with the kinds of the incidents of `recent` it resolved.
    fn of(clear: &RecordedClear, recent: &[RecordedIncident]) -> Self {
        let mut kinds: Vec<String> = recent
            .iter()
            .filter(|recorded| clear.incidents.contains(&recorded.sequence))
            .map(|recorded| recorded.kind.clone())
            .collect();
        kinds.sort();
        kinds.dedup();
        Self {
            at: clear.at.clone(),
            incidents: clear.incidents.clone(),
            kinds,
            claimants: clear.claimants.clone(),
            by: Clearer::from(&clear.operator),
            reason: clear.reason.clone(),
        }
    }
}

impl From<IncidentReport> for Integrity {
    fn from(report: IncidentReport) -> Self {
        let mut counts: Vec<Count> = report
            .counts
            .iter()
            .map(|(kind, count)| Count {
                kind: kind.clone(),
                count: *count,
            })
            .collect();
        counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.kind.cmp(&b.kind)));
        let unlisted = counts
            .iter()
            .filter_map(|counted| {
                let kept = report
                    .recent
                    .iter()
                    .filter(|recorded| recorded.kind == counted.kind)
                    .count();
                let count = counted
                    .count
                    .saturating_sub(u64::try_from(kept).unwrap_or(u64::MAX));
                (count > 0).then(|| Count {
                    kind: counted.kind.clone(),
                    count,
                })
            })
            .collect();
        Self {
            unlisted,
            started: report.started.clone(),
            open: open(&report),
            resolved: report
                .cleared
                .iter()
                .rev()
                .map(|clear| Resolution::of(clear, &report.recent))
                .collect(),
            counts,
            replica: report.replica,
        }
    }
}

/// What a clear the operator just made forgot, as its toast says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleared {
    /// The incident it was made through.
    pub sequence: u64,
    /// What the replica held for the `ehr_id`.
    pub held: HeldBefore,
    /// The members it held it at.
    pub claimants: Vec<String>,
}

impl Cleared {
    /// What the clear made through incident `sequence` forgot, without its `ehr_id`.
    #[must_use]
    pub fn of(sequence: u64, cleared: ClearedEhrId) -> Self {
        Self {
            sequence,
            held: cleared.held,
            claimants: cleared.claimants,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Clearer, Count, Integrity};
    use ferrofed_operator_api::operator::{IncidentReport, RecordedClear, RecordedIncident};
    use ferrofed_operator_api::revision::Author;

    fn incident(sequence: u64, kind: &str) -> RecordedIncident {
        RecordedIncident {
            sequence,
            kind: kind.to_owned(),
            at: format!("2026-12-18T0{sequence}:00:00Z"),
            description: String::from("an invented incident"),
            creating_system_id: None,
            ehr_id: Some(String::from("7f3c0000-0000-4000-8000-000000000001")),
            detection: None,
            endpoints: vec![String::from("node-a-pub")],
            nodes: vec![String::from("node-b")],
        }
    }

    fn report() -> IncidentReport {
        IncidentReport {
            counts: BTreeMap::from([
                (String::from("EhrIdCollision"), 2),
                (String::from("IndexInsertCollision"), 1),
                (String::from("LearnedCreatingSystemConflict"), 2),
            ]),
            recent: vec![
                incident(1, "IndexInsertCollision"),
                incident(2, "EhrIdCollision"),
                incident(3, "LearnedCreatingSystemConflict"),
                incident(4, "EhrIdCollision"),
            ],
            cleared: vec![RecordedClear {
                at: String::from("2026-12-18T05:00:00Z"),
                ehr_id: None,
                claimants: vec![String::from("node-a"), String::from("node-b")],
                incidents: vec![1, 2],
                operator: Author::Operator {
                    issuer: String::from("https://issuer.example"),
                    subject: String::from("operator-1"),
                },
                reason: String::from("an invented reason"),
            }],
            replica: Some(String::from("replica-1")),
            started: Some(String::from("2026-12-15T06:00:00Z")),
        }
    }

    #[test]
    fn incidents_the_replica_no_longer_keeps_are_counted_by_kind() {
        assert_eq!(
            vec![Count {
                kind: String::from("LearnedCreatingSystemConflict"),
                count: 1
            }],
            Integrity::from(report()).unlisted,
            "every collision the report counts is kept"
        );
        let mut more = report();
        more.recent = (2..22)
            .map(|sequence| incident(sequence, "EhrIdCollision"))
            .collect();
        more.counts = BTreeMap::from([(String::from("EhrIdCollision"), 21)]);
        assert_eq!(
            vec![Count {
                kind: String::from("EhrIdCollision"),
                count: 1
            }],
            Integrity::from(more).unlisted
        );
    }

    #[test]
    fn an_incident_is_open_until_a_clear_names_it() {
        let integrity = Integrity::from(report());
        let open: Vec<u64> = integrity.open.iter().map(|i| i.sequence).collect();
        assert_eq!(vec![4, 3], open, "newest first, the cleared ones left out");
        assert!(integrity.open[0].clearable);
        assert!(
            !integrity.open[1].clearable,
            "a routing conflict has no clear"
        );
    }

    #[test]
    fn a_clear_names_its_incidents_kinds_and_who_made_it() {
        let integrity = Integrity::from(report());
        let resolution = &integrity.resolved[0];
        assert_eq!(vec![1, 2], resolution.incidents);
        assert_eq!(
            vec!["EhrIdCollision", "IndexInsertCollision"],
            resolution.kinds
        );
        assert_eq!(
            Clearer::Operator {
                subject: String::from("operator-1")
            },
            resolution.by
        );
    }

    #[test]
    fn the_counts_go_largest_first_and_no_ehr_id_is_drawn() {
        let integrity = Integrity::from(report());
        let kinds: Vec<&str> = integrity.counts.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(
            vec![
                "EhrIdCollision",
                "LearnedCreatingSystemConflict",
                "IndexInsertCollision"
            ],
            kinds
        );
        let drawn = serde_json::to_string(&integrity).expect("the page serialises");
        assert!(!drawn.contains("7f3c0000"), "{drawn}");
        assert!(!drawn.contains("an invented incident"), "{drawn}");
    }
}
