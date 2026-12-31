// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

//! The records one node holds of one patient.

use std::collections::BTreeSet;

use crate::id::EhrId;

/// Every EHR one node holds of one patient, by its `ehr_id`: never none, and
/// more than one after the patient's registrations there were found to be
/// one person's.
///
/// §5.2 speaks of the patient's one `ehr_id` at a node and does not say what
/// holds when a node has two, so this is FerroFED's own design (#2602): a
/// read asks every record, the former ones too, and a write goes only to the
/// [`Records::current`] one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    /// The current record, or the first of them when nothing says which is.
    first: EhrId,
    /// The other current ones, none of them `first`.
    others: BTreeSet<EhrId>,
    /// The former ones, none of them `first` or in `others`.
    former: BTreeSet<EhrId>,
    /// Whether `first` is a former one itself, since none is current.
    all_former: bool,
}

/// How the identity service states one `ehr_id` of a patient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stated {
    /// In use.
    Current,
    /// No longer in use, and still named for the patient.
    Former,
}

impl Records {
    /// The records `held` so far, none at first, with `ehr_id` as it is
    /// `stated` added.
    ///
    /// An `ehr_id` given twice is one record, and one given as both is
    /// current. The order they are added in changes nothing.
    #[must_use]
    pub fn adding(held: Option<Self>, ehr_id: EhrId, stated: Stated) -> Self {
        let Some(mut records) = held else {
            return Self {
                first: ehr_id,
                others: BTreeSet::new(),
                former: BTreeSet::new(),
                all_former: stated == Stated::Former,
            };
        };
        match stated {
            Stated::Former if records.contains(&ehr_id) => {}
            Stated::Former if records.all_former => {
                let later = records.leading(ehr_id);
                records.former.insert(later);
            }
            Stated::Former => {
                records.former.insert(ehr_id);
            }
            Stated::Current if records.all_former => {
                let former = std::mem::replace(&mut records.first, ehr_id);
                records.former.insert(former);
                records.former.remove(&records.first);
                records.all_former = false;
            }
            Stated::Current if records.first == ehr_id => {}
            Stated::Current => {
                records.former.remove(&ehr_id);
                let later = records.leading(ehr_id);
                records.others.insert(later);
            }
        }
        records
    }

    /// Keeps the lesser of `first` and `ehr_id` as `first`, and returns the
    /// other.
    fn leading(&mut self, ehr_id: EhrId) -> EhrId {
        if ehr_id < self.first {
            std::mem::replace(&mut self.first, ehr_id)
        } else {
            ehr_id
        }
    }

    /// The one record a write goes to and a read of one EHR answers, or
    /// `None` when several are current or every one is old: nothing then says
    /// which.
    #[must_use]
    pub fn current(&self) -> Option<&EhrId> {
        (!self.all_former && self.others.is_empty()).then_some(&self.first)
    }

    /// The one record of the patient, or `None` when there is another, a
    /// former one included, or it is a former one itself.
    #[must_use]
    pub fn only(&self) -> Option<&EhrId> {
        self.current().filter(|_| self.former.is_empty())
    }

    /// Whether `ehr_id` is one of the records.
    #[must_use]
    pub fn contains(&self, ehr_id: &EhrId) -> bool {
        self.iter().any(|held| held == ehr_id)
    }

    /// Whether `ehr_id` is a record of the patient the identity service states
    /// as no longer in use, after a merge: it is read and never written to.
    #[must_use]
    pub fn is_former(&self, ehr_id: &EhrId) -> bool {
        self.former.contains(ehr_id) || (self.all_former && self.first == *ehr_id)
    }

    /// Every record, the current ones first, then the former ones, each in
    /// `ehr_id` order.
    pub fn iter(&self) -> impl Iterator<Item = &EhrId> {
        std::iter::once(&self.first)
            .chain(&self.others)
            .chain(&self.former)
    }
}

impl From<EhrId> for Records {
    fn from(ehr_id: EhrId) -> Self {
        Self {
            first: ehr_id,
            others: BTreeSet::new(),
            former: BTreeSet::new(),
            all_former: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Records, Stated};
    use crate::id::EhrId;

    const A: &str = "7d44b88c-4199-4bad-97dc-d78268e01398";
    const B: &str = "9f3c0c7e-2b1d-4a55-8e0f-6a7b8c9d0e1f";
    const C: &str = "a1b2c3d4-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    /// The records of `current` and `former`, the same in either order.
    fn records(current: &[&str], former: &[&str]) -> Records {
        let mut stated: Vec<(EhrId, Stated)> =
            [(current, Stated::Current), (former, Stated::Former)]
                .into_iter()
                .flat_map(|(values, stated)| values.iter().map(move |value| (value, stated)))
                .map(|(value, stated)| (EhrId::new(*value).expect("an ehr_id"), stated))
                .collect();
        let of = |stated: &[(EhrId, Stated)]| {
            stated
                .iter()
                .cloned()
                .fold(None, |held, (ehr_id, stated)| {
                    Some(Records::adding(held, ehr_id, stated))
                })
                .expect("one record or more")
        };
        let held = of(&stated);
        stated.reverse();
        assert_eq!(held, of(&stated), "the order they are added in");
        held
    }

    /// Each record in order, with whether it is a former one.
    fn listed(records: &Records) -> Vec<(&str, bool)> {
        records
            .iter()
            .map(|ehr_id| (ehr_id.as_str(), records.is_former(ehr_id)))
            .collect()
    }

    #[test]
    fn the_one_that_is_not_former_is_current_and_first() {
        let records = records(&[B], &[A]);
        assert_eq!(Some(B), records.current().map(EhrId::as_str));
        assert_eq!(vec![(B, false), (A, true)], listed(&records));
    }

    #[test]
    fn two_records_in_use_name_no_current_one() {
        let records = records(&[C, B], &[A]);
        assert_eq!(None, records.current());
        assert_eq!(vec![(B, false), (C, false), (A, true)], listed(&records));
    }

    #[test]
    fn former_records_alone_name_no_current_one() {
        let records = records(&[], &[B, A]);
        assert_eq!(None, records.current());
        assert_eq!(vec![(A, true), (B, true)], listed(&records));
    }

    #[test]
    fn one_ehr_id_given_twice_is_one_current_record() {
        let records = records(&[A, &A.to_uppercase()], &[A]);
        assert_eq!(Some(A), records.current().map(EhrId::as_str));
        assert_eq!(vec![(A, false)], listed(&records));
    }
}
