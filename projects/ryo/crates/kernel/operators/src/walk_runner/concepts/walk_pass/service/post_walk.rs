//! Post-preorder flat token-root, file-root, and line-root execution stages for `WalkPassReader`.

use super::super::types::SpatialMask;
use super::lines::{SpatialSetCache, line_passes_fast_gate};
use super::stream::maybe_flush_slab;
use super::{WalkPassReader, WalkPassService, lines, slice_span};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{
    MatchTarget, NodeStep, RootTokenCache, TokenRootAnchor,
};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::screener::types::TokenRootPlan;
use crate::direct_match::concepts::token_roots::interface::{
    FlatTokenInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::concepts::vm_ir::fused::{
    LineNumberQuery, LiveChunkList, OwnerKindQuery, dispatch_fused_bucket,
};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::ClauseSpatialRef;
use crate::direct_match::schema::{BitWord, ClauseId, ExecutionObserver, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, SyntaxToken};
use ryo_language::{Count, Flag};
use std::mem;

/// Populate active line clauses and spatial collection mask for the current pass.
pub(super) fn prepare_active_lines<Sc, Tr, I, T, O, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
) -> Flag
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    if program.body.line_dispatch.is_empty() == Flag::Lowered
        || program.body.line_prev_dispatch.is_empty() == Flag::Lowered
        || program.body.line_next_dispatch.is_empty() == Flag::Lowered
    {
        for cid in program
            .body
            .line_dispatch
            .clauses()
            .chain(program.body.line_prev_dispatch.clauses())
            .chain(program.body.line_next_dispatch.clauses())
        {
            if reader.owner.clause_bit_set(reader.scratch, cid) == Flag::Raised {
                reader.scratch.active_lines.push(cid);
            }
        }
    }
    let has_active_lines = if reader.scratch.active_lines.is_empty() {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    let SpatialMask {
        mask: sp_mask,
        active: has_sp,
    } = if has_active_lines == Flag::Raised {
        lines::build_spatial_mask(program, &reader.scratch.active_lines)
    } else {
        SpatialMask {
            mask: KindMask::EMPTY,
            active: Flag::Lowered,
        }
    };
    reader.active_spatial_mask = sp_mask;
    reader.has_spatial = has_sp;
    has_active_lines
}

/// Run all active post-preorder root stages (flat tokens, file clauses, line clauses).
pub(super) fn run_post_walk<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    token_plan: &TokenRootPlan,
    has_active_lines: Flag,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = reader.input.program;
    if token_plan.has_flat_tokens == Flag::Lowered
        && program.body.file_clauses.is_empty()
        && has_active_lines == Flag::Lowered
    {
        return Ok(());
    }
    let root = reader.tree.root();
    let root_facts = reader.tree.node(root);
    if token_plan.has_flat_tokens == Flag::Raised {
        run_flat_token_roots(reader, root, root_facts, token_plan, on_chunk)?;
    }
    if !program.body.file_clauses.is_empty() {
        run_file_clauses(reader, root, root_facts, on_chunk)?;
    }
    if has_active_lines == Flag::Raised {
        run_line_clauses(reader, root, root_facts, on_chunk)?;
    }
    Ok(())
}

