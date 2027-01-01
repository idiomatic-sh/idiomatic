//! Compact post-structural condition evaluator, extents, scoped attribute directives, and comments.

use super::constants::{POINT_BEGIN, POINT_EXCLUSIONS};
use super::interface::{
    EvalFinishOutcome, EvalStreamInput, EvaluatorServicePort, EvaluatorStreamServicePort,
    LexicalEvalStreamServicePort, StreamTarget,
};
use super::schema::{BindingsView, DirectFactEntry, EvalReject, HitBufferLen, PublishedHit};
use super::types::{
    CondEvalScratch, DeferredQueue, EvalByteBuf, EvalCtx, EvalStreamState, ExtractOutState,
    ExtractStreamState, FactView, LazyDirectiveFilter, LazyDirectiveState, OutState, RowFacts,
    RowWorkBufs, StreamEvalScratch,
};
use crate::compare::schema::ExtractedRowList;
use crate::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::CompiledPolicy;
use crate::direct_match::concepts::vm_ir::schema::{LexicalNoNode, SourceBytes};
use crate::direct_match::schema::{
    CompiledCondition, CompiledOrGroup, DirectHit, DirectHitList, DirectProgram, FileContext,
};
use instrumentation::{Instruments, PointName};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, ScopedDirectiveList};
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;
use std::rc::Rc;

mod condition;
mod condition_compare;
mod condition_eval;
mod condition_scratch;
mod deferred;
mod directives;
mod directives_index;
mod directives_parse;
mod directives_scan;
mod extent;
mod extract;
mod lexical;
mod policy;
mod prop_eval;
mod row_eval;
mod scalars;
mod scalars_expand;
mod stream;
mod stream_aux;
mod window;
mod window_eval;
mod window_stream;

/// Minimum `out.published` length before triggering periodic in-place deduplication during chunk flushes.
const COMPACT_PUBLISHED_MIN: usize = 65_536;

/// Granular evaluator measurement points.
enum EvaluatorPoint {
    /// Per-file evaluator stream construction and initial scratch allocations.
    Begin,
    /// Post-structural condition, window, extent, and policy evaluation.
    Evaluate,
    /// Post-structural Phase-2 exclusion evaluation on surviving emit hits.
    EvaluateExclusions,
}

impl From<EvaluatorPoint> for PointName {
    fn from(point: EvaluatorPoint) -> Self {
        match point {
            EvaluatorPoint::Begin => POINT_BEGIN.into(),
            EvaluatorPoint::Evaluate => module_path!().into(),
            EvaluatorPoint::EvaluateExclusions => POINT_EXCLUSIONS.into(),
        }
    }
}

impl<N> OutState<N> {
    /// Construct an empty per-file evaluation accumulator.
    pub(super) fn empty() -> Self {
        Self {
            published: Vec::new(),
            governed: Vec::new(),
            audits: Vec::new(),
            excluded: FxHashSet::with_hasher(FxBuildHasher),
            earliest: FxHashMap::with_hasher(FxBuildHasher),
            scoped_directives: ScopedDirectiveList(Vec::new()),
            scoped_directives_loaded: Flag::Lowered,
        }
    }
}

impl CondEvalScratch<'_> {
    /// Construct empty condition-evaluation scratch with zero eager heap allocations.
    pub(super) const fn empty() -> Self {
        Self {
            frames: Vec::new(),
            lhs_bytes: EvalByteBuf(Vec::new()),
            rhs_bytes: EvalByteBuf(Vec::new()),
        }
    }
}

impl<N> StreamEvalScratch<'_, N> {
    /// Construct empty reusable stream/window evaluation scratch buffers.
    pub(super) fn empty() -> Self {
        Self {
            ops: Vec::new(),
            op_slots: Vec::new(),
            child_counts: Vec::new(),
            children: NodeList(Vec::new()),
            expr_stack: Vec::new(),
            kind_set: FxHashSet::with_hasher(FxBuildHasher),
            distinct_keys: FxHashSet::with_hasher(FxBuildHasher),
            win_values: Vec::new(),
            cond_scratch: CondEvalScratch::empty(),
        }
    }
}

