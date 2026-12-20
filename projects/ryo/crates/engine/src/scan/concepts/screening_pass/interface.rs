//! Screen a borrowed file against worker-bound policies.
use super::types::{FileLend, ScreenedFile, WordProjectionRequest};
use crate::file_visit::types::{FileDemand, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::concepts::word_projection::interface::WordProjectionServicePort;
use crate::scan::types::ScanFile;
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::NonAsciiBareWord;
use crate::screen::types::PositionWordBuffer;

use instrumentation::Instruments;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;

use ryo_operators::run::interface::RunServicePort;
use ryo_relations::terms::types::Symbol;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Coordinates pre-fill contents and post-fill checks.
pub trait ScreeningPassServicePort<Kit: Instruments>: Send + Sync {
    /// Selected screening policy for scratch cleanup.
    type Screen: ScreenServicePort;
    /// Word projection and rule grouping policy.
    type Projection: WordProjectionServicePort + Send + Sync;
    /// Pre-checks upfront relation indexing and filling policy.
    type Upfront: UpfrontFillServicePort<Instruments = Kit> + Send + Sync;
    /// Share this worker policy with evaluation.
    fn screen(&self) -> &Self::Screen;
    /// Borrow the selected grouping and field projection policy.
    fn projection(&self) -> &Self::Projection;
    /// Borrow the selected upfront-fill policy.
    fn upfront(&self) -> &Self::Upfront;
    /// Borrow the worker recorder for screening phase spans.
    fn instruments(&self) -> &Kit;
    /// Borrowed worker for the active file.
    type File<'a, 's, 'f, 'l, 't, S, L, P, F, R>: From<(
            &'a Self,
            &'a ScanFile<'f>,
            &'a [P],
            FileLend<'l, 't, F>,
            &'a mut ScanScratch<'s, S, L, (), Kit, R>,
        )> + ScreenedFileServicePort
    where
        Self: 'a,
        's: 'a,
        'f: 'a,
        't: 'l,
        'l: 'a,
        S: Tables + 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<Kit> + 'a,
        F: FactAccess + 'l,
        R: RunServicePort<S> + 'a;
    /// Map available token symbols to run words while tracking non-ASCII bare identifiers.
    fn project_position_words(
        &self,
        tokens: &[Symbol],
        symbols: &Symbols,
        request: WordProjectionRequest<'_>,
        dict: &mut Dictionary,
        cache: &mut PositionWordBuffer,
        out: &mut PositionWordBuffer,
    ) -> NonAsciiBareWord;
}
/// A single file screening run.
pub trait ScreenedFileServicePort {
    /// Screen runnable bindings while preserving slots for initial refusals.
    fn pass(self, demand: &FileDemand) -> ScreenedFile;
}
