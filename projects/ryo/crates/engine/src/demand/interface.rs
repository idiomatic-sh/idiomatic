//! The `demand` contract.

use crate::file_visit::types::{FileDemand, FrozenScan, SelectionKey};
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::types::{EnabledRules, FileLanguage};
use crate::scan::{errors::FileRefusal, types::HostSource};
use rustc_hash::FxHashMap;
use ryo_operators::prepare::types::Demand;
use ryo_programs::bind::types::BoundPrograms;
use ryo_relations::catalog::types::Relation;
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::collections::BTreeMap;
/// Worker behavior supplied to the scan factory.
pub trait DemandServicePort: Send + Sync {
    /// Builds a full-width [`Demand::Columns`] covering every column of `target` in `catalog` (or
    /// [`Demand::Exists`] if `target` has zero columns).
    #[must_use = "Pass the full-width Demand into CatalogFillRequest."]
    fn full_columns(&self, catalog: &CatalogSnapshot, target: Relation) -> Demand;
    /// Ensures a whole-relation cache fill never receives [`Demand::Key`] row narrowing by widening
    /// any keyed demand to [`full_columns`].
    #[must_use = "Pass the widened Demand into FactAccess::fill."]
    fn safe_whole_demand<'a>(
        &self,
        catalog: &CatalogSnapshot,
        target: Relation,
        demand: &'a Demand,
    ) -> Cow<'a, Demand>;
    /// Reports whether a table filled under `filled` supplies every column required by `needed`.
    #[must_use = "Only copy a peer group's cached table when its filled Demand covers the target group."]
    fn demand_covers(&self, filled: &Demand, needed: &Demand) -> Presence;
    /// Computes the union of whole-relation column demands across all `RelationInput`s in `bound`
    /// that resolve to `target`, widening to [`full_columns`] when no entry matches (unknown) or any
    /// entry carries [`Demand::Key`].
    #[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
    fn group_whole_demand<'a>(
        &self,
        bound: &'a BoundPrograms,
        catalog: &CatalogSnapshot,
        target: Relation,
    ) -> Cow<'a, Demand>;
    /// Resolves the whole-relation [`Demand`] to pass to `FactSource::fill` when populating the shared
    /// `FileFactCache` slot for `target`.
    ///
    /// - Widens any [`Demand::Key`] (incoming or in `bound`) to [`full_columns`] so the shared cache
    ///   never holds key-narrowed rows or missing non-key columns.
    /// - Unions `incoming` column requirements with the group's demands so multiple rules reading
    ///   different column subsets of the same relation in one file never under-fill the cached table.
    #[must_use = "Pass the resolved whole-relation Demand into CatalogFillRequest."]
    fn resolve_whole_demand<'a>(
        &self,
        bound: &'a BoundPrograms,
        catalog: &CatalogSnapshot,
        target: Relation,
        incoming: &'a Demand,
    ) -> Cow<'a, Demand>;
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
