//! Service port for traversing the contiguous arena register-carrying `DispatchTrie`.

use crate::direct_match::concepts::screener::types::ActiveScreenView;
use crate::direct_match::concepts::vm_ir::schema::TrieId;
use crate::direct_match::concepts::vm_ir::trie::MAX_DAG_RESUME_NODES;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::{ClauseId, DedupGen, DirectProgram, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::Count;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::NodeFacts;

/// Compact inline pre-seeded node bundle handed off from `decision_dag` to `matcher` at `resume_pc`.
#[derive(Clone, Copy, Debug)]
pub struct DagResumeHit<Node> {
    /// Target clause ordinal.
    pub cid: ClauseId,
    /// Index into `DirectProgramBody::resume_specs`.
    pub spec_id: u16,
    /// Number of populated node slots in `nodes` (`1..=MAX_DAG_RESUME_NODES`).
    pub node_len: u8,
    /// Inline pre-resolved trail nodes aligned with `DagResumeSpec::trail_indices`.
    pub nodes: [Node; MAX_DAG_RESUME_NODES],
}

/// Output sinks populated by one fused decision-DAG dispatch step.
#[derive(Debug)]
pub struct DecisionDagOutput<'a, Node> {
    /// Tail candidate clauses still requiring full structural VM matching from `pc = 0`.
    pub candidates: &'a mut Vec<ClauseId>,
    /// Prefix-proven candidates resuming in `matcher` at `resume_pc`.
    pub resumes: &'a mut Vec<DagResumeHit<Node>>,
    /// Flat hit slab receiving 100% DAG-proven direct-emitted hits (zero `matcher` call).
    pub hits: &'a mut HitSlab<Node>,
}

/// Reusable per-worker deduplication scratch owned outside stateless [`DecisionDagServicePort`].
#[derive(Debug)]
pub struct DecisionDagScratch {
    /// Monotonic generation counter incremented when fan-out requires deduplication.
    pub(super) node_gen: DedupGen,
    /// Last generation in which each clause was emitted.
    pub(super) dispatched_gen: Vec<DedupGen>,
    /// Current generation epoch used to detect wrap-around.
    pub(super) gen_epoch: DedupGen,
    /// Total hits emitted directly by `DirectLeaf` / `LeafOverride::Direct` (diagnostic counter).
    pub(super) direct_leaf_emits: u64,
    /// Total candidates handed off via `ResumeLeaf` / `LeafOverride::Resume` (diagnostic counter).
    pub(super) resume_leaf_emits: u64,
}

impl DecisionDagScratch {
    /// Allocate fresh empty trie-dispatch deduplication scratch.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            node_gen: DedupGen(0),
            dispatched_gen: Vec::new(),
            gen_epoch: DedupGen(0),
            direct_leaf_emits: 0,
            resume_leaf_emits: 0,
        }
    }

    /// Inspect total direct-leaf hits emitted on this worker scratch (unit tests only).
    #[cfg(test)]
    pub(crate) const fn direct_leaf_emits_for_test(&self) -> u64 {
        self.direct_leaf_emits
    }

    /// Inspect total resume-leaf handoffs emitted on this worker scratch (unit tests only).
    #[cfg(test)]
    pub(crate) const fn resume_leaf_emits_for_test(&self) -> u64 {
        self.resume_leaf_emits
    }
}

/// Borrowed inputs for dispatching one AST node through a compiled `DispatchTrie`.
#[derive(Debug)]
pub struct DecisionDagInput<'a, Node> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Full UTF-8 source bytes for the file.
    pub source: SourceBytes<'a>,
    /// Current ancestor chain from `direct_walk`.
    pub ancestors: &'a [AncestorFrame<Node>],
    /// Visited root node.
    pub root: Node,
    /// Visited root node facts.
    pub root_facts: NodeFacts,
    /// Source slice covering `root_facts.span`.
    pub nbytes: SourceBytes<'a>,
    /// Entry trie node identifier.
    pub trie_id: TrieId,
    /// Bitmask of currently active hoisted scoped ancestor guards on the walk stack.
    pub active_guards: u64,
}

/// Per-file trie dispatch session borrowing one stateless service, worker scratch, and one live syntax tree.
pub trait DecisionDagSessionServicePort<Node> {
    /// Walk `input.trie_id` starting at `input.root`, writing direct hits to `out.hits`,
    /// prefix-resumes to `out.resumes`, and full-VM candidates to `out.candidates`.
    ///
    /// # Errors
    /// Propagates tree fact or span errors.
    fn dispatch(
        &mut self,
        active: ActiveScreenView<'_>,
        input: DecisionDagInput<'_, Node>,
        out: DecisionDagOutput<'_, Node>,
    ) -> Result<(), WalkError>;
}

/// Stateless evaluator of register-carrying `DispatchTrie` delivering direct hits, resumes, and candidates.
pub trait DecisionDagServicePort {
    /// Per-file session borrowing `&'a Self`, `&'a mut DecisionDagScratch`, and `&'a T`.
    type Session<'a, T: SyntaxTreeServicePort + 'a>: DecisionDagSessionServicePort<T::Node>
        + From<(&'a Self, &'a mut DecisionDagScratch, &'a T)>
    where
        Self: 'a;

    /// Allocate fresh reusable per-worker trie-dispatch scratch.
    fn new_scratch(&self) -> DecisionDagScratch;

    /// Reset per-file deduplication state in `scratch` before starting a new file walk.
    fn reset_file(&self, scratch: &mut DecisionDagScratch, clause_count: Count);
}
