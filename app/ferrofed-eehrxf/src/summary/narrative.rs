// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! A section's generated narrative.
//!
//! It says what the section holds, which members gave no answer, which
//! compositions no mapping covers, which members hold several records of the
//! patient and which members serve their own summary.
//! No specification governs the wording: our own design.

use std::collections::{BTreeMap, BTreeSet};

use crate::summary::{Answer, Covered, Elsewhere, NOT_EXHAUSTIVE, Origin};

/// The names of the organisations at `authors`.
pub(super) fn authors_shown(
    authors: &BTreeSet<String>,
    members: &BTreeMap<usize, String>,
    origins: &[Origin],
) -> Vec<String> {
    members
        .iter()
        .filter(|(_, url)| authors.contains(*url))
        .filter_map(|(index, _)| origins.get(*index))
        .map(|origin| origin.organisation.shown().to_owned())
        .collect()
}

/// The paragraphs of a section's generated narrative.
pub(super) fn narrative(
    entries: usize,
    (silent, uncovered): (&[String], &BTreeMap<(usize, String), usize>),
    origins: &[Origin],
    contributors: &[String],
) -> Vec<String> {
    let mut paragraphs = Vec::new();
    paragraphs.push(if entries == 0 {
        String::from("No entry.")
    } else {
        format!("{entries} entries, from {}.", contributors.join(", "))
    });
    paragraphs.push(NOT_EXHAUSTIVE.to_owned());
    if !silent.is_empty() {
        paragraphs.push(format!("No answer from: {}.", silent.join(", ")));
    }
    for ((index, template), count) in uncovered {
        let member = origins
            .get(*index)
            .map_or("a member", |origin| origin.organisation.shown());
        paragraphs.push(format!(
            "Not shown: {count} record(s) of the template {template} from {member}, which no mapping covers."
        ));
    }
    paragraphs
}

/// The paragraphs that name each origin of `answers` that was asked for more
/// than one record of the patient, or for a former one.
pub(super) fn several(answers: &[(usize, Answer)], origins: &[Origin]) -> Vec<String> {
    answers
        .iter()
        .filter(|(_, answer)| matches!(answer, Answer::Answered(_)))
        .filter_map(|(index, _)| origins.get(*index))
        .filter_map(records_shown)
        .collect()
}

/// The sentence on the records `origin` was asked for, or `None` for one that
/// is in use.
fn records_shown(origin: &Origin) -> Option<String> {
    let shown = origin.organisation.shown();
    let Origin {
        records, former, ..
    } = origin;
    let in_use = "the patient index no longer gives as in use";
    match (records, former) {
        (..=1, 0) => None,
        (..=1, _) => Some(format!(
            "{shown} was asked for a former record of this patient, one that {in_use}."
        )),
        (_, 0) => Some(asked_for(shown, *records)),
        _ => Some(format!(
            "{shown} was asked for {records} records of this patient, {former} of them former, which {in_use}; entries may repeat or contradict each other."
        )),
    }
}

/// The sentence that says the member `named` was asked for `records` records
/// of the patient.
pub(crate) fn asked_for(named: &str, records: usize) -> String {
    format!(
        "{named} was asked for {records} records of this patient; entries may repeat or contradict each other."
    )
}

/// The paragraphs that count the rows each origin answered with that name no
/// version id or no template id, or hold no composition, `counted` by origin.
pub(super) fn unread(counted: &BTreeMap<usize, usize>, origins: &[Origin]) -> Vec<String> {
    counted
        .iter()
        .map(|(index, count)| {
            let member = origins
                .get(*index)
                .map_or("a member", |origin| origin.organisation.shown());
            format!(
                "Not shown: {count} record(s) from {member}, answered without a composition, a version id or a template id."
            )
        })
        .collect()
}

/// The paragraphs that name each member of `elsewhere` that answered as
/// serving its own patient summary, which holds its data for the section.
///
/// A member asked for several records is named once for those in use, as
/// holding none only when each of them has none, and once for a former one.
pub(super) fn covered_elsewhere(elsewhere: &[Elsewhere]) -> Vec<String> {
    let mut paragraphs: Vec<String> = Vec::new();
    for member in elsewhere {
        let shown = member.organisation.shown();
        let records = if member.former {
            format!("a former record of this patient at {shown}")
        } else {
            format!("the records of {shown}")
        };
        let served = elsewhere.iter().any(|other| {
            other.organisation == member.organisation
                && other.former == member.former
                && other.answer == Covered::Document
        });
        let paragraph = match member.answer {
            Covered::Document => {
                format!("Not mapped here: {records}, which serves its own patient summary.")
            }
            Covered::Absent if !served => format!(
                "Not mapped here: {records}, which serves its own patient summary and holds none for this patient."
            ),
            Covered::Absent | Covered::Silent { .. } => continue,
        };
        if !paragraphs.contains(&paragraph) {
            paragraphs.push(paragraph);
        }
    }
    paragraphs
}

#[cfg(test)]
mod tests {
    use super::{covered_elsewhere, several};
    use crate::summary::{Answer, Covered, Elsewhere, Organisation, Origin};

    fn origin(name: &str, (records, former): (usize, usize)) -> Origin {
        Origin {
            endpoint: format!("{name}-pub"),
            organisation: Organisation {
                id: name.to_owned(),
                name: Some(format!("Synthetic {name}")),
                identifiers: Vec::new(),
            },
            records,
            former,
        }
    }

    #[test]
    fn only_a_member_that_answered_from_several_records_is_named() {
        let origins = [
            origin("one", (1, 0)),
            origin("two", (2, 0)),
            origin("silent", (2, 0)),
        ];
        let answers = [
            (0, Answer::Answered(Vec::new())),
            (1, Answer::Answered(Vec::new())),
            (
                2,
                Answer::Silent {
                    status: String::from("time-out"),
                },
            ),
        ];
        let lines = several(&answers, &origins);
        let [line] = lines.as_slice() else {
            panic!("one member: {lines:?}");
        };
        assert!(
            line.starts_with("Synthetic two was asked for 2 records of this patient;"),
            "{line}"
        );
    }

    #[test]
    fn a_former_record_is_named_as_one() {
        let origins = [origin("both", (2, 1)), origin("former", (1, 1))];
        let answers = [
            (0, Answer::Answered(Vec::new())),
            (1, Answer::Answered(Vec::new())),
        ];
        let lines = several(&answers, &origins);
        assert_eq!(
            vec![
                "Synthetic both was asked for 2 records of this patient, 1 of them former, which the patient index no longer gives as in use; entries may repeat or contradict each other.",
                "Synthetic former was asked for a former record of this patient, one that the patient index no longer gives as in use.",
            ],
            lines
        );
    }

    #[test]
    fn a_member_with_two_records_of_its_own_is_not_said_to_hold_both_and_none() {
        let one = |former, answer| Elsewhere {
            endpoint: String::from("own"),
            organisation: origin("own", (2, 0)).organisation,
            former,
            answer,
        };
        let served =
            "Not mapped here: the records of Synthetic own, which serves its own patient summary.";
        for answers in [
            [one(false, Covered::Document), one(false, Covered::Absent)],
            [one(false, Covered::Document), one(false, Covered::Document)],
        ] {
            assert_eq!(vec![served], covered_elsewhere(&answers));
        }
        let former = [one(false, Covered::Document), one(true, Covered::Document)];
        assert_eq!(
            vec![
                served,
                "Not mapped here: a former record of this patient at Synthetic own, which serves its own patient summary.",
            ],
            covered_elsewhere(&former)
        );
    }
}