/// Evaluate context-free flat token-root clauses across the file token stream.
fn run_flat_token_roots<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
    token_plan: &TokenRootPlan,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let root_owner = AncestorFrame {
        node: root,
        kind: root_facts.kind,
    };
    let t_tok = reader
        .input
        .observer
        .stamp(|| reader.owner.instruments.now_ns());
    {
        let active = reader.owner.screener.active_view(&reader.scratch.screener);
        let mut tr = Tr::Session::from((
            &reader.owner.token_roots,
            &mut reader.scratch.token_roots,
            reader.tree,
        ));
        tr.eval_flat(
            active,
            FlatTokenInput {
                program,
                source,
                line_starts: &mut reader.scratch.line_starts,
                selection: token_plan.flat_selection,
            },
            &mut reader.scratch.token_hits,
        )?;
    }
    reader.extra_anc.clear();
    let total = reader.scratch.token_hits.len();
    for idx in 0..total {
        let Some(&hit) = reader.scratch.token_hits.get(idx) else {
            continue;
        };
        let Some(clause) = program.body.clauses.get(hit.cid.0) else {
            continue;
        };
        let kidx = Count(usize::from(u16::from(hit.token.kind)));
        let before_hits = reader.hits.len();
        let t_match = reader
            .input
            .observer
            .on_token_hit_start(kidx, clause.rule, hit.cid, || {
                reader.owner.instruments.now_ns()
            });
        let mut nstep = NodeStep {
            source,
            base_ancestors: &[],
            base_anc_counts: &[],
            extra_ancestors: &mut reader.extra_anc,
            line_starts: &mut reader.scratch.line_starts,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut nstep,
            hits: &mut reader.hits,
        };
        reader.matcher.match_token_root(
            &mut target,
            hit.cid,
            TokenRootAnchor {
                owner: root_owner,
                token: hit.token,
                field_index: hit.field_index,
            },
            clause,
        )?;
        let added = Count(reader.hits.len().saturating_sub(before_hits));
        reader
            .input
            .observer
            .on_token_hit_end(t_match, kidx, clause.rule, hit.cid, added, || {
                reader.owner.instruments.now_ns()
            });
        maybe_flush_slab(&mut reader.hits, on_chunk)?;
    }
    reader
        .input
        .observer
        .on_tokens_end(t_tok, || reader.owner.instruments.now_ns());
    Ok(())
}

/// Evaluate file-root clauses anchored at the syntax tree root.
fn run_file_clauses<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    reader.matcher.begin_node(root, RootTokenCache::Direct);
    for &cid in &program.body.file_clauses {
        if reader.owner.clause_bit_set(reader.scratch, cid) == Flag::Raised
            && let Some(clause) = program.body.clauses.get(cid.0)
        {
            let mut step = NodeStep {
                source,
                base_ancestors: &[],
                base_anc_counts: &[],
                extra_ancestors: &mut reader.extra_anc,
                line_starts: &mut reader.scratch.line_starts,
                line_tokens: &[],
            };
            let mut target = MatchTarget {
                step: &mut step,
                hits: &mut reader.hits,
            };
            reader
                .matcher
                .match_root(&mut target, cid, root, root_facts, clause)?;
            maybe_flush_slab(&mut reader.hits, on_chunk)?;
        }
    }
    Ok(())
}

/// Borrowed per-clause admission bitset for bounded fused-chunk liveness checks (`<= 16` clauses).
#[derive(Clone, Copy)]
pub(super) struct AdmittedBitset<'a>(pub(super) &'a [BitWord]);

impl AdmittedBitset<'_> {
    /// Return `Flag::Raised` iff any clause ID in `clauses` is active in the admission bitset.
    #[inline]
    fn any_live(self, clauses: &[ClauseId]) -> Flag {
        for &cid in clauses {
            if self
                .0
                .get(cid.0 >> 6_u32)
                .is_some_and(|word| (word.0 & (1_u64 << (cid.0 & 63))) != 0)
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }

    /// Append live regex chunk indices for `bucket` under `self` into `out`.
    pub(super) fn collect_live_chunks(self, bucket: &FusedBucket, out: &mut Vec<usize>) {
        for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
            if self.any_live(&chunk.clauses) == Flag::Raised {
                out.push(ci);
            }
        }
    }
}

/// Borrowed context for dispatching one line fused bucket (`current`, `prev`, or `next`).
struct LineBucketDispatch<'a, Node> {
    /// Fused line bucket to probe.
    bucket: &'a FusedBucket,
    /// Precomputed live regex chunk indices for `bucket`.
    live_chunks: &'a [usize],
    /// Probe line bytes matching `bucket`.
    probe_bytes: SourceBytes<'a>,
    /// 1-based line number of `probe_bytes`.
    probe_one_based: LineNumberQuery,
    /// Zero-based target line index to evaluate matching clauses against.
    target_idx: usize,
    /// Root ancestor frame for line evaluations.
    owner: AncestorFrame<Node>,
    /// Pre-split line token spans for the file.
    line_tokens: &'a [SyntaxToken],
}

