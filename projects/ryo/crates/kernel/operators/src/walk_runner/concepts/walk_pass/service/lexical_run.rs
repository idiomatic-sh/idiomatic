//! Rejected-file lexical-only execution pipeline for `WalkPassLexicalService`.

use super::super::constants::{
    HIT_SLAB_FLUSH_ANC_CAP, HIT_SLAB_FLUSH_BINDINGS_CAP, HIT_SLAB_FLUSH_HEADERS_CAP,
    HIT_SLAB_FLUSH_THRESHOLD, LEX_HIT_ANC_RETAIN_CAP, LEX_HIT_BINDINGS_RETAIN_CAP,
    LEX_HIT_HEADERS_RETAIN_CAP, LEX_PENDING_RETAIN_CAP,
};
use super::super::interface::WalkPassServicePort;
use super::super::types::{
    LexCand, LexExecState, LexFactKind, LexPendingItem, LexStackMark, LexStage, LexYield,
    LineBucketSlot, WalkLineIndex,
};
use super::{WalkPassLexicalService, lines, local_helpers, post_walk};
use crate::direct_match::concepts::matched_hits::schema::MatchedHits;
use crate::direct_match::concepts::program_ir::schema::ClauseSpatialRef;
use crate::direct_match::concepts::screener::interface::ScreenerServicePort as _;
use crate::direct_match::concepts::screener::types::LexicalRootPlan;
use crate::direct_match::concepts::vm_fused::schema::{
    FusedBucket, LineNumberQuery, LiveChunkList,
};
use crate::direct_match::concepts::vm_ir::schema::{LexicalNoNode, Nanos, SourceBytes};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::schema::DirectProgram;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::LineSpatialFilter;
use std::mem;

impl<
    Owner: WalkPassServicePort,
    L: LexicalFileServicePort,
    F: FnMut(&mut MatchedHits<LexicalNoNode>) -> Result<(), WalkError>,