impl<'a, N> RowWorkBufs<'a, N> {
    /// Allocate empty reusable scratch buffers for one file evaluation pass.
    pub(super) fn empty(file: FileContext<'a>, source: SourceBytes<'a>) -> Self {
        Self {
            file,
            source,
            line_starts: Vec::new(),
            rows: Vec::new(),
            next: Vec::new(),
            work: Vec::new(),
            facts: RowFacts::Owned(Vec::new()),
            direct_facts: Vec::new(),
            empty_anc_counts: Rc::from([]),
            eval: StreamEvalScratch::empty(),
        }
    }
}

impl<N> DeferredQueue<N> {
    /// Construct an empty flat deferred queue.
    pub(super) const fn empty() -> Self {
        Self {
            streams: BTreeMap::new(),
            group_entries: Vec::new(),
        }
    }
}

impl<N> ExtractOutState<N> {
    /// Construct an empty per-file extraction state accumulator.
    pub(super) fn empty() -> Self {
        Self {
            accepted: Vec::new(),
            governed_hits: Vec::new(),
            governed_rows: Vec::new(),
            audits: Vec::new(),
            excluded: FxHashSet::with_hasher(FxBuildHasher),
            earliest: FxHashMap::with_hasher(FxBuildHasher),
            scoped_directives: ScopedDirectiveList(Vec::new()),
            scoped_directives_loaded: Flag::Lowered,
        }
    }
}

impl<N> EvalStreamState<'_, N> {
    /// Construct an empty Phase-1/Phase-2 stream state with zero eager heap allocations.
    fn empty() -> Self {
        Self {
            has_audit_clauses: Flag::Lowered,
            has_exclude_deltas: Flag::Lowered,
            saw_any_hits: Flag::Lowered,
            saw_audit_hit: Flag::Lowered,
            seen_rules: Vec::new(),
            out: OutState::empty(),
            buffered_prefix_len: HitBufferLen(0),
            streamable: Vec::new(),
            flush_buf: Vec::new(),
            streamed_counts: Vec::new(),
            deferred: DeferredQueue::empty(),
            directive_filter: LazyDirectiveFilter {
                state: LazyDirectiveState::Uninit,
            },
            next_compact_at: HitBufferLen(COMPACT_PUBLISHED_MIN),
        }
    }

    /// Construct a Phase-1 evaluation stream state precomputed from `program`.
    fn for_program(program: &DirectProgram) -> Self {
        let mut state = Self::empty();
        if program
            .body
            .clauses
            .iter()
            .any(|clause| matches!(clause.policy, CompiledPolicy::AuditComments(_)))
        {
            state.has_audit_clauses = Flag::Raised;
        }
        if !program.body.base_admit.exclude_deltas.is_empty() {
            state.has_exclude_deltas = Flag::Raised;
        }
        state
    }
}

/// Service implementing `EvaluatorServicePort` with flow reachability and instrumentation ports.
pub(super) struct EvaluatorService<G, I> {
    /// Flow-graph reachability service used for `MatchValue::Path` conditions.
    reachability: G,
    /// Instrumentation handle for phase timing.
    instruments: I,
}

impl<G, I> EvaluatorService<G, I>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    /// Construct a new evaluator service bound to `reachability` and `instruments`.
    pub(super) const fn new(reachability: G, instruments: I) -> Self {
        Self {
            reachability,
            instruments,
        }
    }
}

impl<G, I> EvaluatorServicePort for EvaluatorService<G, I>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
{
    type Kit = I;

    type Reachability = G;

    type Stream<
        's,
        T: SyntaxTreeServicePort + 's,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 's,
    >
        = EvaluatorStreamService<'s, Self, T, F>
    where
        Self: 's;

    type LexicalStream<
        's,
        L: LexicalFileServicePort + 's,
        F: FnMut(&[DirectHit]) -> Result<(), WalkError> + 's,
    >
        = LexicalEvalStreamService<'s, Self, L, F>
    where
        Self: 's;

