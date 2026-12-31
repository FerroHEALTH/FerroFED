// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The records of the patient a node query is scoped to (§7.1).

/// The `ehr_id` of each record a query is scoped to.
///
/// One record, which almost every patient has at a member, takes no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Scope {
    /// The query names no record.
    Unscoped,
    /// The patient's one record.
    One([String; 1]),
    /// Each of several.
    Several(Vec<String>),
}

impl Scope {
    /// Every `ehr_id`, in the order they were added.
    pub(super) fn ehr_ids(&self) -> &[String] {
        match self {
            Self::Unscoped => &[],
            Self::One(one) => one,
            Self::Several(several) => several,
        }
    }

    /// This scope with `ehr_id` after the others.
    pub(super) fn and(self, ehr_id: String) -> Self {
        match self {
            Self::Unscoped => Self::One([ehr_id]),
            Self::One([one]) => Self::Several(vec![one, ehr_id]),
            Self::Several(mut several) => {
                several.push(ehr_id);
                Self::Several(several)
            }
        }
    }
}