/// Co-mutated line-clause runner owning the per-file spatial cache and borrowing `WalkPassReader`.
struct LineClauseRunner<'a, 'p, 'r, 'f, Sc, Tr, I, T: SyntaxTreeServicePort, O, MS, TDS, F> {
    /// Mutable borrow of the active walk-pass reader.
    reader: &'r mut WalkPassReader<'a, 'p, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    /// Per-file spatial containment cache for `Outside` / `Inside` line predicates.
    spatial_cache: SpatialSetCache,
    /// Streaming chunk callback invoked whenever `reader.hits` reaches `HIT_SLAB_FLUSH_THRESHOLD`.
    on_chunk: &'f mut F,
}

impl<Sc, Tr, I, T, O, MS, TDS, F> LineClauseRunner<'_, '_, '_, '_, Sc, Tr, I, T, O, MS, TDS, F>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    /// Dispatch one line fused bucket (`current`, `prev`, or `next`) against `req.probe_bytes`
    /// and run every matching admitted line clause against `req.target_idx`.
    fn dispatch_bucket(&mut self, req: &LineBucketDispatch<'_, T::Node>) -> Result<(), WalkError> {
        let program = self.reader.input.program;
        let source = self.reader.input.source;
        let Some(&target_tok) = req.line_tokens.get(req.target_idx) else {
            return Ok(());
        };
        let target_bytes = slice_span(source, target_tok.span)?;
        let reader = &mut *self.reader;
        let spatial_cache = &mut self.spatial_cache;
        let on_chunk = &mut *self.on_chunk;
        dispatch_fused_bucket(
            req.bucket,
            LiveChunkList::Precomputed(req.live_chunks),
            req.probe_bytes.0,
            req.probe_one_based,
            OwnerKindQuery::None,
            |cid| {
                if reader.owner.clause_bit_set(reader.scratch, cid) == Flag::Lowered {
                    return Ok(());
                }
                if line_passes_fast_gate(program, cid, target_tok.span, target_bytes.0)
                    == Flag::Lowered
                {
                    return Ok(());
                }
                let Some(clause) = program.body.clauses.get(cid.0) else {
                    return Ok(());
                };
                match clause.spatial_ref {
                    ClauseSpatialRef::None => {}
                    ClauseSpatialRef::Outside(set_id) => {
                        let kinds = program
                            .body
                            .spatial_sets
                            .get(usize::from(set_id.0))
                            .map_or(&[][..], Box::as_ref);
                        if spatial_cache.line_outside(target_tok.span, set_id, kinds)
                            == Flag::Lowered
                        {
                            return Ok(());
                        }
                    }
                    ClauseSpatialRef::Inside(set_id) => {
                        let kinds = program
                            .body
                            .spatial_sets
                            .get(usize::from(set_id.0))
                            .map_or(&[][..], Box::as_ref);
                        if spatial_cache.line_inside(target_tok.span, set_id, kinds)
                            == Flag::Lowered
                        {
                            return Ok(());
                        }
                    }
                }
                let mut step = NodeStep {
                    source,
                    base_ancestors: &[],
                    base_anc_counts: &[],
                    extra_ancestors: &mut reader.extra_anc,
                    line_starts: &mut reader.scratch.line_starts,
                    line_tokens: req.line_tokens,
                };
                let mut target = MatchTarget {
                    step: &mut step,
                    hits: &mut reader.hits,
                };
                reader.matcher.match_token_root(
                    &mut target,
                    cid,
                    TokenRootAnchor {
                        owner: req.owner,
                        token: target_tok,
                        field_index: Count(req.target_idx),
                    },
                    clause,
                )?;
                maybe_flush_slab(&mut reader.hits, on_chunk)
            },
        )
    }
}

/// Precomputed live regex chunks for the three line dispatch buckets.
struct LiveLineChunks<'a> {
    /// Live chunks for `program.body.line_dispatch`.
    cur: &'a [usize],
    /// Live chunks for `program.body.line_prev_dispatch`.
    prev: &'a [usize],
    /// Live chunks for `program.body.line_next_dispatch`.
    next: &'a [usize],
}

