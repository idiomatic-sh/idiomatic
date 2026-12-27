//! Explicit lexical-only pass executing syntax-independent file, line, and flat token-root clauses
//! directly over `LexicalFileServicePort` (zero AST walk, zero fake AST nodes).

mod vm;

use self::vm::{LexCand, LexicalVm};
use super::lines::line_passes_fast_gate;
use super::post_walk::AdmittedBitset;
use super::stream::maybe_flush_slab;
use super::{LINE_STARTS_RETAIN_CAP, WalkPassService, lines, reset_pass_scratch, slice_span};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::{
    FlatTokenInput, TokenRootsServicePort,
};
use crate::direct_match::concepts::vm_ir::fused::{
    LineNumberQuery, LiveChunkList, OwnerKindQuery, dispatch_fused_bucket,
};
use crate::direct_match::concepts::vm_ir::trie::FusedBucket;
use crate::direct_match::schema::hit_slab::HitSlab;
use crate::direct_match::schema::internal::{ClauseSpatialRef, TokenRootPresence};
use crate::direct_match::schema::{DirectProgram, ExecutionObserver, LexicalNoNode, SourceBytes};
use crate::walk_runner::concepts::walk_pass::types::{WalkPassInput, WalkPassScratch};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSelection};
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::LineSpatialFilter;
use std::mem;

/// Shared context for dispatching lexical line buckets without excessive argument counts.
struct LexicalLineCtx<'a, 'b, Sc, Tr, I, L, F> {
    /// Stateless walk-pass service.
    service: &'a WalkPassService<Sc, Tr, I>,
    /// Borrowed walk-pass scratch holding active admission bitsets.
    scratch: &'a WalkPassScratch,
    /// Borrowed lexical-only file port.
    lexical: &'a L,
    /// Compiled pack program.
    program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    source: SourceBytes<'a>,
    /// Pre-split line token spans for the file.
    line_tokens: &'a [SyntaxToken],
    /// Lazily populated physical line-start offsets.
    line_starts: &'b mut Vec<Count>,
    /// Reusable lexical token buffer for `DescendantAxis(Token)`.
    token_buf: &'b mut Vec<SyntaxToken>,
    /// Accumulated lexical hit slab.
    hits: &'b mut HitSlab<LexicalNoNode>,
    /// Streaming flush callback.
    on_chunk: &'b mut F,
}

/// Per-bucket dispatch parameters for one line probe in a lexical pass.
struct LexicalBucketReq<'a> {
    /// Fused line bucket to probe.
    bucket: &'a FusedBucket,
    /// Precomputed live regex chunk indices for `bucket`.
    live_chunks: &'a [usize],
    /// Probe line bytes.
    probe_bytes: SourceBytes<'a>,
    /// 1-based line number of `probe_bytes`.
    probe_one_based: LineNumberQuery,
    /// Zero-based target line index to evaluate.
    target_idx: usize,
}

impl<Sc, Tr, I, L, F> LexicalLineCtx<'_, '_, Sc, Tr, I, L, F>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    /// Dispatch one lexical line fused bucket against `req.probe_bytes` for syntax-independent line clauses.
    fn dispatch_bucket(&mut self, req: &LexicalBucketReq<'_>) -> Result<(), WalkError> {
        let Some(&target_tok) = self.line_tokens.get(req.target_idx) else {
            return Ok(());
        };
        let target_bytes = slice_span(self.source, target_tok.span)?;
        let service = self.service;
        let scratch = self.scratch;
        let lexical = self.lexical;
        let program = self.program;
        let source = self.source;
        let line_starts = &mut *self.line_starts;
        let token_buf = &mut *self.token_buf;
        let hits = &mut *self.hits;
        let on_chunk = &mut *self.on_chunk;
        dispatch_fused_bucket(
            req.bucket,
            LiveChunkList::Precomputed(req.live_chunks),
            req.probe_bytes.0,
            req.probe_one_based,
            OwnerKindQuery::None,
            |cid| {
                if service.clause_bit_set(scratch, cid) == Flag::Lowered {
                    return Ok(());
                }
                let Some(clause) = program.body.clauses.get(cid.0) else {
                    return Ok(());
                };
                if program.body.is_rule_syntax_independent(clause.rule) == Flag::Lowered
                    || !matches!(clause.spatial_ref, ClauseSpatialRef::None)
                    || !matches!(clause.line_spatial, LineSpatialFilter::Any)
                {
                    return Ok(());
                }
                if line_passes_fast_gate(program, cid, target_tok.span, target_bytes.0)
                    == Flag::Lowered
                {
                    return Ok(());
                }
                let mut vm = LexicalVm::new(lexical, source, line_starts, token_buf);
                vm.run_clause(
                    cid,
                    clause,
                    LexCand::Token {
                        token: target_tok,
                        fi: Count(req.target_idx),
                    },
                    hits,
                )?;
                maybe_flush_slab(hits, on_chunk)
            },
        )
    }
}

