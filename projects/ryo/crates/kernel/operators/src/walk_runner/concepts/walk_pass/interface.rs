//! Stateless service port for per-pass preorder tree traversal, binding-root dispatch, and lexical walks.

use super::types::{WalkPassInput, WalkPassScratch, WalkPassSessionBind};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagSessionServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::screener::types::{ExcludePlan, TokenRootPlan};
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::concepts::vm_ir::schema::{KindFlagBits, LexicalNoNode, SourceBytes};
use crate::direct_match::schema::{DirectHit, DirectProgram, FileContext, FileScreenFlags};
use crate::walk_runner::types::{ActiveDispatch, WalkPhase};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;
use ryo_language::walk::concepts::tree_consumer::interface::TreeWalkServicePort;
use ryo_language::{Count, Flag};

/// Per-pass preorder session bound to one syntax tree, matcher session, trie session, and chunk sink.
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
    /// token/file/line-root clauses, streaming bounded chunks of structural hits through the session's
    /// bound chunk handler and leaving any final remainder in `hits`.
    ///
    /// # Errors
    /// Propagates span, evaluator, or tree invariant failures.
    fn execute_pass(
        &mut self,
        phase: WalkPhase,
        token_plan: TokenRootPlan,
        hits: &mut MatchedHits<Node>,
    ) -> Result<(), WalkError>;
}

/// Stateless walk-pass executor driving screening, preorder/binding-root passes, and lexical passes.
pub trait WalkPassServicePort {
    /// Screener collaborator owned by this walk-pass service.
    type Screener: ScreenerServicePort;

    /// Token-roots collaborator owned by this walk-pass service.
    type TokenRoots: TokenRootsServicePort;

    /// Instrumentation kit owned by this walk-pass service.
    type Kit: Instruments;

    /// Per-pass session opened via `WalkPassSessionBind`.
    type Session<
        'a,
        'p,
        T: SyntaxTreeServicePort + 'p,
        MS: MatcherSessionServicePort<T::Node> + 'p,
        TDS: DecisionDagSessionServicePort<T::Node> + 'p,
        F: FnMut(&mut MatchedHits<T::Node>) -> Result<(), WalkError> + 'p,
    >: WalkPassSessionServicePort<T::Node>
        + From<WalkPassSessionBind<'a, 'p, Self, T, MS, TDS, F>>
    where
        Self: 'p + Sized,
        'a: 'p;

    /// Rejected-file lexical walk session streaming bounded `MatchedHits<LexicalNoNode>` chunks
    /// directly over `LexicalFileServicePort` with zero AST walk and zero fake AST nodes.
    type LexicalWalk<
        'a,
        'p,
        L: LexicalFileServicePort + 'p,
        F: FnMut(&mut MatchedHits<LexicalNoNode>) -> Result<(), WalkError> + 'p,
    >: TreeWalkServicePort
        + From<(
            &'p Self,
            &'p mut WalkPassScratch,
            &'p L,
            WalkPassInput<'a, 'p>,
            F,
        )>
    where
        Self: 'p,
        'a: 'p;

    /// Borrow the injected screener collaborator.
    fn screener(&self) -> &Self::Screener;

    /// Borrow the injected token-roots collaborator.
    fn token_roots(&self) -> &Self::TokenRoots;

    /// Borrow the injected instrumentation kit.
    fn pass_kit(&self) -> &Self::Kit;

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
}
