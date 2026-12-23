// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The Revisions page's props: where the running revision stands, one page
//! of the history and the revision the operator opened with its changes.
//!
//! Read from the gateway's admin listener (`GET /admin/config`, the history,
//! one revision and the diff from its base). A revision's TOML stays on the
//! console's server: the page learns who saved it, when, why and what it
//! changes, and an operator is named by subject alone. A revision holds a
//! secret as its file reference, never its value. No specification governs
//! these views: our own design.

use ferrofed_operator_api::revision::{
    Author, Current, Difference, Origin, Review, Revision, RevisionId, Standing,
};
use jiff::Timestamp;
use serde::Serialize;

/// Who saved a revision, as the page names them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Saver {
    /// The configuration file.
    File,
    /// An operator, by the subject of their token.
    Operator {
        /// The subject.
        subject: String,
    },
    /// The gateway itself, rolling back a revision no one confirmed.
    Gateway,
    /// A loopback peer under the development profile.
    Loopback,
}

impl From<&Author> for Saver {
    fn from(author: &Author) -> Self {
        match author {
            Author::File => Self::File,
            Author::Operator { subject, .. } => Self::Operator {
                subject: subject.clone(),
            },
            Author::DevelopmentLoopback => Self::Loopback,
            // NOTE: no specification governs this: our own design; the gateway, and an
            // author the console does not know yet, are drawn as the gateway.
            _ => Self::Gateway,
        }
    }
}

/// Where a revision stands against the running one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RevisionState {
    /// The gateway runs it, and it waits for an operator's confirmation.
    Awaiting,
    /// The gateway runs it.
    Running,
    /// It came after the running one and is not applied.
    NotApplied,
    /// It came before the running one.
    Earlier,
}

/// One revision as the history lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionRow {
    /// Its number.
    pub id: u64,
    /// The revision it was saved on.
    pub base: Option<u64>,
    /// Where it came from.
    pub origin: Origin,
    /// For a rollback, the revision whose content it restores.
    pub restores: Option<u64>,
    /// Who saved it.
    pub author: Saver,
    /// When it was saved, RFC 3339.
    pub at: String,
    /// Why it was saved.
    pub reason: String,
    /// Where it stands.
    pub state: RevisionState,
}

impl RevisionRow {
    /// `revision` as the history lists it, beside the running mark `current`.
    #[must_use]
    pub fn of(revision: &Revision, current: Option<&Current>) -> Self {
        let state = match current {
            Some(mark) if mark.revision == revision.id && mark.awaiting.is_some() => {
                RevisionState::Awaiting
            }
            Some(mark) if mark.revision == revision.id => RevisionState::Running,
            Some(mark) if mark.revision < revision.id => RevisionState::NotApplied,
            Some(_) => RevisionState::Earlier,
            None => RevisionState::NotApplied,
        };
        Self {
            id: revision.id.get(),
            base: revision.base.map(RevisionId::get),
            origin: revision.origin,
            restores: revision.restores.map(RevisionId::get),
            author: Saver::from(&revision.author),
            at: revision.at.to_string(),
            reason: revision.reason.clone(),
            state,
        }
    }
}

/// The running revision waiting for its confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaitingView {
    /// When the gateway rolls it back unless it is confirmed, RFC 3339.
    pub deadline: String,
    /// The seconds left until then when the page was drawn, none once past.
    pub seconds_left: u64,
    /// The resources whose change asks for the confirmation.
    pub resources: Vec<String>,
}

/// What the newest revision needs before it is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    /// The revision.
    pub revision: u64,
    /// The binding sections it changes that take a second operator's
    /// approval.
    pub approval: Vec<String>,
    /// How many operators approved it.
    pub approvals: usize,
    /// Whether it may be applied.
    pub approved: bool,
    /// The resources it changes that wait for a confirmation once applied.
    pub confirms: Vec<String>,
}

impl From<Review> for ReviewView {
    fn from(review: Review) -> Self {
        Self {
            revision: review.revision.get(),
            approval: review.approval,
            approvals: review.approvals.len(),
            approved: review.approved,
            confirms: review.confirms,
        }
    }
}

/// Where the configuration stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandingView {
    /// The revision the gateway runs.
    pub current: Option<u64>,
    /// The revision before it, which a rollback restores.
    pub previous: Option<u64>,
    /// The newest revision.
    pub head: Option<u64>,
    /// Whether this replica runs the revision the store marks running.
    pub in_step: bool,
    /// A revision this replica refused to apply.
    pub refused: Option<u64>,
    /// The settings the running revision changed that wait for the next
    /// start.
    pub needs_restart: Vec<String>,
    /// The running revision's wait for its confirmation.
    pub awaiting: Option<AwaitingView>,
    /// What the newest revision needs, when it is not the running one.
    pub review: Option<ReviewView>,
}