/// Dispatch current, previous, and next line buckets for one file line.
fn dispatch_one_line<Sc, Tr, I, T, O, MS, TDS, F>(
    runner: &mut LineClauseRunner<'_, '_, '_, '_, Sc, Tr, I, T, O, MS, TDS, F>,
    line_idx: usize,
    tok: SyntaxToken,
    owner: AncestorFrame<T::Node>,
    line_tokens: &[SyntaxToken],
    chunks: &LiveLineChunks<'_>,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = runner.reader.input.program;
    let source = runner.reader.input.source;
    let line_bytes = slice_span(source, tok.span)?;
    let one_based = LineNumberQuery::OneBased(line_idx + 1);
    runner.dispatch_bucket(&LineBucketDispatch {
        bucket: &program.body.line_dispatch,
        live_chunks: chunks.cur,
        probe_bytes: line_bytes,
        probe_one_based: one_based,
        target_idx: line_idx,
        owner,
        line_tokens,
    })?;
    if program.body.line_prev_dispatch.is_empty() == Flag::Lowered {
        runner.dispatch_bucket(&LineBucketDispatch {
            bucket: &program.body.line_prev_dispatch,
            live_chunks: chunks.prev,
            probe_bytes: line_bytes,
            probe_one_based: one_based,
            target_idx: line_idx + 1,
            owner,
            line_tokens,
        })?;
    }
    if program.body.line_next_dispatch.is_empty() == Flag::Lowered
        && let Some(prev_idx) = line_idx.checked_sub(1)
    {
        runner.dispatch_bucket(&LineBucketDispatch {
            bucket: &program.body.line_next_dispatch,
            live_chunks: chunks.next,
            probe_bytes: line_bytes,
            probe_one_based: one_based,
            target_idx: prev_idx,
            owner,
            line_tokens,
        })?;
    }
    Ok(())
}

/// Evaluate all active line-root clauses across the file's source lines.
fn run_line_clauses<Sc, Tr, I, T, O, MS, TDS, F>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node, O::MatcherObs>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
    F: FnMut(&mut HitSlab<T::Node>) -> Result<(), WalkError>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let owner = AncestorFrame {
        node: root,
        kind: root_facts.kind,
    };
    let mut line_tokens = mem::take(&mut reader.scratch.line_tokens);
    lines::collect_line_tokens_into(source, &mut line_tokens);
    let mut spatial_cache =
        mem::replace(&mut reader.scratch.spatial_cache, SpatialSetCache::empty());
    spatial_cache.reset_from_collected(
        &reader.scratch.spatial_spans,
        program.body.spatial_sets.len(),
    );
    let mut live_cur = mem::take(&mut reader.scratch.line_live_cur);
    let mut live_prev = mem::take(&mut reader.scratch.line_live_prev);
    let mut live_next = mem::take(&mut reader.scratch.line_live_next);
    {
        let bits = AdmittedBitset(
            reader
                .owner
                .screener
                .active_view(&reader.scratch.screener)
                .admitted_bits,
        );
        bits.collect_live_chunks(&program.body.line_dispatch, &mut live_cur);
        bits.collect_live_chunks(&program.body.line_prev_dispatch, &mut live_prev);
        bits.collect_live_chunks(&program.body.line_next_dispatch, &mut live_next);
    }
    let chunks = LiveLineChunks {
        cur: &live_cur,
        prev: &live_prev,
        next: &live_next,
    };
    let mut runner = LineClauseRunner {
        reader,
        spatial_cache,
        on_chunk,
    };
    let mut outcome: Result<(), WalkError> = Ok(());
    for (line_idx, &tok) in line_tokens.iter().enumerate() {
        if let Err(err) =
            dispatch_one_line(&mut runner, line_idx, tok, owner, &line_tokens, &chunks)
        {
            outcome = Err(err);
            break;
        }
    }
    let LineClauseRunner {
        reader: done_reader,
        spatial_cache: done_cache,
        ..
    } = runner;
    done_reader.scratch.spatial_cache = done_cache;
    done_reader.scratch.line_tokens = line_tokens;
    done_reader.scratch.line_live_cur = live_cur;
    done_reader.scratch.line_live_prev = live_prev;
    done_reader.scratch.line_live_next = live_next;
    outcome
}
