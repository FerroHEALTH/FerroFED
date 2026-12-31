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
/// read asks every record, and a write goes only to the
/// [`Records::current`] one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Records {
    /// The least of them.
    first: EhrId,
    /// The others, none of them `first`.
    others: BTreeSet<EhrId>,
}

impl Records {
    /// The records `held` so far, none at first, with `ehr_id` added.
    ///
    /// An `ehr_id` given twice is one record. The order they are added in
    /// changes nothing.
    #[must_use]
    pub fn adding(held: Option<Self>, ehr_id: EhrId) -> Self {
        let Some(mut records) = held else {
            return Self::from(ehr_id);
        };
        if !records.contains(&ehr_id) {
            let later = if ehr_id < records.first {
                std::mem::replace(&mut records.first, ehr_id)
            } else {
                ehr_id
            };
            records.others.insert(later);
        }
        records
    }

    /// The one record a write goes to and a read of one EHR answers, or
    /// `None` when there are several: nothing then says which.
    #[must_use]
    pub fn current(&self) -> Option<&EhrId> {
        self.others.is_empty().then_some(&self.first)
    }

    /// Whether `ehr_id` is one of the records.
    #[must_use]
    pub fn contains(&self, ehr_id: &EhrId) -> bool {
        self.iter().any(|held| held == ehr_id)
    }

    /// Every record, in `ehr_id` order.
    pub fn iter(&self) -> impl Iterator<Item = &EhrId> {
        std::iter::once(&self.first).chain(&self.others)
    }
}

impl From<EhrId> for Records {
    fn from(ehr_id: EhrId) -> Self {
        Self {
            first: ehr_id,
            others: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Records;
    use crate::id::EhrId;

    const A: &str = "7d44b88c-4199-4bad-97dc-d78268e01398";
    const B: &str = "9f3c0c7e-2b1d-4a55-8e0f-6a7b8c9d0e1f";
    const C: &str = "a1b2c3d4-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

    /// The records of `values`, the same in either order.
    fn records(values: &[&str]) -> Records {
        let of = |values: &mut dyn Iterator<Item = &&str>| {
            values
                .map(|value| EhrId::new(*value).expect("an ehr_id"))
                .fold(None, |held, ehr_id| Some(Records::adding(held, ehr_id)))
                .expect("one record or more")
        };
        let held = of(&mut values.iter());
        assert_eq!(
            held,
            of(&mut values.iter().rev()),
            "the order they are added in"
        );
        held
    }

    #[test]
    fn several_records_name_no_current_one() {
        let records = records(&[C, A, B]);
        assert_eq!(None, records.current());
        let listed: Vec<&str> = records.iter().map(EhrId::as_str).collect();
        assert_eq!(vec![A, B, C], listed);
    }

    #[test]
    fn one_ehr_id_given_twice_is_one_current_record() {
        let records = records(&[A, &A.to_uppercase(), A]);
        assert_eq!(Some(A), records.current().map(EhrId::as_str));
        assert_eq!(1, records.iter().count());
    }
}
