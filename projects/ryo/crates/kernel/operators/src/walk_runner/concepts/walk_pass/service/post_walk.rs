//! Post-preorder flat token-root, file-root, and line-root execution stages for `WalkPassReader`.

use super::lines::SpatialSetCache;
use super::profile::{
    clock_timing, merge_breakdown, record_dispatch, record_hits, record_match_done,
};
use super::{
    PassClock, PassStamp, WalkPassReader, WalkPassService, ascii_mask_contains, lines, slice_span,
};
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, RootTokenCache, TokenRootAnchor};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::screener::types::TokenRootPlan;
use crate::direct_match::concepts::token_roots::interface::{
    FlatTokenInput, TokenRootsServicePort, TokenRootsSessionServicePort as _,
};
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchSessionServicePort;
use crate::direct_match::concepts::vm_ir::fused::{
    LineNumberQuery, LiveChunkList, OwnerKindQuery, dispatch_fused_bucket,
};
use crate::direct_match::concepts::vm_ir::schema::{CompiledNeedle, RequiredNeedle};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::internal::{
    ClauseSpatialRef, FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, FG_NEEDLE_TWICE,
};
use crate::direct_match::schema::{ClauseId, DirectProgram, MatcherTiming, Nanos, SourceBytes};
use crate::direct_walk::schema::AncestorFrame;
use crate::walk_runner::types::WalkProfile;
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, SyntaxToken};
use ryo_language::{ByteSpan, Count, Flag};

/// Test whether a compiled literal needle appears in `hay`.
#[inline]
fn line_needle_in(needle: &CompiledNeedle, hay: &[u8]) -> Flag {
    let hit = match needle {
        CompiledNeedle::Empty => true,
        CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay).is_some(),
        CompiledNeedle::NonAscii => !hay.is_ascii(),
        CompiledNeedle::Finder(_, finder) => finder.is_match(hay) == Flag::Raised,
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Test whether any compiled literal pattern in a disjunction appears in `hay`.
#[inline]
fn any_line_needle_in(patterns: &[CompiledNeedle], hay: &[u8]) -> Flag {
    if patterns
        .iter()
        .any(|pattern| line_needle_in(pattern, hay) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Evaluate a line-root clause's fast gate against one line's byte span and slice.
#[inline]
fn line_passes_fast_gate(
    program: &DirectProgram,
    cid: ClauseId,
    span: ByteSpan,
    bytes: &[u8],
) -> Flag {
    let Some(&gate) = program.body.fast_gates.get(cid.0) else {
        return Flag::Lowered;
    };
    if bytes.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, bytes).is_some()
        } else if (gate.flags & FG_NEEDLE_TWICE) != 0 {
            memchr::memchr(gate.needle_a, bytes).is_some_and(|pos| {
                bytes
                    .get(pos + 1..)
                    .is_some_and(|rest| memchr::memchr(gate.needle_a, rest).is_some())
            })
        } else {
            memchr::memchr(gate.needle_a, bytes).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = bytes.first()
        && byte < 128
        && ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0 {
        for RequiredNeedle::AnyOf(patterns) in &clause.root_needles {
            if any_line_needle_in(patterns, bytes) == Flag::Lowered {
                return Flag::Lowered;
            }
        }
    }
    Flag::Raised
}

/// Borrowed context for matching one candidate line-root clause against a single source line.
struct LineClauseTarget<'a, Node> {
    /// Candidate line clause identifier.
    cid: ClauseId,
    /// Zero-based line index.
    line_idx: usize,
    /// Synthetic line token carrying the line byte span.
    tok: SyntaxToken,
    /// Raw bytes of the line.
    line_bytes: SourceBytes<'a>,
    /// Root owner frame attached to line hits.
    owner: AncestorFrame<Node>,
    /// Full file line token slice for line-relative predicates.
    line_tokens: &'a [SyntaxToken],
}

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
            extra_ancestors: &mut reader.extra_anc,
            line_starts: &mut reader.owner.line_starts,
            line_tokens: &[],
            timing: clock_timing(&mut tok_clock),
        };
        reader.matcher.match_token_root(
            &mut nstep,
            hit.cid,
            TokenRootAnchor {
                owner: hit.owner,
                token: hit.token,
                field_index: hit.field_index,
            },
            clause,
            &mut reader.hits,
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
                extra_ancestors: &mut reader.extra_anc,
                line_starts: &mut reader.owner.line_starts,
                line_tokens: &[],
                timing: MatcherTiming::Unobserved,
            };
            reader.matcher.match_root(
                &mut step,
                cid,
                root,
                root_facts,
                clause,
                &mut reader.hits,
            )?;
        }
    }
    Ok(())
}