impl StandingView {
    /// `standing` as the page draws it at `now`.
    #[must_use]
    pub fn of(standing: Standing, now: Timestamp) -> Self {
        let current = standing.current.as_ref();
        Self {
            current: current.map(|mark| mark.revision.get()),
            previous: current.and_then(|mark| mark.previous.map(RevisionId::get)),
            head: standing.head.map(RevisionId::get),
            in_step: standing.in_step,
            refused: standing.refused.map(RevisionId::get),
            needs_restart: current.map_or_else(Vec::new, |mark| mark.needs_restart.clone()),
            awaiting: current
                .and_then(|mark| mark.awaiting.as_ref())
                .map(|awaiting| AwaitingView {
                    deadline: awaiting.deadline.to_string(),
                    seconds_left: u64::try_from(
                        awaiting
                            .deadline
                            .as_second()
                            .saturating_sub(now.as_second()),
                    )
                    .unwrap_or(0),
                    resources: awaiting.resources.clone(),
                }),
            review: standing.review.map(ReviewView::from),
        }
    }
}

/// The revision the gateway runs, as the Overview names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Applied {
    /// Its number.
    pub revision: u64,
    /// When it was applied, RFC 3339.
    pub at: String,
    /// Who applied it.
    pub by: Saver,
}

impl From<&Current> for Applied {
    fn from(mark: &Current) -> Self {
        Self {
            revision: mark.revision.get(),
            at: mark.applied_at.to_string(),
            by: Saver::from(&mark.applied_by),
        }
    }
}

/// One page of the history, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct History {
    /// The page's revisions.
    pub rows: Vec<RevisionRow>,
    /// How many revisions the history holds.
    pub total: u64,
}

/// One key a revision changes against its base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The dotted key.
    pub key: String,
    /// `added`, `removed` or `changed`.
    pub kind: &'static str,
    /// The value before, as TOML writes it.
    pub from: Option<String>,
    /// The value after, as TOML writes it.
    pub to: Option<String>,
}

impl From<Difference> for Change {
    fn from(difference: Difference) -> Self {
        Self {
            key: difference.key,
            kind: difference.change.as_str(),
            from: difference.from,
            to: difference.to,
        }
    }
}

/// The revision the operator opened, with what it changes against its base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opened {
    /// The revision.
    pub revision: RevisionRow,
    /// The keys it changes against its base, none for the first revision.
    pub changes: Vec<Change>,
}

#[cfg(test)]
mod tests {
    use ferrofed_operator_api::revision::{
        Author, Awaiting, Current, Origin, Outcome, Revision, RevisionId, Standing,
    };
    use jiff::Timestamp;

    use super::{RevisionRow, RevisionState, Saver, StandingView};

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a timestamp")
    }

    fn revision(id: u64) -> Revision {
        Revision {
            id: RevisionId::new(id).expect("a revision"),
            base: RevisionId::new(id - 1),
            origin: Origin::Operator,
            restores: None,
            author: Author::Operator {
                issuer: "https://auth.example.org/".to_owned(),
                subject: "operator-7".to_owned(),
            },
            at: at("2026-12-20T09:14:00Z"),
            reason: "Add a node".to_owned(),
            toml: "[federation]\n".to_owned(),
            console: Vec::new(),
        }
    }

    fn current(id: u64, awaiting: bool) -> Current {
        Current {
            revision: RevisionId::new(id).expect("a revision"),
            previous: RevisionId::new(id - 1),
            outcome: Outcome::Applied,
            needs_restart: vec!["federation.timeouts".to_owned()],
            applied_by: Author::File,
            applied_at: at("2026-12-20T09:15:00Z"),
            awaiting: awaiting.then(|| Awaiting {
                deadline: at("2026-12-20T09:17:00Z"),
                resources: vec!["credentials.node-b-pub".to_owned()],
            }),
            confirmed: None,
        }
    }

    #[test]
    fn each_revision_stands_against_the_running_one() {
        let running = current(3, false);
        let states: Vec<RevisionState> = [2, 3, 4]
            .map(|id| RevisionRow::of(&revision(id), Some(&running)).state)
            .to_vec();
        assert_eq!(
            vec![
                RevisionState::Earlier,
                RevisionState::Running,
                RevisionState::NotApplied
            ],
            states
        );
        let awaiting = current(3, true);
        assert_eq!(
            RevisionState::Awaiting,
            RevisionRow::of(&revision(3), Some(&awaiting)).state
        );
    }

    #[test]
    fn an_operator_is_named_by_subject_alone() {
        let row = RevisionRow::of(&revision(3), None);
        assert_eq!(
            Saver::Operator {
                subject: "operator-7".to_owned()
            },
            row.author
        );
        let json = serde_json::to_string(&row).expect("the row writes");
        assert!(!json.contains("auth.example.org"), "no issuer: {json}");
        assert!(!json.contains("[federation]"), "no TOML: {json}");
    }

    #[test]
    fn the_wait_for_a_confirmation_counts_down_from_the_read() {
        let standing = Standing {
            ui: "managed".to_owned(),
            head: RevisionId::new(3),
            current: Some(current(3, true)),
            running: RevisionId::new(3),
            in_step: true,
            refused: None,
            review: None,
        };
        let view = StandingView::of(standing, at("2026-12-20T09:15:34Z"));
        assert_eq!((Some(3), Some(2)), (view.current, view.previous));
        let awaiting = view.awaiting.expect("the running revision waits");
        assert_eq!(86, awaiting.seconds_left);
        assert_eq!(
            vec!["credentials.node-b-pub".to_owned()],
            awaiting.resources
        );
    }
}
