//! Per-file `ScreeningPassServicePort` contract called inside the language lend.

use super::types::{FileLend, ScreenedFile};
use super::types::{GroupViewInputs, LazyScreenHandles, WordProjectionMode};
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_inputs::types::{FileFactCache, FileInputs, RunWordsView};
use crate::scan::concepts::file_visit::types::ScanScratch;
use crate::scan::types::FileBytes;
use crate::scan::types::ScanFile;
use crate::screen::types::NonAsciiBareWord;
use ryo_language::FileProject;
use ryo_symbols::{intern::types::Dictionary, lookup::types::TextId};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::FileColumns;

/// Screens enabled bindings once per file using the lent file and worker scratch.
pub trait ScreeningPassServicePort<I: instrumentation::Instruments>: Send + Sync {
    /// Drives pre-fill contents screening, up-front filling, and post-fill witness checks.
    fn pass<S, L, H, P, O, F>(
        &self,
        file: &ScanFile<'_, P, O>,
        lend: FileLend<'_, '_, F>,
        scratch: &mut ScanScratch<'_, S, L, H, (), I>,
    ) -> ScreenedFile
    where
        S: Tables,
        L: Locate,
        P: crate::scan::concepts::crossing_origins::interface::ProjectTables<I>,
        O: FileProject,
        F: FactAccess;
}

/// Internal projections shared by both phases of the pass.
pub(crate) trait ScreeningViews<D, Tab, Lookup>
where
    D: ryo_symbols::intern::interface::InternServicePort,
    Tab: ryo_table::table::interface::TableServicePort,
    Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
{
    /// Builds a `FileInputs` view over `inputs` for `Screen::contents`/`checks`.
    #[must_use = "Pass the built FileInputs view into Screen::contents or Screen::checks."]
    fn make_screen_view<'a, 'f, S, F>(
        &'a self,
        inputs: &'a GroupViewInputs<'a, S>,
        tree: &'a FileColumns,
        cache: &'a FileFactCache<S>,
        run_words: RunWordsView<'a>,
        lazy: Option<LazyScreenHandles<'a, 'f, S, F>>,
    ) -> FileInputs<'a, 'f, S, F, D, Tab, Lookup>
    where
        S: Tables,
        F: FactAccess;
    /// Projects per-element language `Symbol` words into run dictionary `TextId`s using a dense
    /// per-file `Symbol -> TextId` cache (`cache`) and either read-only lookup (`FindOnly`) or
    /// full interning (`Intern`). Returns `NonAsciiBareWord::Present` if any distinct token is a
    /// bare non-ASCII identifier-like word whose Unicode normalization could differ from raw bytes.
    fn project_position_words<F>(
        &self,
        lend: &FileLend<'_, '_, F>,
        source: FileBytes<'_>,
        dict: &mut Dictionary,
        mode: WordProjectionMode,
        cache: &mut Vec<TextId>,
        out: &mut Vec<TextId>,
    ) -> NonAsciiBareWord
    where
        F: FactAccess;
}