    #[inline]
    fn kit(&self) -> &Self::Kit {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || &self.instruments)
    }

    #[inline]
    fn reachability(&self) -> &Self::Reachability {
        &self.reachability
    }

    fn file_guards_hold(
        &self,
        guards: &[CompiledCondition],
        or_groups: &[CompiledOrGroup],
        file: FileContext<'_>,
    ) -> Flag {
        self.instruments
            .measure_leaf(PointName::from(module_path!()), || {
                let ctx = EvalCtx::<()> {
                    bindings: BindingsView::Slice(&[]),
                    source: SourceBytes(&[]),
                    file,
                    line_starts: &[],
                    facts: FactView::Direct(&[]),
                    ops: &[],
                    anc_counts: &[],
                    anc_count_queries: &[],
                    child_counts: &[],
                    window: Err(EvalReject::Undefined),
                };
                let mut scratch = CondEvalScratch::empty();
                if scratch.file_branch_holds(guards, &ctx) == Flag::Lowered {
                    return Flag::Lowered;
                }
                for group in or_groups {
                    if scratch.file_or_group_holds(group, &ctx) == Flag::Lowered {
                        return Flag::Lowered;
                    }
                }
                Flag::Raised
            })
    }
}

/// Unified incremental per-file stream evaluator bound to one syntax tree and one hit sink.
pub(super) struct EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Immutable borrow of the stateless evaluator service.
    owner: &'s Owner,
    /// Performance instrumentation recorder.
    instruments: &'s Owner::Kit,
    /// Borrowed live syntax tree for the current file.
    tree: &'s T,
    /// Compiled program being evaluated.
    program: &'s DirectProgram,
    /// Full file source bytes.
    source: SourceBytes<'s>,
    /// Reusable per-file row evaluation buffers and lazy line index.
    bufs: RowWorkBufs<'s, T::Node>,
    /// Phase-1 / Phase-2 evaluation state (zero eager heap allocations when unused).
    eval: EvalStreamState<'s, T::Node>,
    /// Stage-1 extraction state (zero eager heap allocations when unused).
    extract: ExtractStreamState<'s, T::Node>,
    /// Bound streaming hit sink.
    sink: &'s mut H,
}

impl<'s, Owner, T, H> EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    /// Construct a stream evaluator bound to `owner`, `instruments`, `tree`, `target`, and `sink`.
    pub(super) fn new<Kit>(
        owner: &'s Owner,
        instruments: &'s Kit,
        tree: &'s T,
        target: StreamTarget<'s>,
        sink: &'s mut H,
    ) -> Self
    where
        Kit: Instruments,
        Owner: EvaluatorServicePort<Kit = Kit>,
    {
        match target {
            StreamTarget::Evaluate(input) => {
                instruments.measure(EvaluatorPoint::Begin.into(), || Self {
                    owner,
                    instruments,
                    tree,
                    program: input.program,
                    source: input.source,
                    bufs: RowWorkBufs::empty(input.file, input.source),
                    eval: EvalStreamState::for_program(input.program),
                    extract: ExtractStreamState {
                        specs: &[],
                        file: input.file,
                        saw_any_hits: Flag::Lowered,
                        out: ExtractOutState::empty(),
                        deferred: DeferredQueue::empty(),
                        cells: Vec::new(),
                    },
                    sink,
                })
            }
            StreamTarget::Exclude(input) => Self {
                owner,
                instruments,
                tree,
                program: input.program,
                source: input.source,
                bufs: RowWorkBufs::empty(input.file, input.source),
                eval: EvalStreamState::empty(),
                extract: ExtractStreamState {
                    specs: &[],
                    file: input.file,
                    saw_any_hits: Flag::Lowered,
                    out: ExtractOutState::empty(),
                    deferred: DeferredQueue::empty(),
                    cells: Vec::new(),
                },
                sink,
            },
            StreamTarget::Extract(input) => Self {
                owner,
                instruments,
                tree,
                program: input.program,
                source: input.source,
                bufs: RowWorkBufs::empty(input.file, input.source),
                eval: EvalStreamState::empty(),
                extract: ExtractStreamState {
                    specs: input.specs,
                    file: input.file,
                    saw_any_hits: Flag::Lowered,
                    out: ExtractOutState::empty(),
                    deferred: DeferredQueue::empty(),
                    cells: Vec::new(),
                },
                sink,
            },
        }
    }

    /// Borrow the owning evaluator's flow-graph reachability collaborator.
    #[inline]
    fn eval_reachability(&self) -> &'s Owner::Reachability {
        self.owner.reachability()
    }
}

