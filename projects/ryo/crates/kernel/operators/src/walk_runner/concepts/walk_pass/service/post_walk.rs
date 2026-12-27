//! Post-preorder flat token-root, file-root, and line-root execution stages for `WalkPassReader`.

use super::lines::{SpatialSetCache, line_passes_fast_gate};
use super::profile::{
    clock_timing, merge_breakdown, record_dispatch, record_hits, record_match_done,
};
use super::{PassClock, PassStamp, WalkPassReader, WalkPassService, lines, slice_span};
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
use crate::direct_match::schema::internal::ClauseSpatialRef;
use crate::direct_match::schema::{BitWord, ClauseId, MatcherTiming, Nanos, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::WalkProfile;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{Count, Flag};

/// Evaluate context-free flat token-root clauses across the file token stream.
pub(super) fn run_flat_token_roots<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
    token_plan: &TokenRootPlan,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let root_owner = AncestorFrame {
        node: root,
        kind: root_facts.kind,
    };
    let t_tok = reader.owner.stamp(reader.input.profile);
    let mut tok_clock = reader.new_clock();
    {
        let active = reader.owner.screener.active_view();
        let mut tr = Tr::Session::from((&mut reader.owner.token_roots, reader.tree));
        tr.eval_flat(
            active,
            FlatTokenInput {
                program,
                source,
                line_starts: &mut reader.owner.line_starts,
                selection: token_plan.flat_selection,
                root_owner,
            },
            &mut reader.token_hits,
        )?;
    }
    reader.extra_anc.clear();
    let total = reader.token_hits.len();
    for idx in 0..total {
        let Some(&hit) = reader.token_hits.get(idx) else {
            continue;
        };
        let Some(clause) = program.body.clauses.get(hit.cid.0) else {
            continue;
        };
        let kidx = Count(usize::from(u16::from(hit.token.kind)));
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_dispatch(prof, kidx, clause.rule, hit.cid);
        }
        let before_hits = reader.hits.len();
        let t_match = reader.owner.stamp(reader.input.profile);
        let mut nstep = NodeStep {
            source,
            base_ancestors: &[],
            base_anc_counts: &[],
            extra_ancestors: &mut reader.extra_anc,
            line_starts: &mut reader.owner.line_starts,
            line_tokens: &[],
            timing: clock_timing(&mut tok_clock),
        };
        let mut target = MatchTarget {
            step: &mut nstep,
            hits: &mut reader.hits,
        };
        reader.matcher.match_token_root(
            &mut target,
            hit.cid,
            TokenRootAnchor {
                owner: hit.owner,
                token: hit.token,
                field_index: hit.field_index,
            },
            clause,
        )?;
        if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
            (t_match, &mut *reader.input.profile)
        {
            let dt = reader.owner.instruments.now_ns().saturating_sub(start.0);
            record_match_done(prof, Nanos(dt), kidx, clause.rule, hit.cid);
        }
        let added = Count(reader.hits.len() - before_hits);
        if let WalkProfile::Profiled(prof) = reader.input.profile {
            record_hits(prof, clause.rule, hit.cid, added);
        }
    }
    if let (PassStamp::Recorded(start), WalkProfile::Profiled(prof)) =
        (t_tok, &mut *reader.input.profile)
    {
        prof.walk.token_root_ns += reader.owner.instruments.now_ns().saturating_sub(start.0);
    }
    if let (PassClock::Recorded(bd), WalkProfile::Profiled(prof)) =
        (tok_clock, &mut *reader.input.profile)
    {
        merge_breakdown(&mut prof.walk.matcher, bd);
    }
    Ok(())
}

/// Evaluate file-root clauses anchored at the syntax tree root.
pub(super) fn run_file_clauses<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    reader.matcher.begin_node(root, RootTokenCache::Direct);
    for &cid in &program.body.file_clauses {
        if reader.owner.clause_bit_set(cid) == Flag::Raised
            && let Some(clause) = program.body.clauses.get(cid.0)
        {
            let mut step = NodeStep {
                source,
                base_ancestors: &[],
                base_anc_counts: &[],
                extra_ancestors: &mut reader.extra_anc,
                line_starts: &mut reader.owner.line_starts,
                line_tokens: &[],
                timing: MatcherTiming::Unobserved,
            };
            let mut target = MatchTarget {
                step: &mut step,
                hits: &mut reader.hits,
            };
            reader
                .matcher
                .match_root(&mut target, cid, root, root_facts, clause)?;
        }
    }
    Ok(())
}

