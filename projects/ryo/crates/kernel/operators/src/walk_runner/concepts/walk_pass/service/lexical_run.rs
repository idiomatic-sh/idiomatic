//! Rejected-file lexical-only execution pipeline delegating directly to `MatcherSessionServicePort`.

use super::super::constants::{
    HIT_SLAB_FLUSH_ANC_CAP, HIT_SLAB_FLUSH_BINDINGS_CAP, HIT_SLAB_FLUSH_HEADERS_CAP,
    HIT_SLAB_FLUSH_THRESHOLD, LEX_HIT_ANC_RETAIN_CAP, LEX_HIT_BINDINGS_RETAIN_CAP,
    LEX_HIT_HEADERS_RETAIN_CAP, PENDING_LINES_RETAIN_CAP,
};
use super::super::interface::WalkPassServicePort;
use super::super::types::{SliceMark, WalkLineIndex};
use super::{WalkPassLexicalService, lines, local_helpers, post_walk};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::matcher::interface::MatcherLexicalSessionServicePort;
use crate::direct_match::concepts::matcher::types::{NodeStep, TokenRootAnchor, VmMatchTarget};
use crate::direct_match::concepts::program_ir::schema::ClauseSpatialRef;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::screener::types::LexicalRootPlan;
use crate::direct_match::concepts::token_roots::interface::{
    LineBucketQuery, LineBucketSlot, LineQueryNumber, RootScanHit, TokenRootsServicePort as _,
};
use crate::direct_match::concepts::vm_ir::schema::{LexicalNoNode, Nanos, SourceBytes};
use crate::direct_match::schema::DirectProgram;
use instrumentation::Instruments as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::LineSpatialFilter;
use std::mem;

impl<
    Owner: WalkPassServicePort,
    L: LexicalFileServicePort,
    MS: MatcherLexicalSessionServicePort,
    F: FnMut(&mut MatchedHits<LexicalNoNode>) -> Result<(), WalkError>,