impl<'s, Owner, T, H> From<(&'s Owner, &'s T, StreamTarget<'s>, &'s mut H)>
    for EvaluatorStreamService<'s, Owner, T, H>
where
    Owner: EvaluatorServicePort,
    T: SyntaxTreeServicePort,
{
    fn from((owner, tree, target, sink): (&'s Owner, &'s T, StreamTarget<'s>, &'s mut H)) -> Self {
        Self::new(owner, owner.kit(), tree, target, sink)
    }
}

impl<G, I, T, F> EvaluatorStreamServicePort<T::Node>
    for EvaluatorStreamService<'_, EvaluatorService<G, I>, T, F>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    fn push_eval_chunk(&mut self, hits: &mut MatchedHits<T::Node>) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.sort_chunk_cfg_first(hits);
                self.eval_chunk_inner(hits)?;
                self.maybe_flush_streamable()?;
                self.maybe_compact_published();
                Ok(())
            })
    }

    fn has_audit_hits(&self, final_hits: &MatchedHits<T::Node>) -> Flag {
        self.check_has_audit_hits(final_hits)
    }

    fn audit_probe_rules(&self) -> DirectHitList {
        DirectHitList(self.collect_audit_probe_rules())
    }

    fn push_exclude_chunk(&mut self, hits: &MatchedHits<T::Node>) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                self.eval_exclude_chunk_inner(hits)
            })
    }

    fn is_eval_empty_with(&self, final_hits: &MatchedHits<T::Node>) -> Flag {
        if self.eval.saw_any_hits == Flag::Lowered
            && policy::hits_is_empty(final_hits) == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish_eval(
        mut self,
        final_hits: &mut MatchedHits<T::Node>,
    ) -> Result<EvalFinishOutcome, WalkError> {
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                if policy::hits_is_empty(final_hits) == Flag::Lowered {
                    self.sort_chunk_cfg_first(final_hits);
                    self.eval_chunk_inner(final_hits)?;
                    self.maybe_flush_streamable()?;
                    self.maybe_compact_published();
                }
                policy::release_hit_bindings(final_hits);
                self.finish_stream_inner()
            })
    }

    fn finish_exclude(
        self,
        final_hits: &MatchedHits<T::Node>,
        published: &mut DirectHitList,
    ) -> Result<(), WalkError> {
        self.instruments
            .measure(EvaluatorPoint::EvaluateExclusions.into(), || {
                self.finish_exclude_stream(final_hits, &mut published.0)
            })
    }

    fn push_extract_chunk(&mut self, hits: &mut MatchedHits<T::Node>) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_extract_chunk(hits)
            })
    }

    fn is_extract_empty_with(&self, final_hits: &MatchedHits<T::Node>) -> Flag {
        if self.extract.saw_any_hits == Flag::Lowered
            && policy::hits_is_empty(final_hits) == Flag::Raised
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish_extract(
        self,
        final_hits: &mut MatchedHits<T::Node>,
    ) -> Result<ExtractedRowList, WalkError> {
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.finish_extract_stream(final_hits).map(ExtractedRowList)
            })
    }
}

