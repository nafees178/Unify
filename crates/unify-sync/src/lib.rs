use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Per-member causal revision vector used by M09 two-way sync (§8 M09-T03).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionVector(pub BTreeMap<String, u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CausalRelation {
    Equal,
    Before,
    After,
    ConcurrentConflict,
}

impl RevisionVector {
    pub fn bump(&mut self, member_id: &str) {
        let entry = self.0.entry(member_id.to_string()).or_insert(0);
        *entry += 1;
    }

    pub fn compare(&self, other: &Self) -> CausalRelation {
        let mut self_greater = false;
        let mut other_greater = false;

        let keys: std::collections::BTreeSet<&String> =
            self.0.keys().chain(other.0.keys()).collect();
        for k in keys {
            let a = self.0.get(k).copied().unwrap_or(0);
            let b = other.0.get(k).copied().unwrap_or(0);
            if a > b {
                self_greater = true;
            } else if b > a {
                other_greater = true;
            }
        }

        match (self_greater, other_greater) {
            (false, false) => CausalRelation::Equal,
            (false, true) => CausalRelation::Before,
            (true, false) => CausalRelation::After,
            (true, true) => CausalRelation::ConcurrentConflict,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn causal_revision_conflict_detection() {
        let mut a = RevisionVector::default();
        a.bump("pc");
        let mut b = a.clone();
        assert_eq!(a.compare(&b), CausalRelation::Equal);

        b.bump("phone");
        assert_eq!(a.compare(&b), CausalRelation::Before);
        assert_eq!(b.compare(&a), CausalRelation::After);

        a.bump("pc");
        assert_eq!(a.compare(&b), CausalRelation::ConcurrentConflict);
    }
}