/// Bundled file inputs for one lexical pass phase helper.
#[derive(Clone, Copy)]
struct LexicalPhaseInput<'a> {
    /// Compiled pack program.
    program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    source: SourceBytes<'a>,
}

/// Evaluate admitted flat token-root clauses on `lexical`.
fn run_lexical_flat_tokens<Sc, Tr, I, L, F>(
    service: &WalkPassService<Sc, Tr, I>,
    scratch: &mut WalkPassScratch,
    lexical: &L,
    phase: LexicalPhaseInput<'_>,
    selection: TokenSelection,
    hits: &mut HitSlab<LexicalNoNode>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    let program = phase.program;
    let source = phase.source;
    let active = service.screener.active_view(&scratch.screener);
    service.token_roots.eval_flat_lexical(
        &mut scratch.token_roots,
        lexical,
        active,
        FlatTokenInput {
            program,
            source,
            line_starts: &mut scratch.line_starts,
            selection,
        },
        &mut scratch.token_hits,
    )?;
    let token_hits = mem::take(&mut scratch.token_hits);
    let outcome = (|| -> Result<(), WalkError> {
        for &hit in &token_hits {
            let Some(clause) = program.body.clauses.get(hit.cid.0) else {
                continue;
            };
            if program.body.is_rule_syntax_independent(clause.rule) == Flag::Lowered {
                continue;
            }
            let mut vm = LexicalVm::new(
                lexical,
                source,
                &mut scratch.line_starts,
                &mut scratch.lexical_tokens,
            );
            vm.run_clause(
                hit.cid,
                clause,
                LexCand::Token {
                    token: hit.token,
                    fi: hit.field_index,
                },
                hits,
            )?;
            maybe_flush_slab(hits, on_chunk)?;
        }
        Ok(())
    })();
    scratch.token_hits = token_hits;
    outcome
}

/// Evaluate admitted fact-tested syntax-independent token-root clauses directly over `lexical`.
fn run_lexical_direct_tokens<Sc, Tr, I, L, F>(
    service: &WalkPassService<Sc, Tr, I>,
    scratch: &mut WalkPassScratch,
    lexical: &L,
    phase: LexicalPhaseInput<'_>,
    selection: TokenSelection,
    hits: &mut HitSlab<LexicalNoNode>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    let program = phase.program;
    let source = phase.source;
    let active_cids: Vec<_> = service
        .screener
        .active_view(&scratch.screener)
        .active_token_roots
        .to_vec();
    if active_cids.is_empty() {
        return Ok(());
    }
    let mut direct_toks = Vec::new();
    lexical.file_tokens(selection, &mut direct_toks);
    for (tok_idx, &tok) in direct_toks.iter().enumerate() {
        for &cid in &active_cids {
            let Some(clause) = program.body.clauses.get(cid.0) else {
                continue;
            };
            let TokenRootPresence::Token(tr) = &clause.token_root else {
                continue;
            };
            if !tr.kinds.is_empty() && !tr.kinds.contains(&tok.kind) {
                continue;
            }
            let mut vm = LexicalVm::new(
                lexical,
                source,
                &mut scratch.line_starts,
                &mut scratch.lexical_tokens,
            );
            vm.run_clause(
                cid,
                clause,
                LexCand::Token {
                    token: tok,
                    fi: Count(tok_idx),
                },
                hits,
            )?;
            maybe_flush_slab(hits, on_chunk)?;
        }
    }
    Ok(())
}