> WalkPassLexicalService<'_, '_, Owner, L, MS, F>
{
    /// Capture monotonic timestamp only when profiling is active on `self.input`.
    #[inline]
    pub(super) fn lex_prof_now(&self) -> Nanos {
        if self.input.is_profiled() == Flag::Raised {
            Nanos(self.instruments.now_ns())
        } else {
            Nanos(0)
        }
    }

    /// Flush accumulated lexical hits when reaching `HIT_SLAB_FLUSH_THRESHOLD`.
    #[inline]
    pub(super) fn maybe_flush_hits(&mut self) -> Result<(), WalkError> {
        if self.scratch.lexical_headers.len() >= HIT_SLAB_FLUSH_THRESHOLD {
            let mut chunk = self.scratch.take_lexical_hits();
            let res = (self.on_chunk)(&mut chunk);
            local_helpers::clear_matched_hits_bounded(
                &mut chunk,
                Count(HIT_SLAB_FLUSH_HEADERS_CAP),
                Count(HIT_SLAB_FLUSH_BINDINGS_CAP),
                Count(HIT_SLAB_FLUSH_ANC_CAP),
            );
            self.scratch.put_lexical_hits(chunk);
            res?;
        }
        Ok(())
    }

    /// Collect surviving syntax-independent line-root candidates for one bucket into `pending_lines`.
    fn filter_lexical_line_bucket(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        probe: SourceBytes<'_>,
        one_based: LineQueryNumber,
        tidx: WalkLineIndex,
        slot: LineBucketSlot,
    ) -> Result<(), WalkError> {
        let Some(&ttok) = self.scratch.line_tokens.get(tidx.0) else {
            return Ok(());
        };
        let tbytes = lines::slice_span(source, ttok.span)?;
        self.scratch.clear_candidates();
        let live_slice = match slot {
            LineBucketSlot::Current => &self.scratch.line_live.cur,
            LineBucketSlot::Prev => &self.scratch.line_live.prev,
            LineBucketSlot::Next => &self.scratch.line_live.next,
        };
        let collect_res = self.owner.token_roots().collect_line_bucket(
            LineBucketQuery {
                program,
                slot,
                live_chunks: live_slice,
                bytes: probe,
                line_number: one_based,
            },
            &mut self.scratch.candidates,
        );
        let active = self.owner.screener().active_view(&self.scratch.screener);
        if collect_res.is_ok() {
            let len = self.scratch.candidates.0.len();
            for idx in 0..len {
                let Some(&cid) = self.scratch.candidates.0.get(idx) else {
                    continue;
                };
                if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Raised
                    && program.body.clauses.get(cid.0).is_some_and(|clause| {
                        local_helpers::is_rule_syntax_independent(program, clause.rule)
                            == Flag::Raised
                            && matches!(clause.spatial_ref, ClauseSpatialRef::None)
                            && matches!(clause.line_spatial, LineSpatialFilter::Any)
                    })
                    && lines::line_passes_fast_gate(program, cid, ttok.span, tbytes) == Flag::Raised
                {
                    self.scratch.pending_lines.push(RootScanHit {
                        cid,
                        token: ttok,
                        field_index: Count(tidx.0),
                    });
                }
            }
        }
        self.scratch.clear_candidates();
        collect_res
    }

    /// Collect all surviving syntax-independent line-root candidates for one line into `pending_lines`.
    fn collect_lexical_line_candidates(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        line_idx: WalkLineIndex,
    ) -> Result<(), WalkError> {
        self.scratch.pending_lines.clear();
        if self.scratch.pending_lines.capacity() > PENDING_LINES_RETAIN_CAP {
            self.scratch
                .pending_lines
                .shrink_to(PENDING_LINES_RETAIN_CAP);
        }
        self.scratch.pending_cursor = SliceMark(0);
        let Some(&tok) = self.scratch.line_tokens.get(line_idx.0) else {
            return Ok(());
        };
        let probe = lines::slice_span(source, tok.span)?;
        let one_based = LineQueryNumber::OneBased(Count(line_idx.0 + 1));
        self.filter_lexical_line_bucket(
            program,
            source,
            probe,
            one_based,
            line_idx,
            LineBucketSlot::Current,
        )?;
        if local_helpers::fused_bucket_is_empty(&program.body.line_prev_dispatch) == Flag::Lowered {
            self.filter_lexical_line_bucket(
                program,
                source,
                probe,
                one_based,
                WalkLineIndex(line_idx.0 + 1),
                LineBucketSlot::Prev,
            )?;
        }
        if local_helpers::fused_bucket_is_empty(&program.body.line_next_dispatch) == Flag::Lowered
            && let Some(prev_idx) = line_idx.0.checked_sub(1)
        {
            self.filter_lexical_line_bucket(
                program,
                source,
                probe,
                one_based,
                WalkLineIndex(prev_idx),
                LineBucketSlot::Next,
            )?;
        }
        Ok(())
    }

    /// Execute direct token-root clauses (syntax-independent non-flat token roots, flat single loop).
    pub(super) fn run_lexical_direct_tokens(
        &mut self,
        lex_plan: LexicalRootPlan,
    ) -> Result<(), WalkError> {
        let (program, source) = (self.input.program, self.input.source);
        if lex_plan.has_direct_tokens == Flag::Raised {
            let mut entries = mem::take(&mut self.scratch.direct_entries);
            {
                let active = self.owner.screener().active_view(&self.scratch.screener);
                post_walk::prepare_lexical_direct_entries(
                    active.active_token_roots,
                    program,
                    &mut entries,
                );
            }
            self.scratch.direct_entries = entries;
            if !self.scratch.direct_entries.is_empty() {
                self.lexical
                    .file_tokens(lex_plan.direct_selection, &mut self.scratch.direct_toks);
                let tok_count = self.scratch.direct_toks.0.len();
                let ent_count = self.scratch.direct_entries.len();
                let (mut ti, mut ei) = (0_usize, 0_usize);
                while ti < tok_count {
                    let Some(&tok) = self.scratch.direct_toks.0.get(ti) else {
                        break;
                    };
                    let Some(&ent) = self.scratch.direct_entries.get(ei) else {
                        ti += 1;
                        ei = 0;
                        continue;
                    };
                    let cur_ti = ti;
                    ei += 1;
                    if ei >= ent_count {
                        ti += 1;
                        ei = 0;
                    }
                    if ent.any_kind == Flag::Lowered && ent.kind_mask[tok.kind] == Flag::Lowered {
                        continue;
                    }
                    let Some(clause) = program.body.clauses.get(ent.cid.0) else {
                        continue;
                    };
                    self.scratch.clear_lexical_extra_anc();
                    let mut hits = self.scratch.take_lexical_hits();
                    let mut step = NodeStep {
                        source,
                        line_starts: &mut self.scratch.line_starts,
                        base_ancestors: &[],
                        base_anc_counts: &[],
                        extra_ancestors: &mut self.scratch.lexical_extra_anc,
                        line_tokens: &[],
                    };
                    let res = self.matcher.match_lexical_token_root(
                        &mut VmMatchTarget {
                            step: &mut step,
                            hits: &mut hits,
                        },
                        ent.cid,
                        TokenRootAnchor {
                            owner: post_walk::LEXICAL_OWNER,
                            token: tok,
                            field_index: Count(cur_ti),
                        },
                        clause,
                    );
                    self.scratch.put_lexical_hits(hits);
                    res?;
                    self.maybe_flush_hits()?;
                }
            }
        }
        Ok(())
    }

    /// Execute syntax-independent non-spatial line-root clauses and flush remaining lexical hits.
    pub(super) fn run_lexical_lines_and_flush(&mut self, t_walk: Nanos) -> Result<(), WalkError> {
        let (program, source) = (self.input.program, self.input.source);
        let has_lines = post_walk::has_active_lexical_lines(
            self.owner
                .screener()
                .active_view(&self.scratch.screener)
                .admitted_bits,
            program,
        );
        if has_lines == Flag::Raised {
            post_walk::prepare_line_tokens_and_spatial(self.scratch, program, source)?;
            let active = self.owner.screener().active_view(&self.scratch.screener);
            self.scratch.line_live.fill(active.admitted_bits, program);
            let (mut line_i, line_total) = (0_usize, self.scratch.line_tokens.len());
            while line_i < line_total
                || self.scratch.pending_cursor.0 < self.scratch.pending_lines.len()
            {
                if let Some(&item) = self
                    .scratch
                    .pending_lines
                    .get(self.scratch.pending_cursor.0)
                {
                    self.scratch.pending_cursor.0 += 1;
                    if let Some(clause) = program.body.clauses.get(item.cid.0) {
                        let line_tokens = mem::take(&mut self.scratch.line_tokens);
                        self.scratch.clear_lexical_extra_anc();
                        let mut hits = self.scratch.take_lexical_hits();
                        let mut step = NodeStep {
                            source,
                            line_starts: &mut self.scratch.line_starts,
                            base_ancestors: &[],
                            base_anc_counts: &[],
                            extra_ancestors: &mut self.scratch.lexical_extra_anc,
                            line_tokens: &line_tokens,
                        };
                        let res = self.matcher.match_lexical_token_root(
                            &mut VmMatchTarget {
                                step: &mut step,
                                hits: &mut hits,
                            },
                            item.cid,
                            TokenRootAnchor {
                                owner: post_walk::LEXICAL_OWNER,
                                token: item.token,
                                field_index: item.field_index,
                            },
                            clause,
                        );
                        self.scratch.put_lexical_hits(hits);
                        self.scratch.line_tokens = line_tokens;
                        res?;
                    }
                    continue;
                }
                self.maybe_flush_hits()?;
                self.collect_lexical_line_candidates(program, source, WalkLineIndex(line_i))?;
                line_i += 1;
            }
        }

        if !self.scratch.lexical_headers.is_empty() {
            let mut chunk = self.scratch.take_lexical_hits();
            let res = (self.on_chunk)(&mut chunk);
            local_helpers::clear_matched_hits_bounded(
                &mut chunk,
                Count(LEX_HIT_HEADERS_RETAIN_CAP),
                Count(LEX_HIT_BINDINGS_RETAIN_CAP),
                Count(LEX_HIT_ANC_RETAIN_CAP),
            );
            self.scratch.put_lexical_hits(chunk);
            res?;
        }
        self.input.on_total_walk_end(t_walk, self.lex_prof_now());
        Ok(())
    }
}