/// Evaluate one candidate line-root clause against a single source line.
fn run_one_line_clause<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    target: &LineClauseTarget<'_, T::Node>,
    spatial_cache: &mut SpatialSetCache,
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
    if line_passes_fast_gate(program, target.cid, target.tok.span, target.line_bytes.0)
        == Flag::Lowered
    {
        return Ok(());
    }
    let Some(clause) = program.body.clauses.get(target.cid.0) else {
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
            if spatial_cache.line_outside(target.tok.span, set_id, kinds) == Flag::Lowered {
                return Ok(());
            }
        }
        ClauseSpatialRef::Inside(set_id) => {
            let kinds = program
                .body
                .spatial_sets
                .get(usize::from(set_id.0))
                .map_or(&[][..], Box::as_ref);
            if spatial_cache.line_inside(target.tok.span, set_id, kinds) == Flag::Lowered {
                return Ok(());
            }
        }
    }
    let mut step = NodeStep {
        source: reader.input.source,
        base_ancestors: &[],
        extra_ancestors: &mut reader.extra_anc,
        line_starts: &mut reader.owner.line_starts,
        line_tokens: target.line_tokens,
        timing: MatcherTiming::Unobserved,
    };
    reader.matcher.match_token_root(
        &mut step,
        target.cid,
        TokenRootAnchor {
            owner: target.owner,
            token: target.tok,
            field_index: Count(target.line_idx),
        },
        clause,
        &mut reader.hits,
    )
}

/// Returns [`Flag::Raised`] if any clause ID in `clauses` is active in `owner`'s clause bitset.
fn any_clause_live<Sc, Tr, I>(owner: &WalkPassService<Sc, Tr, I>, clauses: &[ClauseId]) -> Flag
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
{
    if clauses
        .iter()
        .any(|&cid| owner.clause_bit_set(cid) == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect live regex chunk indices for `bucket` under `reader`'s active clause bitset.
fn collect_live_chunks<Sc, Tr, I, T, MS, TDS>(
    reader: &WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    bucket: &FusedBucket,
) -> Vec<usize>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let mut live = Vec::with_capacity(bucket.regex_chunks.len());
    for (ci, chunk) in bucket.regex_chunks.iter().enumerate() {
        if any_clause_live(reader.owner, &chunk.clauses) == Flag::Raised {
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

/// Dispatch one line fused bucket (`current`, `prev`, or `next`) against `probe_bytes` and run
/// every matching admitted line clause against `target_idx`.
fn dispatch_line_bucket_target<Sc, Tr, I, T, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, MS, TDS>,
    req: &LineBucketDispatch<'_, T::Node>,
    spatial_cache: &mut SpatialSetCache,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: TrieDispatchSessionServicePort<T::Node>,
{
    let source = reader.input.source;
    let Some(&target_tok) = req.line_tokens.get(req.target_idx) else {
        return Ok(());
    };
    let target_bytes = slice_span(source, target_tok.span)?;
    dispatch_fused_bucket(
        req.bucket,
        LiveChunkList::Precomputed(req.live_chunks),
        req.probe_bytes.0,
        req.probe_one_based,
        OwnerKindQuery::None,
        |cid| {
            if reader.owner.clause_bit_set(cid) == Flag::Raised {
                run_one_line_clause(
                    reader,
                    &LineClauseTarget {
                        cid,
                        line_idx: req.target_idx,
                        tok: target_tok,
                        line_bytes: target_bytes,
                        owner: req.owner,
                        line_tokens: req.line_tokens,
                    },
                    spatial_cache,
                )?;
            }
            Ok(())
        },
    )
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
    let mut spatial_cache =
        SpatialSetCache::new(&reader.spatial_spans, program.body.spatial_sets.len());
    let live_cur = collect_live_chunks(reader, &program.body.line_dispatch);
    let live_prev = collect_live_chunks(reader, &program.body.line_prev_dispatch);
    let live_next = collect_live_chunks(reader, &program.body.line_next_dispatch);
    let has_prev = program.body.line_prev_dispatch.is_empty() == Flag::Lowered;
    let has_next = program.body.line_next_dispatch.is_empty() == Flag::Lowered;
    for (line_idx, &tok) in line_tokens.iter().enumerate() {
        let line_bytes = slice_span(source, tok.span)?;
        let one_based = LineNumberQuery::OneBased(line_idx + 1);
        dispatch_line_bucket_target(
            reader,
            &LineBucketDispatch {
                bucket: &program.body.line_dispatch,
                live_chunks: &live_cur,
                probe_bytes: line_bytes,
                probe_one_based: one_based,
                target_idx: line_idx,
                owner,
                line_tokens: &line_tokens,
            },
            &mut spatial_cache,
        )?;
        if has_prev {
            dispatch_line_bucket_target(
                reader,
                &LineBucketDispatch {
                    bucket: &program.body.line_prev_dispatch,
                    live_chunks: &live_prev,
                    probe_bytes: line_bytes,
                    probe_one_based: one_based,
                    target_idx: line_idx + 1,
                    owner,
                    line_tokens: &line_tokens,
                },
                &mut spatial_cache,
            )?;
        }
        if has_next && let Some(prev_idx) = line_idx.checked_sub(1) {
            dispatch_line_bucket_target(
                reader,
                &LineBucketDispatch {
                    bucket: &program.body.line_next_dispatch,
                    live_chunks: &live_next,
                    probe_bytes: line_bytes,
                    probe_one_based: one_based,
                    target_idx: prev_idx,
                    owner,
                    line_tokens: &line_tokens,
                },
                &mut spatial_cache,
            )?;
        }
    }
    Ok(())
}
