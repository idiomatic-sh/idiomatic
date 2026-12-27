//! Stateless service port for per-pass preorder tree traversal, binding-root dispatch, and lexical walks.

use super::types::{WalkPassInput, WalkPassScratch};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{
    DirectHit, DirectProgram, ExecutionObserver, FileContext, FileScreenFlags, KindFlagBits,
    LexicalNoNode, SourceBytes,
};
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::{
    LexicalFileServicePort, PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::{Count, Flag};

/// Per-pass preorder session bound to one syntax tree and one matcher session.
pub trait WalkPassSessionServicePort<Node: Copy + Eq>: PreorderVisitorServicePort<Node> {
    /// Prepare screening, fast-gate, semantic-summary, and trie tables for Phase-1 emission.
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

    /// Execute one full preorder pass (emit or exclude), indexed binding-root dispatch, plus flat
    /// token/file/line-root clauses, streaming bounded chunks of structural hits through `on_chunk`
    /// and leaving any final remainder in `hits`.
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

/// Stateless walk-pass executor driving screening, preorder/binding-root passes, and lexical passes.
pub trait WalkPassServicePort {
    /// Per-pass session borrowing `&'p Self`, `&'p mut WalkPassScratch`, `&'p T`, `&'p mut MS`,
    /// `&'p mut TDS`, and `WalkPassInput<'a, 'p, O>`.
    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        O: ExecutionObserver + 'p,
        MS: MatcherSessionServicePort<T::Node, O::MatcherObs> + 'p,
        TDS: TrieDispatchSessionServicePort<T::Node> + 'p,
    >: WalkPassSessionServicePort<T::Node>
        + From<(
            &'p Self,
            &'p mut WalkPassScratch,
            &'p T,
            &'p mut MS,
            &'p mut TDS,
            WalkPassInput<'a, 'p, O>,
        )>
    where
        Self: 'p,
        'a: 'p;

    /// Allocate fresh reusable per-worker walk-pass scratch buffers.
    fn new_scratch(&self) -> WalkPassScratch;

    /// Screen one file before parsing and report whether any clause may match.
    fn screen_file(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        file: FileContext<'_>,
        src: SourceBytes<'_>,
    ) -> Flag;

    /// Read per-file lexical and flow demand flags after screening.
    fn file_flags(&self, scratch: &WalkPassScratch) -> FileScreenFlags;

    /// Mark rules that emitted Phase-1 hits without recording exact hit spans.
    fn mark_hit_rules(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag;

    /// Mark rules that emitted Phase-1 hits and record exact hit spans for exclude pruning.
    fn mark_hit_rules_with_spans(
        &self,
        scratch: &mut WalkPassScratch,
        program: &DirectProgram,
        published: &[DirectHit],
    ) -> Flag;

    /// Execute admitted syntax-independent file, line, and flat token-root clauses directly over a
    /// rejected file's `LexicalFileServicePort` with zero AST walk and zero fake AST nodes.
    ///
    /// # Errors
    /// Propagates span, token-fact, or evaluator failures.
    fn execute_lexical_pass<L, O, F>(
        &self,
        scratch: &mut WalkPassScratch,
        lexical: &L,
        input: WalkPassInput<'_, '_, O>,
        hits: &mut HitSlab<LexicalNoNode>,
        on_chunk: F,
    ) -> Result<(), WalkError>
    where
        L: LexicalFileServicePort,
        O: ExecutionObserver,
        F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>;
}