/// Streaming lexical-only evaluator for rejected files exposing `LexicalFileServicePort`.
pub(super) struct LexicalEvalStreamService<'s, Owner, L, H>
where
    Owner: EvaluatorServicePort,
{
    /// Immutable borrow of the stateless evaluator service.
    owner: &'s Owner,
    /// Performance instrumentation recorder.
    instruments: &'s Owner::Kit,
    /// Borrowed lexical-only file view.
    lexical: &'s L,
    /// Compiled pack program.
    program: &'s DirectProgram,
    /// File path and metadata context.
    file: FileContext<'s>,
    /// Raw UTF-8 source bytes.
    source: SourceBytes<'s>,
    /// Bound streaming hit sink.
    sink: &'s mut H,
    /// Raised once any non-empty lexical hit chunk has been processed.
    saw_any_hits: Flag,
    /// Accumulated evaluation output (published + comment-governed).
    out: OutState<LexicalNoNode>,
    /// Leading prefix length of `out.published` already partitioned as non-streamable.
    buffered_prefix_len: HitBufferLen,
    /// Reusable staging buffer used only when flushing `>= LEXICAL_DIRECT_HIT_FLUSH_THRESHOLD` hits.
    streamable: Vec<PublishedHit<LexicalNoNode>>,
    /// Reusable bounded flush buffer projecting deduplicated `streamable` hits into `DirectHit`s.
    flush_buf: Vec<DirectHit>,
    /// Per-rule count of hits already flushed to the streaming sink.
    streamed_counts: Vec<Count>,
    /// Lazily populated physical line-start offsets.
    line_starts: Vec<Count>,
    /// Reusable per-hit materialized token facts.
    direct_facts: Vec<DirectFactEntry>,
    /// Reusable scalar condition scratch.
    cond_scratch: CondEvalScratch<'s>,
}

impl<'s, Owner, L, H> LexicalEvalStreamService<'s, Owner, L, H>
where
    Owner: EvaluatorServicePort,
{
    /// Construct a fresh lexical-only evaluation stream bound to `owner`, `instruments`, `lexical`, inputs, and `sink`.
    pub(super) fn new<Kit>(
        owner: &'s Owner,
        instruments: &'s Kit,
        lexical: &'s L,
        input: EvalStreamInput<'s>,
        sink: &'s mut H,
    ) -> Self
    where
        Kit: Instruments,
        Owner: EvaluatorServicePort<Kit = Kit>,
    {
        Self {
            owner,
            instruments,
            lexical,
            program: input.program,
            file: input.file,
            source: input.source,
            sink,
            saw_any_hits: Flag::Lowered,
            out: OutState::empty(),
            buffered_prefix_len: HitBufferLen(0),
            streamable: Vec::new(),
            flush_buf: Vec::new(),
            streamed_counts: Vec::new(),
            line_starts: Vec::new(),
            direct_facts: Vec::new(),
            cond_scratch: CondEvalScratch::empty(),
        }
    }
}

impl<'s, Owner, L, H> From<(&'s Owner, &'s L, EvalStreamInput<'s>, &'s mut H)>
    for LexicalEvalStreamService<'s, Owner, L, H>
where
    Owner: EvaluatorServicePort,
{
    fn from(
        (owner, lexical, input, sink): (&'s Owner, &'s L, EvalStreamInput<'s>, &'s mut H),
    ) -> Self {
        Self::new(owner, owner.kit(), lexical, input, sink)
    }
}

impl<G, I, L, F> LexicalEvalStreamServicePort
    for LexicalEvalStreamService<'_, EvaluatorService<G, I>, L, F>
where
    G: FlowReachabilityServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&[DirectHit]) -> Result<(), WalkError>,
{
    fn push_lexical_chunk(
        &mut self,
        hits: &mut MatchedHits<LexicalNoNode>,
    ) -> Result<(), WalkError> {
        if policy::hits_is_empty(hits) == Flag::Raised {
            return Ok(());
        }
        self.instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.eval_lexical_chunk(hits)
            })
    }

    fn is_lexical_empty_with(&self, final_hits: &MatchedHits<LexicalNoNode>) -> Flag {
        if self.saw_any_hits == Flag::Lowered && policy::hits_is_empty(final_hits) == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    fn finish_lexical(
        self,
        final_hits: &mut MatchedHits<LexicalNoNode>,
    ) -> Result<EvalFinishOutcome, WalkError> {
        self.owner
            .instruments
            .measure(EvaluatorPoint::Evaluate.into(), || {
                self.finish_lexical_stream(final_hits)
            })
    }
}