/// Evaluate admitted file-root clauses on `lexical`.
fn run_lexical_file_clauses<Sc, Tr, I, L, F>(
    service: &WalkPassService<Sc, Tr, I>,
    scratch: &mut WalkPassScratch,
    lexical: &L,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    hits: &mut HitSlab<LexicalNoNode>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    let end_u32 = u32::try_from(source.0.len())
        .ok()
        .ok_or(WalkError::Library)?;
    let file_cand = LexCand::File {
        span: ByteSpan {
            start: Offset(0),
            end: Offset(end_u32),
        },
    };
    for &cid in &program.body.file_clauses {
        if service.clause_bit_set(scratch, cid) == Flag::Raised
            && let Some(clause) = program.body.clauses.get(cid.0)
            && program.body.is_rule_syntax_independent(clause.rule) == Flag::Raised
        {
            let mut vm = LexicalVm::new(
                lexical,
                source,
                &mut scratch.line_starts,
                &mut scratch.lexical_tokens,
            );
            vm.run_clause(cid, clause, file_cand, hits)?;
            maybe_flush_slab(hits, on_chunk)?;
        }
    }
    Ok(())
}

/// Evaluate admitted non-spatial line-root clauses on `lexical`.
fn run_lexical_line_clauses<Sc, Tr, I, L, F>(
    service: &WalkPassService<Sc, Tr, I>,
    scratch: &mut WalkPassScratch,
    lexical: &L,
    program: &DirectProgram,
    source: SourceBytes<'_>,
    hits: &mut HitSlab<LexicalNoNode>,
    on_chunk: &mut F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    let has_active_indep_lines = program
        .body
        .line_dispatch
        .clauses()
        .chain(program.body.line_prev_dispatch.clauses())
        .chain(program.body.line_next_dispatch.clauses())
        .any(|cid| {
            service.clause_bit_set(scratch, cid) == Flag::Raised
                && program.body.clauses.get(cid.0).is_some_and(|clause| {
                    program.body.is_rule_syntax_independent(clause.rule) == Flag::Raised
                        && matches!(clause.spatial_ref, ClauseSpatialRef::None)
                })
        });
    if !has_active_indep_lines {
        return Ok(());
    }
    let mut line_tokens = mem::take(&mut scratch.line_tokens);
    lines::collect_line_tokens_into(source, &mut line_tokens);
    let mut live_cur = mem::take(&mut scratch.line_live_cur);
    let mut live_prev = mem::take(&mut scratch.line_live_prev);
    let mut live_next = mem::take(&mut scratch.line_live_next);
    {
        let bits = AdmittedBitset(
            service
                .screener
                .active_view(&scratch.screener)
                .admitted_bits,
        );
        bits.collect_live_chunks(&program.body.line_dispatch, &mut live_cur);
        bits.collect_live_chunks(&program.body.line_prev_dispatch, &mut live_prev);
        bits.collect_live_chunks(&program.body.line_next_dispatch, &mut live_next);
    }
    let has_prev = program.body.line_prev_dispatch.is_empty() == Flag::Lowered;
    let has_next = program.body.line_next_dispatch.is_empty() == Flag::Lowered;
    let mut line_starts = mem::take(&mut scratch.line_starts);
    let mut token_buf = mem::take(&mut scratch.lexical_tokens);
    let mut ctx = LexicalLineCtx {
        service,
        scratch,
        lexical,
        program,
        source,
        line_tokens: &line_tokens,
        line_starts: &mut line_starts,
        token_buf: &mut token_buf,
        hits,
        on_chunk,
    };
    let outcome = (|| -> Result<(), WalkError> {
        for (line_idx, &tok) in line_tokens.iter().enumerate() {
            let probe_bytes = slice_span(source, tok.span)?;
            let probe_one_based = LineNumberQuery::OneBased(line_idx + 1);
            ctx.dispatch_bucket(&LexicalBucketReq {
                bucket: &program.body.line_dispatch,
                live_chunks: &live_cur,
                probe_bytes,
                probe_one_based,
                target_idx: line_idx,
            })?;
            if has_prev {
                ctx.dispatch_bucket(&LexicalBucketReq {
                    bucket: &program.body.line_prev_dispatch,
                    live_chunks: &live_prev,
                    probe_bytes,
                    probe_one_based,
                    target_idx: line_idx + 1,
                })?;
            }
            if has_next && let Some(prev_idx) = line_idx.checked_sub(1) {
                ctx.dispatch_bucket(&LexicalBucketReq {
                    bucket: &program.body.line_next_dispatch,
                    live_chunks: &live_next,
                    probe_bytes,
                    probe_one_based,
                    target_idx: prev_idx,
                })?;
            }
        }
        Ok(())
    })();
    scratch.line_starts = line_starts;
    scratch.lexical_tokens = token_buf;
    scratch.line_tokens = line_tokens;
    scratch.line_live_cur = live_cur;
    scratch.line_live_prev = live_prev;
    scratch.line_live_next = live_next;
    outcome
}

