//! Grouped per-file rule entries partitioned by `(load, language)`.
use crate::file_visit::types::GroupKey;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use core::ops::{Deref, DerefMut};
use std::collections::BTreeMap;

/// Active non-refused enabled bindings of a visited file grouped by `(load, language)`.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct GroupedRuleEntries(pub BTreeMap<GroupKey, Vec<GroupRuleEntry>>);

impl Deref for GroupedRuleEntries {
    type Target = BTreeMap<GroupKey, Vec<GroupRuleEntry>>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for GroupedRuleEntries {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<BTreeMap<GroupKey, Vec<GroupRuleEntry>>> for GroupedRuleEntries {
    fn from(value: BTreeMap<GroupKey, Vec<GroupRuleEntry>>) -> Self {
        Self(value)
    }
}

impl IntoIterator for GroupedRuleEntries {
    type Item = (GroupKey, Vec<GroupRuleEntry>);
    type IntoIter = std::collections::btree_map::IntoIter<GroupKey, Vec<GroupRuleEntry>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a GroupedRuleEntries {
    type Item = (&'a GroupKey, &'a Vec<GroupRuleEntry>);
    type IntoIter = std::collections::btree_map::Iter<'a, GroupKey, Vec<GroupRuleEntry>>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
