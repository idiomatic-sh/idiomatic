//! Screen a borrowed file against worker-bound policies.
use super::types::{FileLend, ScreenedFile, WordProjectionMode};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::types::{FileBytes, ScanFile};
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::NonAsciiBareWord;
use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;

use ryo_operators::run::interface::RunServicePort;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::TextId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Coordinates pre-fill contents and post-fill checks.
pub trait ScreeningPassServicePort<Kit: Instruments>: Send + Sync {
    /// Selected screening policy for scratch cleanup.
    type Screen: ScreenServicePort;
    /// Share this worker policy with evaluation.
    fn screen(&self) -> &Self::Screen;
    /// Borrowed worker for the active file.
    type File<'a, 's, 'f, 'l, 't, S, L, H, P, F, R>: From<(
            &'a Self,
            &'a ScanFile<'f>,
            &'a [P],
            FileLend<'l, 't, F>,
            &'a mut ScanScratch<'s, S, L, H, (), Kit, R>,
        )> + ScreenedFileServicePort
    where
        Self: 'a,
        's: 'a,
        'f: 'a,
        't: 'l,
        'l: 'a,
        S: Tables + 'a,
        L: Locate + 'a,
        H: 's,
        P: ProjectTablesServicePort<Kit> + 'a,
        F: FactAccess + 'l,
        R: RunServicePort<S> + 'a;
    /// Map available token symbols to run words while tracking non-ASCII bare identifiers.
    fn project_position_words(
        &self,
        tokens: &[Symbol],
        symbols: &Symbols,
        source: FileBytes<'_>,
        dict: &mut Dictionary,
        mode: WordProjectionMode,
        cache: &mut Vec<TextId>,
        out: &mut Vec<TextId>,
    ) -> NonAsciiBareWord;
}
/// A single file screening run.
pub trait ScreenedFileServicePort {
    /// Compute verdicts for every enabled binding.
    fn pass(self) -> ScreenedFile;
}
