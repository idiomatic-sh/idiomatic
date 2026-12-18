//! Contract for file overlay merging, deterministic shard weighting/packing, and request host
//! tables construction.

use super::types::{
    BindingCount, ByteLength, MergedOverlay, OverlayEntry, RouteFile, Shard, ShardBudget,
    ShardWeight,
};
use crate::domain::admit::types::HostRelation;
use core::fmt::Debug;
use ryo_engine::host_tables::interface::HostTablesServicePort;
use ryo_engine::scan_family::interface::ScanFamilyServicePort;
use ryo_language::author::types::FilePath;
use ryo_relations::cells::types::FileId;
use std::collections::BTreeMap;

/// Pure routing operations for overlay merging, shard bin packing, and host-table building.
pub(crate) trait RouteServicePort: Send + Sync {
    /// Host table provider constructed for one request's validated host relations.
    type Host: HostTablesServicePort + Clone + Debug + PartialEq + Eq + Send + Sync;

    /// Engine scan family binding [`Self::Host`] together with caller-selected resources.
    type ScanFamily: ScanFamilyServicePort<Host = Self::Host>;

    /// Returns the scan family bound to this routing service's host-table implementation.
    fn scan_family(&self) -> Self::ScanFamily;

    /// Computes the scheduling weight of one file version:
    /// `max(length, 1).saturating_mul(max(distinct_bindings, 1))`.
    fn file_weight(&self, length: ByteLength, distinct_bindings: BindingCount) -> ShardWeight;

    /// Merges base inventory paths with `given_sources` followed by `beside` overlays.
    ///
    /// Existing paths stay in place; overlay-only paths are appended in first-seen order; when
    /// multiple overlays target the same path, the last entry wins.
    fn merge_overlays(
        &self,
        base_paths: &[FilePath],
        given_sources: &[OverlayEntry],
        beside: &[OverlayEntry],
    ) -> MergedOverlay;

    /// Packs `files` into at most `budget.max(1)` non-empty shards using descending weight order
    /// (with original `index` as tie-breaker) and least-loaded bin assignment.
    fn pack_shards(&self, files: &[RouteFile], budget: ShardBudget) -> Vec<Shard>;

    /// Builds a host table provider with precomputed shapes from validated relations and file IDs.
    fn build_request_hosts(
        &self,
        relations: Vec<HostRelation>,
        path_index: BTreeMap<FilePath, FileId>,
    ) -> Self::Host;
}
