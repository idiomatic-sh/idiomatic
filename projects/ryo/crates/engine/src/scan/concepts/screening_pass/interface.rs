//! Per-file `ScreeningPass` contract called inside the language lend.

use super::types::{FileLend, ScreenedFile};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::types::ScanFile;
use ryo_language::FileProject;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Screens enabled bindings once per file using the lent file and worker scratch.
pub trait ScreeningPass<S: Tables, L: Locate, H, P, I>: Send + Sync {
    /// Drives pre-fill contents screening, up-front filling, and post-fill witness checks.
    fn pass<O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        lend: FileLend<'_, '_, F, I>,
        scratch: &mut ScanScratch<'_, S, L, H, (), I>,
    ) -> ScreenedFile
    where
        O: FileProject,
        F: FactAccess<I>;
}
