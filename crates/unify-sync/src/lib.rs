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

/// File entry used in M09 one-way copy/backup manifest reconciliation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEntry {
    pub path_key: String,
    pub content_hash: [u8; 32],
    pub size_bytes: u64,
}

/// Compute non-destructive one-way backup actions: returns entries present or
/// changed in `source` relative to `target`. Never deletes target files (§8 M09-T01).
pub fn plan_one_way_copy(
    source: &BTreeMap<String, SyncEntry>,
    target: &BTreeMap<String, SyncEntry>,
) -> Vec<SyncEntry> {
    let mut actions = Vec::new();
    for (path, src) in source {
        match target.get(path) {
            Some(dst) if dst.content_hash == src.content_hash && dst.size_bytes == src.size_bytes => {}
            _ => actions.push(src.clone()),
        }
    }
    actions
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

    #[test]
    fn one_way_copy_is_non_destructive_and_incremental() {
        let mut src = BTreeMap::new();
        let mut dst = BTreeMap::new();

        src.insert("a.txt".into(), SyncEntry { path_key: "a.txt".into(), content_hash: [1u8; 32], size_bytes: 10 });
        src.insert("b.txt".into(), SyncEntry { path_key: "b.txt".into(), content_hash: [2u8; 32], size_bytes: 20 });

        dst.insert("a.txt".into(), SyncEntry { path_key: "a.txt".into(), content_hash: [1u8; 32], size_bytes: 10 });
        dst.insert("old.txt".into(), SyncEntry { path_key: "old.txt".into(), content_hash: [9u8; 32], size_bytes: 5 });

        let plan = plan_one_way_copy(&src, &dst);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].path_key, "b.txt");
    }
}
