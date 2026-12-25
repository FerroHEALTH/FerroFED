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
/// read asks every record, and a write goes only to a [`Records::current`]
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    /// The current record, or the first of them when nothing says which is.
    first: EhrId,
    /// The others, none of them `first`.
    others: BTreeSet<EhrId>,
    /// Whether `first` is the one current record.
    settled: bool,
}

impl Records {
    /// The records `current`, and `old`, the ones the identity service says
    /// are no longer in use, or `None` when there is neither.
    ///
    /// An `ehr_id` given twice is one record, and one given as both is
    /// current.
    #[must_use]
    pub fn of(current: BTreeSet<EhrId>, old: BTreeSet<EhrId>) -> Option<Self> {
        let settled = current.len() == 1;
        let (mut others, mut old) = (current, old);
        if !settled {
            others.append(&mut old);
        }
        let first = others.pop_first()?;
        old.remove(&first);
        others.append(&mut old);
        Some(Self {
            first,
            others,
            settled,
        })
    }

    /// The one record a write goes to and a read of one EHR answers, or
    /// `None` when several are current or every one is old: nothing then says
    /// which.
    #[must_use]
    pub fn current(&self) -> Option<&EhrId> {
        self.settled.then_some(&self.first)
    }

    /// Whether `ehr_id` is one of the records.
    #[must_use]
    pub fn contains(&self, ehr_id: &EhrId) -> bool {
        self.first == *ehr_id || self.others.contains(ehr_id)
    }

    /// Every record, the current one first and the others in `ehr_id` order.
    pub fn iter(&self) -> impl Iterator<Item = &EhrId> {
        std::iter::once(&self.first).chain(&self.others)
    }
}

impl From<EhrId> for Records {
    fn from(ehr_id: EhrId) -> Self {
        Self {
            first: ehr_id,
            others: BTreeSet::new(),
            settled: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Records;
    use crate::id::EhrId;

    fn ids(values: &[&str]) -> BTreeSet<EhrId> {
        values
            .iter()
            .map(|value| EhrId::new(*value).expect("an ehr_id"))
            .collect()
    }

    const A: &str = "7d44b88c-4199-4bad-97dc-d78268e01398";
    const B: &str = "9f3c0c7e-2b1d-4a55-8e0f-6a7b8c9d0e1f";

    #[test]
    fn no_record_is_no_records() {
        assert_eq!(None, Records::of(BTreeSet::new(), BTreeSet::new()));
    }

    #[test]
    fn the_one_that_is_not_old_is_current() {
        let records = Records::of(ids(&[B]), ids(&[A])).expect("two records");
        assert_eq!(Some(B), records.current().map(EhrId::as_str));
        let order: Vec<&str> = records.iter().map(EhrId::as_str).collect();
        assert_eq!(vec![B, A], order, "the current one first");
    }

    #[test]
    fn two_current_records_or_old_ones_alone_name_none() {
        for (current, old) in [(ids(&[A, B]), ids(&[])), (ids(&[]), ids(&[A]))] {
            let records = Records::of(current, old).expect("records");
            assert_eq!(None, records.current());
        }
    }

    #[test]
    fn one_ehr_id_given_twice_is_one_current_record() {
        let records = Records::of(ids(&[A, &A.to_uppercase()]), ids(&[A])).expect("a record");
        assert_eq!(1, records.iter().count());
        assert!(records.current().is_some());
    }
}