/// Borrowed per-clause admission bitset for bounded fused-chunk liveness checks (`<= 16` clauses).
#[derive(Clone, Copy)]
struct AdmittedBitset<'a>(&'a [BitWord]);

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
}

/// Collect live regex chunk indices for `bucket` under `admitted_bits`.
fn collect_live_chunks(admitted_bits: &[BitWord], bucket: &FusedBucket) -> Vec<usize> {
    let bits = AdmittedBitset(admitted_bits);
    let mut live = Vec::with_capacity(bucket.regex_chunks.len());
    for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
        if bits.any_live(&chunk.clauses) == Flag::Raised {
            live.push(ci);
        }
    }
    live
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
struct LineClauseRunner<'a, 'p, 'r, Sc, Tr, I, T: SyntaxTreeServicePort, MS, TDS> {
    /// Mutable borrow of the active walk-pass reader.
    reader: &'r mut WalkPassReader<'a, 'p, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    /// Per-file spatial containment cache for `Outside` / `Inside` line predicates.
    spatial_cache: SpatialSetCache,
}

impl<Sc, Tr, I, T, MS, TDS> LineClauseRunner<'_, '_, '_, Sc, Tr, I, T, MS, TDS>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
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
        dispatch_fused_bucket(
            req.bucket,
            LiveChunkList::Precomputed(req.live_chunks),
            req.probe_bytes.0,
            req.probe_one_based,
            OwnerKindQuery::None,
            |cid| {
                if reader.owner.clause_bit_set(cid) == Flag::Lowered {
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
                    line_starts: &mut reader.owner.line_starts,
                    line_tokens: req.line_tokens,
                    timing: MatcherTiming::Unobserved,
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
                )
            },
        )
    }
}

/// Evaluate all active line-root clauses across the file's source lines.
pub(super) fn run_line_clauses<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    root: T::Node,
    root_facts: NodeFacts,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let program = reader.input.program;
    let source = reader.input.source;
    let owner = AncestorFrame {
        node: root,
        kind: root_facts.kind,
    };
    let line_tokens = lines::collect_line_tokens(source);
    let spatial_cache =
        SpatialSetCache::new(&reader.spatial_spans, program.body.spatial_sets.len());
    let (live_cur, live_prev, live_next) = {
        let admitted_bits = reader.owner.screener.active_view().admitted_bits;
        (
            collect_live_chunks(admitted_bits, &program.body.line_dispatch),
            collect_live_chunks(admitted_bits, &program.body.line_prev_dispatch),
            collect_live_chunks(admitted_bits, &program.body.line_next_dispatch),
        )
    };
    let has_prev = program.body.line_prev_dispatch.is_empty() == Flag::Lowered;
    let has_next = program.body.line_next_dispatch.is_empty() == Flag::Lowered;
    let mut runner = LineClauseRunner {
        reader,
        spatial_cache,
    };
    for (line_idx, &tok) in line_tokens.iter().enumerate() {
        let line_bytes = slice_span(source, tok.span)?;
        let one_based = LineNumberQuery::OneBased(line_idx + 1);
        runner.dispatch_bucket(&LineBucketDispatch {
            bucket: &program.body.line_dispatch,
            live_chunks: &live_cur,
            probe_bytes: line_bytes,
            probe_one_based: one_based,
            target_idx: line_idx,
            owner,
            line_tokens: &line_tokens,
        })?;
        if has_prev {
            runner.dispatch_bucket(&LineBucketDispatch {
                bucket: &program.body.line_prev_dispatch,
                live_chunks: &live_prev,
                probe_bytes: line_bytes,
                probe_one_based: one_based,
                target_idx: line_idx + 1,
                owner,
                line_tokens: &line_tokens,
            })?;
        }
        if has_next && let Some(prev_idx) = line_idx.checked_sub(1) {
            runner.dispatch_bucket(&LineBucketDispatch {
                bucket: &program.body.line_next_dispatch,
                live_chunks: &live_next,
                probe_bytes: line_bytes,
                probe_one_based: one_based,
                target_idx: prev_idx,
                owner,
                line_tokens: &line_tokens,
            })?;
        }
    }
    Ok(())
}
