//! Grouped per-file rule entries partitioned by `(load, language)`.
use crate::file_visit::types::GroupKey;
use crate::scan::concepts::upfront_fill::types::GroupRuleEntry;
use std::collections::BTreeMap;

/// Active non-refused enabled bindings of a visited file grouped by `(load, language)`.
#[repr(transparent)]
#[derive(Debug, Default)]
pub struct GroupedRuleEntries(pub BTreeMap<GroupKey, Vec<GroupRuleEntry>>);
