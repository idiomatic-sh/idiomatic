//! The `file_visit` contract.
use super::types::{ScanScratchCore, SharedScan};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::types::{FileLanguage, JobRules, ScanInputs};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;

#[cfg(test)]
use super::types::FrozenScan;

/// Worker behavior supplied to the scan factory.
pub(crate) trait FileVisitServicePort<St: StoreFactory>: Send + Sync {
    /// Locator chosen for all workers in this scan.
    type Locate: LocateServicePort;
    /// Runs owner-side call preparation across all `inputs.targets`, partitioned by load.
    #[cfg(test)]
    #[must_use = "Lend the returned FrozenScan to every worker opened for this call."]
    fn share<'p, H>(&self, inputs: ScanInputs<'p, H>) -> FrozenScan<'p, H>;
    /// Opens a worker's [`ScanScratchCore`]: clones the locator, seeds group dictionaries and buffers,
    /// and fills only the [`HostSource`] tables referenced by `rules`.
    #[cfg(test)]
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    fn open_core<'s, 'p, H>(
        &self,
        shared: &'s FrozenScan<'p, H>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, Self::Locate, H>
    where
        'p: 's,
        H: HostTables;
    /// Runs owner-side call preparation and materializes immutable shared host tables once per
    /// load (not per language group) so every language group and worker shares one packed table
    /// and frozen host dictionary via `Arc`.
    #[must_use = "Lend the returned SharedScan to every worker opened for this call."]
    fn share_with_hosts<'p, H>(
        &self,
        inputs: ScanInputs<'p, H>,
    ) -> SharedScan<'p, H, <St::Store as PackTables>::Packed>
    where
        H: HostTables;
    /// Opens a worker's [`ScanScratchCore`] lazily: defers per-language [`GroupWorkerState`]
    /// allocation and zero-copy shared host-table attachment until the first file of each language
    /// that this worker actually visits.
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    fn open_core_with_hosts<'s, 'p, H>(
        &'s self,
        shared: &'s SharedScan<'p, H, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, Self::Locate, H>
    where
        'p: 's,
        H: HostTables;
    /// Lazily opens every prepared group matching `language` and attaches its shared host tables
    /// on the worker's first visit to a file of that language.
    fn ensure_language_groups_opened<H>(
        &self,
        core: &mut ScanScratchCore<'_, St::Store, Self::Locate, H>,
        language: FileLanguage,
    );
}
