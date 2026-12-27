//! Service port for per-pass preorder tree traversal, trie dispatch, fast gating, and token-root matching.

use super::types::WalkPassInput;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{
    DirectHit, DirectProgram, FileContext, FileScreenFlags, KindFlagBits, SourceBytes,
};
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Per-pass preorder session bound to one syntax tree and one matcher session.
pub trait WalkPassSessionServicePort<Node: Copy + Eq>: PreorderVisitorServicePort<Node> {
    /// Prepare screening, fast-gate, and trie tables for Phase-1 emission.
    fn prepare_emit(&mut self, program: &DirectProgram) -> TokenRootPlan;

    /// Prepare screening, fast-gate, and trie tables for Phase-2 exclusions.
    fn prepare_exclude(&mut self, program: &DirectProgram) -> ExcludePlan;

    /// Dispatch active node and token-root clauses on one visited AST node (out-of-line hot-loop cold body).
    ///
    /// # Errors
    /// Propagates span or tree invariant failures.
    fn visit_active(
        &mut self,
        node: Node,
        facts: NodeFacts,
        kidx: Count,
        kf: KindFlagBits,
        dispatch: ActiveDispatch,
    ) -> Result<(), WalkError>;

    /// Execute one full preorder pass (emit or exclude) plus flat token/file/line-root clauses,
    /// streaming bounded chunks of structural hits through `on_chunk` and leaving any final
    /// remainder in `hits`.
    ///
    /// # Errors
    /// Propagates span, evaluator, or tree invariant failures.
    fn execute_pass<F>(
        &mut self,
        phase: WalkPhase,
        token_plan: TokenRootPlan,
        hits: &mut HitSlab<Node>,
        on_chunk: F,
    ) -> Result<(), WalkError>
    where
        F: FnMut(&mut HitSlab<Node>) -> Result<(), WalkError>;
}

/// Owns screening, fast-gate, and token-root services for one worker.
pub trait WalkPassServicePort {
    /// Per-pass session borrowing `&'p mut Self`, `&'p T`, `&'p mut MS`, `&'p mut TDS`, and `WalkPassInput`.
    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: TrieDispatchSessionServicePort<T::Node> + 'p,
    >: WalkPassSessionServicePort<T::Node>
        + From<(&'p mut Self, &'p T, &'p mut MS, &'p mut TDS, WalkPassInput<'a, 'p>)>
    where
        Self: 'p,
        'a: 'p;

    /// Screen one file before parsing and report whether any clause may match.
    fn screen_file(
        &mut self,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read per-file lexical and flow demand flags after screening.
    fn file_flags(&self) -> FileScreenFlags;

    /// Mark rules that emitted Phase-1 hits without recording exact hit spans.
    fn mark_hit_rules(&mut self, program: &DirectProgram, published: &[DirectHit]) -> Flag;

    /// Mark rules that emitted Phase-1 hits and record exact hit spans for exclude pruning.
    fn mark_hit_rules_with_spans(
        &mut self,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag;
}
