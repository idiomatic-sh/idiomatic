//! Stateless service port for pre-parse file screening and post-parse active table preparation.

use super::types::{
    ActiveScreenView, ExcludePlan, LexicalRootPlan, ScreenerScratch, TokenRootPlan,
};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, FileScreenFlags};
use ryo_language::Flag;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;

/// Per-file table preparation session borrowing one stateless screener, worker scratch, and live tree.
pub trait ScreenerTableSessionServicePort {
    /// Populate per-file trie liveness, kind flags, semantic summary pruning, and token-root plan after parsing.
    fn prepare_tables(&mut self, program: &DirectProgram, source: SourceBytes<'_>)
    -> TokenRootPlan;

    /// Populate targeted Phase-2 tables strictly for admitted `exclude` clauses of rules that hit.
    fn prepare_exclude_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> ExcludePlan;
}

/// Per-file lexical table preparation session borrowing one stateless screener, worker scratch, and lexical file.
pub trait ScreenerLexicalSessionServicePort {
    /// Filter admitted clauses against the lexical file's token-kind masks and compute flat token selection.
    fn prepare_lexical_tables(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> LexicalRootPlan;
}

/// Stateless screener evaluating pre-parse gates and preparing per-file active tables in `ScreenerScratch`.
pub trait ScreenerServicePort {
    /// Per-file session handle borrowing `&'a Self`, `&'a mut ScreenerScratch`, and `&'a T`.
    type TableSession<'a, T: SyntaxTreeServicePort + 'a>: ScreenerTableSessionServicePort
        + From<(&'a Self, &'a mut ScreenerScratch, &'a T)>
    where
        Self: 'a;

    /// Per-file lexical session handle borrowing `&'a Self`, `&'a mut ScreenerScratch`, and `&'a L`.
    type LexicalSession<'a, L: LexicalFileServicePort + 'a>: ScreenerLexicalSessionServicePort
        + From<(&'a Self, &'a mut ScreenerScratch, &'a L)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker screening scratch buffers.
    fn new_scratch(&self) -> ScreenerScratch;

    /// Run file guards, literal screens, regex screens, and base-admit merge before parsing.
    fn screen_file(
        &self,
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read current per-file demand flags after screening.
    fn file_flags(&self, scratch: &ScreenerScratch) -> FileScreenFlags;

    /// Borrow active per-file admission, kind-flag, trie-liveness, semantic-summary, and token-root slices.
    fn active_view<'a>(&self, scratch: &'a ScreenerScratch) -> ActiveScreenView<'a>;

    /// Record which rules produced Phase-1 emit hits without recording exact hit spans.
    fn mark_hit_rules(
        &self,
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag;

    /// Record which rules produced Phase-1 emit hits along with exact hit spans for exclude pruning.
    fn mark_hit_rules_with_spans(
        &self,
        scratch: &mut ScreenerScratch,
        program: &DirectProgram,
        hits: &[DirectHit],
    ) -> Flag;
}