/// Execute admitted syntax-independent file, line, and flat token-root clauses on `lexical`.
pub(super) fn execute_lexical_pass<Sc, Tr, I, L, O, F>(
    service: &WalkPassService<Sc, Tr, I>,
    scratch: &mut WalkPassScratch,
    lexical: &L,
    input: &mut WalkPassInput<'_, '_, O>,
    hits: &mut HitSlab<LexicalNoNode>,
    mut on_chunk: F,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    L: LexicalFileServicePort,
    O: ExecutionObserver,
    F: FnMut(&mut HitSlab<LexicalNoNode>) -> Result<(), WalkError>,
{
    let program = input.program;
    let source = input.source;
    service.token_roots.reset_file(&mut scratch.token_roots);
    scratch.line_starts.clear();
    if scratch.line_starts.capacity() > LINE_STARTS_RETAIN_CAP {
        scratch.line_starts.shrink_to(LINE_STARTS_RETAIN_CAP);
    }
    reset_pass_scratch(scratch);
    let lex_plan =
        service
            .screener
            .prepare_lexical_tables(&mut scratch.screener, lexical, program, source);
    if service
        .screener
        .active_view(&scratch.screener)
        .has_any_active_clauses
        == Flag::Lowered
    {
        return Ok(());
    }
    let t_walk = input.observer.stamp(|| service.instruments.now_ns());
    if lex_plan.has_flat_tokens == Flag::Raised {
        run_lexical_flat_tokens(
            service,
            scratch,
            lexical,
            LexicalPhaseInput { program, source },
            lex_plan.flat_selection,
            hits,
            &mut on_chunk,
        )?;
    }
    if lex_plan.has_direct_tokens == Flag::Raised {
        run_lexical_direct_tokens(
            service,
            scratch,
            lexical,
            LexicalPhaseInput { program, source },
            lex_plan.direct_selection,
            hits,
            &mut on_chunk,
        )?;
    }
    if !program.body.file_clauses.is_empty() {
        run_lexical_file_clauses(
            service,
            scratch,
            lexical,
            program,
            source,
            hits,
            &mut on_chunk,
        )?;
    }
    run_lexical_line_clauses(
        service,
        scratch,
        lexical,
        program,
        source,
        hits,
        &mut on_chunk,
    )?;
    input
        .observer
        .on_total_walk_end(t_walk, || service.instruments.now_ns());
    Ok(())
}