> WalkPassLexicalService<'_, '_, Owner, L, F>
{
    /// Collect surviving lexical line-root candidates for one bucket into `lex_vm.pending`.
    fn filter_lexical_line_bucket(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
        bucket: &FusedBucket,
        probe: SourceBytes<'_>,
        one_based: LineNumberQuery,
        tidx: WalkLineIndex,
        slot: LineBucketSlot,
    ) -> Result<(), WalkError> {
        let Some(&ttok) = self.scratch.line_tokens.get(tidx.0) else {
            return Ok(());
        };
        let tbytes = lines::slice_span(source, ttok.span)?;
        let mut raw_cids = mem::take(&mut self.scratch.candidates);
        raw_cids.clear();
        let live_slice = match slot {
            LineBucketSlot::Current => &self.scratch.line_live.cur,
            LineBucketSlot::Prev => &self.scratch.line_live.prev,
            LineBucketSlot::Next => &self.scratch.line_live.next,
        };
        local_helpers::collect_fused_bucket_clauses(
            bucket,
            LiveChunkList::Precomputed(live_slice),
            probe,
            one_based,
            &mut raw_cids,
        );
        let active = self.owner.screener().active_view(&self.scratch.screener);
        for &cid in &raw_cids {
            if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Raised
                && program.body.clauses.get(cid.0).is_some_and(|clause| {
                    local_helpers::is_rule_syntax_independent(program, clause.rule) == Flag::Raised
                        && matches!(clause.spatial_ref, ClauseSpatialRef::None)
                        && matches!(clause.line_spatial, LineSpatialFilter::Any)
                })
                && lines::line_passes_fast_gate(program, cid, ttok.span, tbytes) == Flag::Raised
            {
                self.scratch.lex_vm.pending.push(LexPendingItem {
                    cid,
                    cand: LexCand::Token {
                        token: ttok,
                        fi: Count(tidx.0),
                    },
                });
            }
        }
        self.scratch.candidates = raw_cids;
        self.scratch.clear_candidates();
        Ok(())
    }

    /// Advance the sequential lexical pass cursor by one unit of work; returns `Flag::Lowered` when finished.
    fn advance_lexical_stage(
        &mut self,
        program: &DirectProgram,
        source: SourceBytes<'_>,
    ) -> Result<Flag, WalkError> {
        if let Some(&item) = self
            .scratch
            .lex_vm
            .pending
            .get(self.scratch.lex_vm.pending_cursor.0)
        {
            self.scratch.lex_vm.pending_cursor.0 += 1;
            self.scratch.lex_start_clause(item.cid, item.cand);
            return Ok(Flag::Raised);
        }
        if !self.scratch.lex_vm.pending.is_empty() {
            self.scratch.lex_vm.pending.clear();
            if self.scratch.lex_vm.pending.capacity() > LEX_PENDING_RETAIN_CAP {
                self.scratch
                    .lex_vm
                    .pending
                    .shrink_to(LEX_PENDING_RETAIN_CAP);
            }
            self.scratch.lex_vm.pending_cursor = LexStackMark(0);
        }
        match self.scratch.lex_vm.stage {
            LexStage::FlatTokens => {
                if let Some(&hit) = self
                    .scratch
                    .token_hits
                    .0
                    .get(self.scratch.lex_vm.flat_idx.0)
                {
                    self.scratch.lex_vm.flat_idx.0 += 1;
                    if program.body.clauses.get(hit.cid.0).is_some_and(|clause| {
                        local_helpers::is_rule_syntax_independent(program, clause.rule)
                            == Flag::Raised
                    }) {
                        self.scratch.lex_start_clause(
                            hit.cid,
                            LexCand::Token {
                                token: hit.token,
                                fi: hit.field_index,
                            },
                        );
                    }
                } else {
                    self.scratch.lex_vm.stage = LexStage::DirectTokens;
                }
                Ok(Flag::Raised)
            }
            LexStage::DirectTokens => {
                self.scratch.advance_lexical_direct_tokens();
                Ok(Flag::Raised)
            }
            LexStage::FileClauses => {
                if let Some(&cid) = program
                    .body
                    .file_clauses
                    .get(self.scratch.lex_vm.file_idx.0)
                {
                    self.scratch.lex_vm.file_idx.0 += 1;
                    let active = self.owner.screener().active_view(&self.scratch.screener);
                    if post_walk::clause_bit_set(active.admitted_bits, cid) == Flag::Raised
                        && program.body.clauses.get(cid.0).is_some_and(|clause| {
                            local_helpers::is_rule_syntax_independent(program, clause.rule)
                                == Flag::Raised
                        })
                    {
                        let end_u32 =
                            u32::try_from(source.0.len()).map_err(|_| WalkError::Library)?;
                        self.scratch.lex_start_clause(
                            cid,
                            LexCand::File {
                                span: ByteSpan {
                                    start: Offset(0),
                                    end: Offset(end_u32),
                                },
                            },
                        );
                    }
                } else {
                    self.scratch.lex_vm.stage = LexStage::LineClauses;
                }
                Ok(Flag::Raised)
            }
            LexStage::LineClauses => {
                if self.scratch.lex_vm.has_lines == Flag::Lowered
                    || self.scratch.lex_vm.line_idx.0 >= self.scratch.line_tokens.len()
                {
                    self.scratch.lex_vm.stage = LexStage::Done;
                    return Ok(Flag::Lowered);
                }
                let line_idx = WalkLineIndex(self.scratch.lex_vm.line_idx.0);
                self.scratch.lex_vm.line_idx.0 += 1;
                if let Some(&tok) = self.scratch.line_tokens.get(line_idx.0) {
                    let probe = lines::slice_span(source, tok.span)?;
                    let one_based = LineNumberQuery::OneBased(line_idx.0 + 1);
                    self.filter_lexical_line_bucket(
                        program,
                        source,
                        &program.body.line_dispatch,
                        probe,
                        one_based,
                        line_idx,
                        LineBucketSlot::Current,
                    )?;
                    if local_helpers::fused_bucket_is_empty(&program.body.line_prev_dispatch)
                        == Flag::Lowered
                    {
                        self.filter_lexical_line_bucket(
                            program,
                            source,
                            &program.body.line_prev_dispatch,
                            probe,
                            one_based,
                            WalkLineIndex(line_idx.0 + 1),
                            LineBucketSlot::Prev,
                        )?;
                    }
                    if local_helpers::fused_bucket_is_empty(&program.body.line_next_dispatch)
                        == Flag::Lowered
                        && let Some(prev_idx) = line_idx.0.checked_sub(1)
                    {
                        self.filter_lexical_line_bucket(
                            program,
                            source,
                            &program.body.line_next_dispatch,
                            probe,
                            one_based,
                            WalkLineIndex(prev_idx),
                            LineBucketSlot::Next,
                        )?;
                    }
                }
                Ok(Flag::Raised)
            }
            LexStage::Done => Ok(Flag::Lowered),
        }
    }

    /// Execute direct token loading, line dispatch setup, and the iterative lexical VM loop.
    pub(super) fn run_lexical_tail(
        &mut self,
        lex_plan: LexicalRootPlan,
        t_walk: Nanos,
    ) -> Result<(), WalkError> {
        let (program, source) = (self.input.program, self.input.source);
        if lex_plan.has_direct_tokens == Flag::Raised {
            let mut entries = mem::take(&mut self.scratch.lex_vm.direct_entries);
            {
                let active = self.owner.screener().active_view(&self.scratch.screener);
                post_walk::prepare_lexical_direct_entries(
                    active.active_token_roots,
                    program,
                    &mut entries,
                );
            }
            self.scratch.lex_vm.direct_entries = entries;
            if !self.scratch.lex_vm.direct_entries.is_empty() {
                self.lexical.file_tokens(
                    lex_plan.direct_selection,
                    &mut self.scratch.lex_vm.direct_toks,
                );
            }
        }
        self.scratch.lex_vm.has_lines = post_walk::has_active_lexical_lines(
            self.owner
                .screener()
                .active_view(&self.scratch.screener)
                .admitted_bits,
            program,
        );
        if self.scratch.lex_vm.has_lines == Flag::Raised {
            post_walk::prepare_line_tokens_and_spatial(self.scratch, program, source)?;
            let active = self.owner.screener().active_view(&self.scratch.screener);
            self.scratch.line_live.fill(active.admitted_bits, program);
        }
        loop {
            if self.scratch.lex_vm.exec_state != LexExecState::Idle {
                let Some(clause) = program.body.clauses.get(self.scratch.lex_vm.active_cid.0)
                else {
                    self.scratch.lex_vm.exec_state = LexExecState::Idle;
                    continue;
                };
                match self.scratch.lex_run_until_query(clause, source)? {
                    LexYield::Done => {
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
                    }
                    LexYield::CheckFact {
                        op_pc,
                        kind,
                        token,
                        property,
                    } => {
                        let test = match (kind, clause.vm.ops.get(op_pc.0)) {
                            (LexFactKind::Single, Some(VmOp::CheckFact { test, .. })) => test,
                            (LexFactKind::AnyOf(idx), Some(VmOp::CheckFactOr { tests, .. })) => {
                                tests.get(idx.0).ok_or(WalkError::Library)?
                            }
                            _ => return Err(WalkError::Library),
                        };
                        if local_helpers::check_fact_test(
                            &self.lexical.token_fact(token, property)?,
                            test,
                        ) == Flag::Raised
                        {
                            self.scratch.lex_fact_passed();
                        } else {
                            self.scratch.lex_fact_failed(kind);
                        }
                    }
                    LexYield::DescTokens {
                        op_pc,
                        selection,
                        parent_span,
                    } => {
                        self.scratch.clear_lexical_tokens();
                        self.lexical
                            .file_tokens(selection, &mut self.scratch.lexical_tokens);
                        self.scratch
                            .lex_resume_desc_tokens(clause, op_pc, parent_span)?;
                    }
                }
                continue;
            }
            if self.advance_lexical_stage(program, source)? == Flag::Lowered {
                break;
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
