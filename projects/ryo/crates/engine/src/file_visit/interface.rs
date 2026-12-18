//! The `file_visit` contract.
use super::types::{ScanScratchCore, SharedScan};
use crate::host_tables::interface::HostTablesServicePort;
use crate::scan::types::{FileLanguage, JobRules, ScanInputs};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::interface::LocateServicePort;

/// Worker behavior supplied to the scan factory.
pub trait FileVisitServicePort<St: StoreFactory>: Send + Sync {
    /// Operator runner chosen for each worker store.
    type Worker: RunServicePort<St::Store>;
    /// Line and column resolver.
    type Locate: LocateServicePort;
    /// Host suppliers and per-language source-word classifiers (plus unclaimed fallback)
    /// are bound before preparation sees request data.
    type Preparation<'a, 'p, H, W>: From<(&'a Self, &'p [H], &'p [W], &'p W)>
        + FilePreparationServicePort<'p, St, H, W>
    where
        Self: 'a,
        H: HostTablesServicePort + 'p,
        W: SourceWordsServicePort + 'p;
    /// Worker core bound for lazy per-language group opening.
    type LanguageOpener<'a, 's>: From<(
            &'a Self,
            &'a mut ScanScratchCore<'s, St::Store, Self::Locate, Self::Worker>,
        )> + LanguageGroupsServicePort
    where
        's: 'a,
        Self: 'a,
        St::Store: 'a,
        Self::Locate: 'a,
        Self::Worker: 'a;

    /// Opens a worker's [`ScanScratchCore`] lazily: defers per-language [`GroupWorkerState`]
    /// allocation and zero-copy shared host-table attachment until the first file of each language
    /// that this worker actually visits.
    #[must_use = "Store the opened ScanScratchCore inside ScanScratch."]
    fn open_core_with_hosts<'s, 'p>(
        &'s self,
        shared: &'s SharedScan<'p, <St::Store as PackTables>::Packed>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> ScanScratchCore<'s, St::Store, Self::Locate, Self::Worker>
    where
        'p: 's;
}

/// Prepare one scan against the selected host suppliers and source-word classifiers.
pub trait FilePreparationServicePort<
    'p,
    St: StoreFactory,
    H: HostTablesServicePort + 'p,
    W: SourceWordsServicePort + 'p,
>
{
    /// Prepare shared packed host tables once per load.
    fn share_with_hosts(
        self,
        inputs: ScanInputs<'p>,
    ) -> SharedScan<'p, <St::Store as PackTables>::Packed>;
}

/// Lazily open prepared language groups on a bound worker core.
pub trait LanguageGroupsServicePort {
    /// Lazily opens every prepared group matching `language` and attaches its shared host tables
    /// on the worker's first visit to a file of that language.
    fn ensure_language_groups_opened(&mut self, language: FileLanguage);
}
