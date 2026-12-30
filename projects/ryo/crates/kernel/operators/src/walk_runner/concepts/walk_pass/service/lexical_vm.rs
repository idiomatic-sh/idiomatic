//! Non-recursive iterative stack-machine VM for syntax-independent lexical clauses.

use super::super::constants::{
    LEX_BINDINGS_RETAIN_CAP, LEX_FRAME_TOKS_RETAIN_CAP, LEX_FRAMES_RETAIN_CAP,
    LEX_GROUP_SPANS_RETAIN_CAP, LEX_REGS_RETAIN_CAP,
};
use super::super::types::{
    LexCand, LexCollectPhase, LexExecState, LexFactKind, LexFrame, LexStackMark, LexStage,
    LexStepVerdict, LexStreamPhase, LexYield, MatchCount, OpIndex, RegId, SpanLen, SpanOffset,
    SpanRange, VmPc, WalkPassScratch,
};
use super::{lexical_checks, lines, local_helpers};
use crate::direct_match::concepts::vm_ir::schema::{
    AxisExec, CapturePattern, ClauseId, SlotTarget, SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::VmOp;
use crate::direct_match::concepts::vm_search::schema::CompiledByteRegex;
use crate::direct_match::schema::CompiledClause;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSelection;
use ryo_language::{ByteSpan, Count, Flag, Offset};
use ryo_plan::pattern_plan::types::MatchElement;

impl WalkPassScratch {
    /// Reset per-clause lexical VM state and seed register 0 with `root`.
    pub(super) fn lex_start_clause(&mut self, cid: ClauseId, root: LexCand) {
        self.lex_vm.regs.clear();
        if self.lex_vm.regs.capacity() > LEX_REGS_RETAIN_CAP {
            self.lex_vm.regs.shrink_to(LEX_REGS_RETAIN_CAP);
        }
        self.lex_vm.bindings.clear();
        if self.lex_vm.bindings.capacity() > LEX_BINDINGS_RETAIN_CAP {
            self.lex_vm.bindings.shrink_to(LEX_BINDINGS_RETAIN_CAP);
        }
        self.lex_vm.frames.clear();
        if self.lex_vm.frames.capacity() > LEX_FRAMES_RETAIN_CAP {
            self.lex_vm.frames.shrink_to(LEX_FRAMES_RETAIN_CAP);
        }
        self.lex_vm.frame_toks.clear();
        if self.lex_vm.frame_toks.capacity() > LEX_FRAME_TOKS_RETAIN_CAP {
            self.lex_vm.frame_toks.shrink_to(LEX_FRAME_TOKS_RETAIN_CAP);
        }
        self.lex_vm.group_spans.clear();
        if self.lex_vm.group_spans.capacity() > LEX_GROUP_SPANS_RETAIN_CAP {
            self.lex_vm
                .group_spans
                .shrink_to(LEX_GROUP_SPANS_RETAIN_CAP);
        }
        self.lex_vm.sub_hit_ranges.clear();
        if self.lex_vm.sub_hit_ranges.capacity() > LEX_FRAMES_RETAIN_CAP {
            self.lex_vm.sub_hit_ranges.shrink_to(LEX_FRAMES_RETAIN_CAP);
        }
        self.lex_vm.sub_hit_bindings.clear();
        if self.lex_vm.sub_hit_bindings.capacity() > LEX_BINDINGS_RETAIN_CAP {
            self.lex_vm
                .sub_hit_bindings
                .shrink_to(LEX_BINDINGS_RETAIN_CAP);
        }
        self.lex_set_reg(RegId(0), root);
        self.lex_vm.active_cid = cid;
        self.lex_vm.pc = VmPc(0);
        self.lex_vm.fact_or_idx = LexStackMark(0);
        self.lex_vm.exec_state = LexExecState::Step;
    }

    /// Advance the lexical VM PC by one instruction after an external fact check passed.
    #[inline]
    pub(super) fn lex_fact_passed(&mut self) {
        self.lex_vm.fact_or_idx = LexStackMark(0);
        self.lex_vm.pc = VmPc(self.lex_vm.pc.0 + 1);
        self.lex_vm.exec_state = LexExecState::Step;
    }

    /// Advance to the next `CheckFactOr` arm or switch to backtracking when a fact check failed.
    #[inline]
    pub(super) fn lex_fact_failed(&mut self, kind: LexFactKind) {
        match kind {
            LexFactKind::Single => {
                self.lex_vm.fact_or_idx = LexStackMark(0);
                self.lex_vm.exec_state = LexExecState::Backtrack;
            }
            LexFactKind::AnyOf(idx) => {
                self.lex_vm.fact_or_idx = LexStackMark(idx.0 + 1);
                self.lex_vm.exec_state = LexExecState::Step;
            }
        }
    }

    /// Push a descendant-token frame populated from `self.lexical_tokens` and prepare to advance it.
    pub(super) fn lex_resume_desc_tokens(
        &mut self,
        clause: &CompiledClause,
        op_pc: OpIndex,
        parent_span: ByteSpan,
    ) -> Result<(), WalkError> {
        let Some(VmOp::DescendantAxis(desc)) = clause.vm.ops.get(op_pc.0) else {
            return Err(WalkError::Library);
        };
        let toks_start = LexStackMark(self.lex_vm.frame_toks.len());
        self.lex_vm.frame_toks.reserve(self.lexical_tokens.0.len());
        for &tok in &self.lexical_tokens.0 {
            if tok.span.start >= parent_span.start
                && tok.span.end <= parent_span.end
                && local_helpers::kind_filter_matches(&desc.kinds, tok.kind) == Flag::Raised
            {
                self.lex_vm.frame_toks.push(tok);
            }
        }
        let toks_end = LexStackMark(self.lex_vm.frame_toks.len());
        let saved_bindings = LexStackMark(self.lex_vm.bindings.len());
        let sub_pc = VmPc(op_pc.0 + 1);
        let cont_pc = VmPc(op_pc.0 + usize::from(desc.sub_len));
        let dst = RegId(desc.dst);
        let frame = match desc.exec {
            AxisExec::ProbeExists
            | AxisExec::ProbeAbsent
            | AxisExec::ProbeCount(_)
            | AxisExec::ProbeMoreThan(_) => LexFrame::DescProbe {
                sub_pc,
                cont_pc,
                dst,
                exec: desc.exec,
                saved_bindings,
                toks_start,
                toks_end,
                cursor: toks_start,
                matched_count: MatchCount(0),
                saw_sub_hit: Flag::Lowered,
                in_cont: Flag::Lowered,
            },
            AxisExec::StreamExists | AxisExec::StreamFirst => LexFrame::DescStream {
                sub_pc,
                cont_pc,
                dst,
                first_only: if desc.exec == AxisExec::StreamFirst {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
                saved_bindings,
                toks_start,
                toks_end,
                tok_cursor: toks_start,
                hit_start: LexStackMark(self.lex_vm.sub_hit_ranges.len()),
                bind_start: LexStackMark(self.lex_vm.sub_hit_bindings.len()),
                hit_cursor: LexStackMark(self.lex_vm.sub_hit_ranges.len()),
                phase: LexStreamPhase::RunSub,
            },
            AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
                LexFrame::DescCollect {
                    sub_pc,
                    cont_pc,
                    dst,
                    exec: desc.exec,
                    saved_bindings,
                    toks_start,
                    toks_end,
                    tok_cursor: toks_start,
                    witness_start: LexStackMark(self.lex_vm.sub_hit_ranges.len()),
                    bind_start: LexStackMark(self.lex_vm.sub_hit_bindings.len()),
                    witness_end: LexStackMark(self.lex_vm.sub_hit_ranges.len()),
                    witness_cursor: LexStackMark(self.lex_vm.sub_hit_ranges.len()),
                    phase: LexCollectPhase::CollectSubs,
                }
            }
        };
        self.lex_vm.frames.push(frame);
        self.lex_vm.exec_state = LexExecState::Backtrack;
        Ok(())
    }

    /// Collect primary regex capture group spans for `cand` and push a `CaptureGroup` frame.
    fn lex_push_capture_group(
        &mut self,
        cand: LexCand,
        slot: SlotTarget,
        regex: &CompiledByteRegex,
        source: SourceBytes<'_>,
        pc: VmPc,
    ) -> Result<(), WalkError> {
        let span = cand.span();
        let bytes = lines::slice_span(source, span)?;
        let base = usize::try_from(span.start.0).map_err(|_| WalkError::Library)?;
        let spans_start = LexStackMark(self.lex_vm.group_spans.len());
        let target_group = if regex.0.captures_len() > 1 { 1 } else { 0 };
        for cap in regex.0.captures_iter(bytes.0) {
            if let Some(found) = cap.get(target_group) {
                let g_lo = u32::try_from(base + found.start()).map_err(|_| WalkError::Library)?;
                let g_hi = u32::try_from(base + found.end()).map_err(|_| WalkError::Library)?;
                self.lex_vm.group_spans.push(ByteSpan {
                    start: Offset(g_lo),
                    end: Offset(g_hi),
                });
            }
        }
        let spans_end = LexStackMark(self.lex_vm.group_spans.len());
        self.lex_vm.frames.push(LexFrame::CaptureGroup {
            next_pc: VmPc(pc.0 + 1),
            saved_bindings: LexStackMark(self.lex_vm.bindings.len()),
            cand_kind: cand.kind(),
            cand_fi: cand.field_index(),
            slot,
            spans_start,
            spans_end,
            cursor: spans_start,
        });
        self.lex_vm.exec_state = LexExecState::Backtrack;
        Ok(())
    }

    /// Record an `EndSub` hit onto the enclosing descendant frame or `lexical_hits` if top-level.
    fn lex_record_end_sub(&mut self) -> Result<(), WalkError> {
        match self.lex_vm.frames.last_mut() {
            Some(LexFrame::DescProbe {
                saw_sub_hit,
                in_cont,
                ..
            }) if *in_cont == Flag::Lowered => {
                *saw_sub_hit = Flag::Raised;
                Ok(())
            }
            Some(
                LexFrame::DescStream {
                    phase: LexStreamPhase::RunSub,
                    ..
                }
                | LexFrame::DescCollect {
                    phase: LexCollectPhase::CollectSubs,
                    ..
                },
            ) => {
                let start = SpanOffset(self.lex_vm.sub_hit_bindings.len());
                let len = SpanLen(self.lex_vm.bindings.len());
                self.lex_vm
                    .sub_hit_bindings
                    .extend_from_slice(&self.lex_vm.bindings);
                self.lex_vm.sub_hit_ranges.push(SpanRange { start, len });
                Ok(())
            }
            _ => self.push_lexical_hit(),
        }
    }

    /// Evaluate a single linear (non-branching, non-lexical-port) instruction.
    fn lex_eval_linear(
        &mut self,
        clause: &CompiledClause,
        source: SourceBytes<'_>,
        op: &VmOp,
    ) -> Result<LexStepVerdict, WalkError> {
        match op {
            VmOp::CaptureWhole { reg, slot } => {
                let cand = self.lex_reg(RegId(*reg))?;
                self.lex_vm.bindings.push(cand.into_bound(*slot));
                Ok(LexStepVerdict::Next)
            }
            VmOp::CheckPrefix { reg, prefix } => {
                let bytes = lines::slice_span(source, self.lex_reg(RegId(*reg))?.span())?;
                Ok(if bytes.0.starts_with(prefix.as_ref()) {
                    LexStepVerdict::Next
                } else {
                    LexStepVerdict::Reject
                })
            }
            VmOp::ExcludePrefix { reg, prefix } => {
                let bytes = lines::slice_span(source, self.lex_reg(RegId(*reg))?.span())?;
                Ok(if bytes.0.starts_with(prefix.as_ref()) {
                    LexStepVerdict::Reject
                } else {
                    LexStepVerdict::Next
                })
            }
            VmOp::CheckSource { reg, data } => {
                lexical_checks::eval_check_source(source, self.lex_reg(RegId(*reg))?.span(), data)
            }
            VmOp::CheckLine {
                reg,
                line_head,
                exact,
            } => self.lex_eval_check_line(source, RegId(*reg), *line_head, *exact),
            VmOp::CheckRegex { reg, data } => {
                lexical_checks::eval_check_regex(source, self.lex_reg(RegId(*reg))?.span(), data)
            }
            VmOp::CheckJoin { self_reg, join_idx } => {
                let cand = self.lex_reg(RegId(*self_reg))?;
                let test = clause
                    .vm
                    .joins
                    .get(usize::from(*join_idx))
                    .ok_or(WalkError::Library)?;
                Ok(if self.lex_eval_join(source, cand, test)? == Flag::Raised {
                    LexStepVerdict::Next
                } else {
                    LexStepVerdict::Reject
                })
            }
            VmOp::CheckTupleSet(check) => {
                Ok(if self.lex_eval_tuple_set(source, check)? == Flag::Raised {
                    LexStepVerdict::Next
                } else {
                    LexStepVerdict::Reject
                })
            }
            VmOp::FieldNode { .. }
            | VmOp::FieldNodeMulti(_)
            | VmOp::ParentNode { .. }
            | VmOp::ParentNodeMulti(_)
            | VmOp::NearestNode(_)
            | VmOp::AncestorNode(_)
            | VmOp::SemanticEdge(_)
            | VmOp::CapturePattern { .. }
            | VmOp::CheckFact { .. }
            | VmOp::CheckFactOr { .. }
            | VmOp::CheckFieldIndex { .. }
            | VmOp::CheckTag { .. }
            | VmOp::CheckOp { .. }
            | VmOp::ChildAxis(_)
            | VmOp::DescendantAxis(_)
            | VmOp::SiblingAxis(_)
            | VmOp::EndSub
            | VmOp::Emit => Err(WalkError::Library),
        }
    }

    /// Advance one top `DescProbe` frame; sets `exec_state = Step` when resuming a branch.
    fn step_desc_probe(&mut self) -> Result<(), WalkError> {
        let Some(LexFrame::DescProbe {
            sub_pc,
            cont_pc,
            dst,
            exec,
            saved_bindings,
            toks_start,
            toks_end,
            cursor,
            matched_count,
            saw_sub_hit,
            in_cont,
        }) = self.lex_vm.frames.last_mut()
        else {
            return Err(WalkError::Library);
        };
        self.lex_vm.bindings.truncate(saved_bindings.0);
        if *in_cont == Flag::Raised {
            self.lex_vm.frame_toks.truncate(toks_start.0);
            self.lex_vm
                .frames
                .truncate(self.lex_vm.frames.len().saturating_sub(1));
            return Ok(());
        }
        if *saw_sub_hit == Flag::Raised {
            *saw_sub_hit = Flag::Lowered;
            matched_count.0 = matched_count.0.saturating_add(1);
            match *exec {
                AxisExec::ProbeExists => {
                    *in_cont = Flag::Raised;
                    self.lex_vm.pc = *cont_pc;
                    self.lex_vm.exec_state = LexExecState::Step;
                    return Ok(());
                }
                AxisExec::ProbeAbsent => {
                    self.lex_vm.frame_toks.truncate(toks_start.0);
                    self.lex_vm
                        .frames
                        .truncate(self.lex_vm.frames.len().saturating_sub(1));
                    return Ok(());
                }
                AxisExec::ProbeMoreThan(min_count) if matched_count.0 > min_count => {
                    *in_cont = Flag::Raised;
                    self.lex_vm.pc = *cont_pc;
                    self.lex_vm.exec_state = LexExecState::Step;
                    return Ok(());
                }
                AxisExec::ProbeCount(_)
                | AxisExec::ProbeMoreThan(_)
                | AxisExec::StreamExists
                | AxisExec::StreamFirst
                | AxisExec::CollectLast
                | AxisExec::CollectCount(_)
                | AxisExec::CollectMoreThan(_) => {}
            }
        }
        if cursor.0 < toks_end.0 {
            let tok_idx = cursor.0 - toks_start.0;
            let tok = *self
                .lex_vm
                .frame_toks
                .get(cursor.0)
                .ok_or(WalkError::Library)?;
            cursor.0 += 1;
            let (dst_reg, next_sub_pc) = (*dst, *sub_pc);
            self.lex_set_reg(
                dst_reg,
                LexCand::Token {
                    token: tok,
                    fi: Count(tok_idx),
                },
            );
            self.lex_vm.pc = next_sub_pc;
            self.lex_vm.exec_state = LexExecState::Step;
            return Ok(());
        }
        let pass = match *exec {
            AxisExec::ProbeAbsent => true,
            AxisExec::ProbeCount(expected) => matched_count.0 == expected,
            AxisExec::ProbeExists
            | AxisExec::ProbeMoreThan(_)
            | AxisExec::StreamExists
            | AxisExec::StreamFirst
            | AxisExec::CollectLast
            | AxisExec::CollectCount(_)
            | AxisExec::CollectMoreThan(_) => false,
        };
        if pass {
            *in_cont = Flag::Raised;
            self.lex_vm.pc = *cont_pc;
            self.lex_vm.exec_state = LexExecState::Step;
            return Ok(());
        }
        self.lex_vm.frame_toks.truncate(toks_start.0);
        self.lex_vm
            .frames
            .truncate(self.lex_vm.frames.len().saturating_sub(1));
        Ok(())
    }

    /// Advance one top `DescStream` frame; sets `exec_state = Step` when resuming a branch.
    fn step_desc_stream(&mut self) -> Result<(), WalkError> {
        let Some(LexFrame::DescStream {
            sub_pc,
            cont_pc,
            dst,
            first_only,
            saved_bindings,
            toks_start,
            toks_end,
            tok_cursor,
            hit_start,
            bind_start,
            hit_cursor,
            phase,
        }) = self.lex_vm.frames.last_mut()
        else {
            return Err(WalkError::Library);
        };
        self.lex_vm.bindings.truncate(saved_bindings.0);
        if *phase == LexStreamPhase::ReplayHits {
            if *first_only == Flag::Raised && hit_cursor.0 > hit_start.0 {
                self.lex_vm.sub_hit_ranges.truncate(hit_start.0);
                self.lex_vm.sub_hit_bindings.truncate(bind_start.0);
                self.lex_vm.frame_toks.truncate(toks_start.0);
                self.lex_vm
                    .frames
                    .truncate(self.lex_vm.frames.len().saturating_sub(1));
                return Ok(());
            }
            if hit_cursor.0 < self.lex_vm.sub_hit_ranges.len() {
                let range = *self
                    .lex_vm
                    .sub_hit_ranges
                    .get(hit_cursor.0)
                    .ok_or(WalkError::Library)?;
                hit_cursor.0 += 1;
                let hi = range.start.0.saturating_add(range.len.0);
                let slice = self
                    .lex_vm
                    .sub_hit_bindings
                    .get(range.start.0..hi)
                    .ok_or(WalkError::Library)?;
                self.lex_vm.bindings.extend_from_slice(slice);
                self.lex_vm.pc = *cont_pc;
                self.lex_vm.exec_state = LexExecState::Step;
                return Ok(());
            }
            self.lex_vm.sub_hit_ranges.truncate(hit_start.0);
            self.lex_vm.sub_hit_bindings.truncate(bind_start.0);
            *phase = LexStreamPhase::RunSub;
        }
        if self.lex_vm.sub_hit_ranges.len() > hit_start.0 {
            *phase = LexStreamPhase::ReplayHits;
            *hit_cursor = *hit_start;
            return Ok(());
        }
        if tok_cursor.0 < toks_end.0 {
            let tok_idx = tok_cursor.0 - toks_start.0;
            let tok = *self
                .lex_vm
                .frame_toks
                .get(tok_cursor.0)
                .ok_or(WalkError::Library)?;
            tok_cursor.0 += 1;
            let (dst_reg, next_sub_pc) = (*dst, *sub_pc);
            self.lex_set_reg(
                dst_reg,
                LexCand::Token {
                    token: tok,
                    fi: Count(tok_idx),
                },
            );
            self.lex_vm.pc = next_sub_pc;
            self.lex_vm.exec_state = LexExecState::Step;
            return Ok(());
        }
        self.lex_vm.sub_hit_ranges.truncate(hit_start.0);
        self.lex_vm.sub_hit_bindings.truncate(bind_start.0);
        self.lex_vm.frame_toks.truncate(toks_start.0);
        self.lex_vm
            .frames
            .truncate(self.lex_vm.frames.len().saturating_sub(1));
        Ok(())
    }

    /// Advance one top `DescCollect` frame; sets `exec_state = Step` when resuming a branch.
    fn step_desc_collect(&mut self) -> Result<(), WalkError> {
        let Some(LexFrame::DescCollect {
            sub_pc,
            cont_pc,
            dst,
            exec,
            saved_bindings,
            toks_start,
            toks_end,
            tok_cursor,
            witness_start,
            bind_start,
            witness_end,
            witness_cursor,
            phase,
        }) = self.lex_vm.frames.last_mut()
        else {
            return Err(WalkError::Library);
        };
        self.lex_vm.bindings.truncate(saved_bindings.0);
        if *phase == LexCollectPhase::CollectSubs {
            if tok_cursor.0 < toks_end.0 {
                let tok_idx = tok_cursor.0 - toks_start.0;
                let tok = *self
                    .lex_vm
                    .frame_toks
                    .get(tok_cursor.0)
                    .ok_or(WalkError::Library)?;
                tok_cursor.0 += 1;
                let (dst_reg, next_sub_pc) = (*dst, *sub_pc);
                self.lex_set_reg(
                    dst_reg,
                    LexCand::Token {
                        token: tok,
                        fi: Count(tok_idx),
                    },
                );
                self.lex_vm.pc = next_sub_pc;
                self.lex_vm.exec_state = LexExecState::Step;
                return Ok(());
            }
            *witness_end = LexStackMark(self.lex_vm.sub_hit_ranges.len());
            let matched = witness_end.0.saturating_sub(witness_start.0);
            let matched_u32 = u32::try_from(matched).map_err(|_| WalkError::Library)?;
            let replay = match *exec {
                AxisExec::CollectLast if matched > 0 => {
                    *witness_cursor = LexStackMark(witness_end.0 - 1);
                    true
                }
                AxisExec::CollectCount(expected) if matched_u32 == expected => {
                    *witness_cursor = *witness_start;
                    true
                }
                AxisExec::CollectMoreThan(min_count) if matched_u32 > min_count => {
                    *witness_cursor = *witness_start;
                    true
                }
                AxisExec::ProbeExists
                | AxisExec::ProbeAbsent
                | AxisExec::ProbeCount(_)
                | AxisExec::ProbeMoreThan(_)
                | AxisExec::StreamExists
                | AxisExec::StreamFirst
                | AxisExec::CollectLast
                | AxisExec::CollectCount(_)
                | AxisExec::CollectMoreThan(_) => false,
            };
            if replay {
                *phase = LexCollectPhase::ReplayWitnesses;
                return Ok(());
            }
            self.lex_vm.sub_hit_ranges.truncate(witness_start.0);
            self.lex_vm.sub_hit_bindings.truncate(bind_start.0);
            self.lex_vm.frame_toks.truncate(toks_start.0);
            self.lex_vm
                .frames
                .truncate(self.lex_vm.frames.len().saturating_sub(1));
            return Ok(());
        }
        if witness_cursor.0 < witness_end.0 {
            let range = *self
                .lex_vm
                .sub_hit_ranges
                .get(witness_cursor.0)
                .ok_or(WalkError::Library)?;
            witness_cursor.0 += 1;
            let hi = range.start.0.saturating_add(range.len.0);
            let slice = self
                .lex_vm
                .sub_hit_bindings
                .get(range.start.0..hi)
                .ok_or(WalkError::Library)?;
            self.lex_vm.bindings.extend_from_slice(slice);
            self.lex_vm.pc = *cont_pc;
            self.lex_vm.exec_state = LexExecState::Step;
            return Ok(());
        }
        self.lex_vm.sub_hit_ranges.truncate(witness_start.0);
        self.lex_vm.sub_hit_bindings.truncate(bind_start.0);
        self.lex_vm.frame_toks.truncate(toks_start.0);
        self.lex_vm
            .frames
            .truncate(self.lex_vm.frames.len().saturating_sub(1));
        Ok(())
    }

    /// Execute lexical VM instructions iteratively until completion or an external lexical port query.
    pub(super) fn lex_run_until_query(
        &mut self,
        clause: &CompiledClause,
        source: SourceBytes<'_>,
    ) -> Result<LexYield, WalkError> {
        while self.lex_vm.exec_state != LexExecState::Idle {
            if self.lex_vm.exec_state == LexExecState::Backtrack {
                match self.lex_vm.frames.last() {
                    None => self.lex_vm.exec_state = LexExecState::Idle,
                    Some(LexFrame::CaptureGroup { .. }) => self.step_capture_group()?,
                    Some(LexFrame::DescProbe { .. }) => self.step_desc_probe()?,
                    Some(LexFrame::DescStream { .. }) => self.step_desc_stream()?,
                    Some(LexFrame::DescCollect { .. }) => self.step_desc_collect()?,
                }
                continue;
            }
            let pc = self.lex_vm.pc.0;
            let Some(op) = clause.vm.ops.get(pc) else {
                self.lex_vm.exec_state = LexExecState::Backtrack;
                continue;
            };
            match op {
                VmOp::CapturePattern { reg, slot, pattern } => {
                    let cand = self.lex_reg(RegId(*reg))?;
                    match &**pattern {
                        CapturePattern::Whole => {
                            if let SlotTarget::Slot(slot_idx) = *slot {
                                self.lex_vm.bindings.push(cand.into_bound(slot_idx));
                            }
                            self.lex_vm.pc = VmPc(pc + 1);
                        }
                        CapturePattern::Group(regex) => {
                            self.lex_push_capture_group(cand, *slot, regex, source, VmPc(pc))?;
                        }
                    }
                }
                VmOp::DescendantAxis(desc) => {
                    if desc.element != MatchElement::Token {
                        return Err(WalkError::Library);
                    }
                    return Ok(LexYield::DescTokens {
                        op_pc: OpIndex(pc),
                        selection: TokenSelection::from(&desc.tok_scope),
                        parent_span: self.lex_reg(RegId(desc.src))?.span(),
                    });
                }
                VmOp::CheckFact { reg, test } => match self.lex_reg(RegId(*reg))? {
                    LexCand::Token { token, .. } => {
                        return Ok(LexYield::CheckFact {
                            op_pc: OpIndex(pc),
                            kind: LexFactKind::Single,
                            token,
                            property: test.property,
                        });
                    }
                    LexCand::File { .. } => self.lex_vm.exec_state = LexExecState::Backtrack,
                },
                VmOp::CheckFactOr { reg, tests } => match self.lex_reg(RegId(*reg))? {
                    LexCand::Token { token, .. } => {
                        let idx = self.lex_vm.fact_or_idx;
                        if let Some(test) = tests.get(idx.0) {
                            return Ok(LexYield::CheckFact {
                                op_pc: OpIndex(pc),
                                kind: LexFactKind::AnyOf(idx),
                                token,
                                property: test.property,
                            });
                        }
                        self.lex_vm.fact_or_idx = LexStackMark(0);
                        self.lex_vm.exec_state = LexExecState::Backtrack;
                    }
                    LexCand::File { .. } => {
                        self.lex_vm.fact_or_idx = LexStackMark(0);
                        self.lex_vm.exec_state = LexExecState::Backtrack;
                    }
                },
                VmOp::EndSub => {
                    self.lex_record_end_sub()?;
                    self.lex_vm.exec_state = LexExecState::Backtrack;
                }
                VmOp::Emit => {
                    self.push_lexical_hit()?;
                    self.lex_vm.exec_state = LexExecState::Backtrack;
                }
                VmOp::CaptureWhole { .. }
                | VmOp::CheckPrefix { .. }
                | VmOp::ExcludePrefix { .. }
                | VmOp::CheckSource { .. }
                | VmOp::CheckLine { .. }
                | VmOp::CheckRegex { .. }
                | VmOp::CheckJoin { .. }
                | VmOp::CheckTupleSet(_) => match self.lex_eval_linear(clause, source, op)? {
                    LexStepVerdict::Next => self.lex_vm.pc = VmPc(pc + 1),
                    LexStepVerdict::Reject => self.lex_vm.exec_state = LexExecState::Backtrack,
                },
                VmOp::FieldNode { .. }
                | VmOp::FieldNodeMulti(_)
                | VmOp::ParentNode { .. }
                | VmOp::ParentNodeMulti(_)
                | VmOp::NearestNode(_)
                | VmOp::AncestorNode(_)
                | VmOp::SemanticEdge(_)
                | VmOp::CheckFieldIndex { .. }
                | VmOp::CheckTag { .. }
                | VmOp::CheckOp { .. }
                | VmOp::ChildAxis(_)
                | VmOp::SiblingAxis(_) => return Err(WalkError::Library),
            }
        }
        Ok(LexYield::Done)
    }

    /// Advance one step of `LexStage::DirectTokens` over `direct_toks` x `direct_entries`.
    pub(super) fn advance_lexical_direct_tokens(&mut self) {
        let entries_len = self.lex_vm.direct_entries.len();
        let cur_tok_i = self.lex_vm.tok_idx.0;
        if entries_len > 0
            && let Some(&tok) = self.lex_vm.direct_toks.0.get(cur_tok_i)
        {
            let cur_ent_i = self.lex_vm.ent_idx.0;
            if let Some(&ent) = self.lex_vm.direct_entries.get(cur_ent_i) {
                self.lex_vm.ent_idx.0 += 1;
                if self.lex_vm.ent_idx.0 >= entries_len {
                    self.lex_vm.tok_idx.0 += 1;
                    self.lex_vm.ent_idx = LexStackMark(0);
                }
                if ent.any_kind == Flag::Raised || ent.kind_mask[tok.kind] == Flag::Raised {
                    self.lex_start_clause(
                        ent.cid,
                        LexCand::Token {
                            token: tok,
                            fi: Count(cur_tok_i),
                        },
                    );
                }
            } else {
                self.lex_vm.tok_idx.0 += 1;
                self.lex_vm.ent_idx = LexStackMark(0);
            }
        } else {
            self.lex_vm.stage = LexStage::FileClauses;
        }
    }
}
