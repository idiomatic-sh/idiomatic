//! The `demand` contract.

use crate::scan::{
    concepts::file_visit::types::{FileDemand, FrozenScan, SelectionKey},
    types::{EnabledRules, FileLanguage},
};
use crate::scan::{errors::FileRefusal, types::HostSource};
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
/// Worker behavior supplied to the scan factory.
pub(crate) trait DemandServicePort: Send + Sync {
    /// Resolves per-file demand, interning by `(language, selection)` and borrowing directly without
    /// cloning on cache hit.
    #[must_use = "Use the borrowed FileDemand to drive the file visit."]
    fn resolve_file_demand<'a, H>(
        &self,
        common_demands: &'a mut FxHashMap<SelectionKey, FileDemand>,
        shared: &FrozenScan<'_, H>,
        host_refusals: &BTreeMap<HostSource, FileRefusal>,
        language: FileLanguage,
        rules: EnabledRules<'_>,
    ) -> &'a FileDemand;
}
