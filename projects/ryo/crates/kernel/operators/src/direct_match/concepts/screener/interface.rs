//! Service port for pre-parse file screening and post-parse active table preparation.

use super::types::{ActiveScreenView, ExcludePlan, TokenRootPlan};
use crate::direct_match::schema::{
    DirectHit, DirectProgram, FileContext, FileScreenFlags, SourceBytes,
};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Per-file table preparation session borrowing one screener and one live syntax tree.
pub trait ScreenerTableSessionServicePort {
    /// Populate per-file trie liveness, kind flags, and token-root plan after parsing.
    fn prepare_tables(&mut self, program: &DirectProgram, source: SourceBytes<'_>)
    -> TokenRootPlan;

    /// Populate targeted Phase-2 tables strictly for admitted `exclude` clauses of rules that hit.
    fn prepare_exclude_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> ExcludePlan;
}

/// Screens files before parsing and prepares per-file active trie/kind/token tables.
pub trait ScreenerServicePort {
    /// Per-file session handle borrowing `&'a mut Self` and `&'a T`.
    type TableSession<'a, T: SyntaxTreeServicePort + 'a>: ScreenerTableSessionServicePort
        + From<(&'a mut Self, &'a T)>
    where
        Self: 'a;

    /// Run file guards, literal screens, regex screens, and base-admit merge before parsing.
    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read current per-file demand flags after screening.
    fn file_flags(&self) -> FileScreenFlags;

    /// Borrow active per-file admission, kind-flag, trie-liveness, and token-root slices.
    fn active_view(&self) -> ActiveScreenView<'_>;

    /// Record which rules produced Phase-1 emit hits without recording exact hit spans.
    fn mark_hit_rules(&mut self, program: &DirectProgram, hits: &[DirectHit]) -> Flag;

    /// Record which rules produced Phase-1 emit hits along with exact hit spans for exclude pruning.
    fn mark_hit_rules_with_spans(&mut self, program: &DirectProgram, hits: &[DirectHit]) -> Flag;
}
