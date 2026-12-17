//! The `file_visit` contract.
use super::types::{ScanScratchCore, SharedScan};
use crate::host_tables::interface::HostTablesServicePort;
use crate::scan::types::{FileLanguage, JobRules, ScanInputs};
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;

#[cfg(test)]
use super::types::FrozenScan;

/// Worker behavior supplied to the scan factory.
pub trait FileVisitServicePort<St: StoreFactory>: Send + Sync {
    /// Locator chosen for all workers in this scan.
    type Worker: ryo_operators::run::interface::RunServicePort<St::Store>;
    /// Line and column resolver.
    type Locate: LocateServicePort;
    /// Host suppliers are bound before the preparation sees request data.
    type Preparation<'a, 'p, H>: From<(&'a Self, &'p [H])> + FilePreparationServicePort<'p, St, H>
    where
        Self: 'a,
        H: HostTablesServicePort + 'p;
    /// Opens a worker's [`ScanScratchCore`]: clones the locator, seeds group dictionaries and buffers,
    /// and fills only the [`HostSource`] tables referenced by `rules`.
    #[cfg(test)]
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    fn open_core<'s, 'p, H>(
        &self,
        shared: &'s FrozenScan<'p, H>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, Self::Locate, H, Self::Worker>
    where
        'p: 's,
        H: HostTablesServicePort;
    /// Opens a worker's [`ScanScratchCore`] lazily: defers per-language [`GroupWorkerState`]
    /// allocation and zero-copy shared host-table attachment until the first file of each language
    /// that this worker actually visits.
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    fn open_core_with_hosts<'s, 'p, H>(
        &'s self,
        shared: &'s SharedScan<'p, H, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, Self::Locate, H, Self::Worker>
    where
        'p: 's,
        H: HostTablesServicePort;
    /// Lazily opens every prepared group matching `language` and attaches its shared host tables
    /// on the worker's first visit to a file of that language.
    fn ensure_language_groups_opened<H>(
        &self,
        core: &mut ScanScratchCore<'_, St::Store, Self::Locate, H, Self::Worker>,
        language: FileLanguage,
    );
}

/// Prepare one scan against the selected host suppliers.
pub trait FilePreparationServicePort<'p, St: StoreFactory, H: HostTablesServicePort + 'p> {
    /// Prepare without packing for worker-local test comparisons.
    #[cfg(test)]
    fn share(self, inputs: ScanInputs<'p>) -> FrozenScan<'p, H>;
    /// Prepare shared packed host tables once per load.
    fn share_with_hosts(
        self,
        inputs: ScanInputs<'p>,
    ) -> SharedScan<'p, H, <St::Store as PackTables>::Packed>;
}
