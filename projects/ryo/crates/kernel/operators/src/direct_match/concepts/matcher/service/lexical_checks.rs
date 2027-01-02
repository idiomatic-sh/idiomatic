//! Lexical-only predicate checks (`source`, `line`, `regex`, `fact_or`, `join`, `tuple_set`) and `CapturePattern`.

use super::super::interface::MatcherServicePort;
use super::super::schema::{
    BoundSlotLookup, CollectKeysBase, JoinCompareOutcome, JoinIdx, JoinVal, JoinValFound, KeyNum,
    LiteralWordSet, MatchFlow, RegIdx,
};
use super::super::types::{Cand, NodeStep, VmRun};
use super::{MatcherLexicalSessionService, checks, local, local_join};
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactTest, CompiledJoinTest, JoinTarget, LexicalNoNode,
    LineExact, SlotTarget, SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::{
    RegexCheckData, SourceCheckData, VmTupleSetCheck,
};
use crate::direct_match::schema::BoundSlot;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::lexical_file::interface::LexicalFileServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{ByteSpan, Count, Flag, NameText, Offset};
use ryo_plan::pattern_plan::types::MatchProperty;

impl<Owner, L> MatcherLexicalSessionService<'_, Owner, L>
where
    Owner: MatcherServicePort,
    L: LexicalFileServicePort,
{
    /// Evaluate exact source-text allow/exclude sets on a lexical register candidate.
    pub(super) fn check_lexical_source(
        &self,
        run: &VmRun<'_, '_, LexicalNoNode>,
        reg: RegIdx,
        data: &SourceCheckData,
    ) -> Result<Flag, WalkError> {
        let bytes = local::slice_of(run.step.source, self.state.reg(reg)?.span())?;
        for group in &data.allow {
            if local::word_list_matches(LiteralWordSet(group), bytes) == Flag::Lowered {
                return Ok(Flag::Lowered);
            }
        }
        Ok(
            if data.exclude.iter().any(|item| item.as_ref() == bytes.0) {
                Flag::Lowered
            } else {
                Flag::Raised
            },
        )
    }

    /// Evaluate line-number and line-head predicates on a lexical register candidate.
    pub(super) fn check_lexical_line(
        &self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        reg: RegIdx,
        line_head: AncScope,
        exact: LineExact,
    ) -> Result<Flag, WalkError> {
        let span = self.state.reg(reg)?.span();
        let Ok(lo) = usize::try_from(span.start.0) else {
            return Err(WalkError::Library);
        };
        let starts = local::ensure_line_starts(run.step.source, run.step.line_starts);
        let line = starts.partition_point(|start| start.0 <= lo);
        if let LineExact::Exact(expected) = exact
            && line != expected.0
        {
            return Ok(Flag::Lowered);
        }
        if line_head == AncScope::Track {
            let line_start = match starts.get(line.saturating_sub(1)) {
                Some(offset) => offset.0,
                None => 0,
            };
            if !run
                .step
                .source
                .0
                .get(line_start..lo)
                .ok_or(WalkError::Library)?
                .iter()
                .all(|&byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
            {
                return Ok(Flag::Lowered);
            }
        }
        Ok(Flag::Raised)
    }

    /// Evaluate needle and regex match/exclude predicates on a lexical register candidate.
    pub(super) fn check_lexical_regex(
        &self,
        run: &VmRun<'_, '_, LexicalNoNode>,
        reg: RegIdx,
        data: &RegexCheckData,
    ) -> Result<Flag, WalkError> {
        let bytes = local::slice_of(run.step.source, self.state.reg(reg)?.span())?;
        Ok(
            if local::needles_ok(&data.needles, bytes) == Flag::Raised
                && data
                    .matches
                    .iter()
                    .all(|regex| local::regex_is_match(regex, bytes) == Flag::Raised)
                && !data
                    .excludes
                    .iter()
                    .any(|regex| local::regex_is_match(regex, bytes) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            },
        )
    }

    /// Evaluate disjunctive lexical token fact tests on `reg`.
    pub(super) fn check_lexical_fact_or(
        &self,
        reg: RegIdx,
        tests: &[CompiledFactTest],
    ) -> Result<Flag, WalkError> {
        let cand = self.state.reg(reg)?;
        for test in tests {
            let val = self.read_lexical_cand_fact(cand, test.property)?;
            if local::check_fact_test(&val, test) == Flag::Raised {
                return Ok(Flag::Raised);
            }
        }
        Ok(Flag::Lowered)
    }

    /// Read a join comparison value from an already-bound lexical capture slot.
    fn read_bound_join_val<'a>(
        &self,
        step: &mut NodeStep<'a, LexicalNoNode>,
        slot: BoundSlot<LexicalNoNode>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        let span = ByteSpan {
            start: slot.start,
            end: slot.end,
        };
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.start.0))))
            }
            MatchProperty::End => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(slot.end.0)))),
            MatchProperty::FieldIndex => match i64::try_from(slot.field_index.0) {
                Ok(num) => JoinValFound::Found(JoinVal::Num(KeyNum(num))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
                step.span_line_col(span, prop)
            }
            MatchProperty::Text => {
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(step.source, span)?))
            }
            MatchProperty::Fact(fact_prop) => {
                local_join::from_join_fact(self.read_lexical_bound_fact(slot.node, fact_prop)?)
            }
            MatchProperty::Op
            | MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable => JoinValFound::Absent,
        })
    }

    /// Read a join comparison value from a live lexical VM register candidate.
    fn read_cand_join_val<'a>(
        &self,
        step: &mut NodeStep<'a, LexicalNoNode>,
        cand: Cand<LexicalNoNode>,
        prop: MatchProperty,
    ) -> Result<JoinValFound<'a>, WalkError> {
        let (span, field_idx) = match cand {
            Cand::Node { facts, fi, .. } => (facts.span, fi),
            Cand::Token { token, fi, .. } => (token.span, fi),
        };
        Ok(match prop {
            MatchProperty::Start => {
                JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(span.start.0))))
            }
            MatchProperty::End => JoinValFound::Found(JoinVal::Num(KeyNum(i64::from(span.end.0)))),
            MatchProperty::FieldIndex => match i64::try_from(field_idx.0) {
                Ok(num) => JoinValFound::Found(JoinVal::Num(KeyNum(num))),
                Err(_) => JoinValFound::Absent,
            },
            MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
                step.span_line_col(span, prop)
            }
            MatchProperty::Text => {
                JoinValFound::Found(JoinVal::Bytes(local::slice_of(step.source, span)?))
            }
            MatchProperty::Fact(fact_prop) => {
                local_join::from_join_fact(self.read_lexical_cand_fact(cand, fact_prop)?)
            }
            MatchProperty::Op
            | MatchProperty::File
            | MatchProperty::FileLines
            | MatchProperty::FileExecutable
            | MatchProperty::FileModule
            | MatchProperty::FileReadable => JoinValFound::Absent,
        })
    }

    /// Evaluate a pushed two-slot join predicate on a lexical session.
    pub(super) fn check_lexical_join(
        &self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        self_reg: RegIdx,
        join_idx: JoinIdx,
    ) -> Result<Flag, WalkError> {
        let join_test: &CompiledJoinTest = run
            .prog
            .joins
            .get(usize::from(join_idx.0))
            .ok_or(WalkError::Library)?;
        if let CollectKeysBase::Active(base) = self.state.collect_keys_base
            && let JoinTarget::Slot(other_slot) = join_test.other
            && !self
                .state
                .slots
                .as_slice()
                .get(base.0..)
                .is_some_and(|inner| inner.iter().any(|bound| bound.slot == other_slot))
        {
            return Ok(Flag::Raised);
        }
        let cand = self.state.reg(self_reg)?;
        let JoinValFound::Found(lhs) =
            self.read_cand_join_val(run.step, cand, join_test.self_prop)?
        else {
            return Ok(Flag::Lowered);
        };
        let rhs_found = match join_test.other {
            JoinTarget::SelfCand => {
                self.read_cand_join_val(run.step, cand, join_test.other_prop)?
            }
            JoinTarget::Slot(other_slot) => {
                let BoundSlotLookup::Found(bound) = self.state.find_latest_slot(other_slot) else {
                    return Ok(Flag::Lowered);
                };
                self.read_bound_join_val(run.step, bound, join_test.other_prop)?
            }
        };
        let JoinValFound::Found(rhs) = rhs_found else {
            return Ok(Flag::Lowered);
        };
        Ok(match local_join::compare_join_vals(&lhs, &rhs, join_test) {
            JoinCompareOutcome::Undefined => Flag::Lowered,
            JoinCompareOutcome::Ordered(ord) => local::apply_ord(join_test.operator, ord),
        })
    }

    /// Evaluate a multi-column tuple membership check (`VmOp::CheckTupleSet`) on a lexical session.
    pub(super) fn check_lexical_tuple_set(
        &mut self,
        run: &VmRun<'_, '_, LexicalNoNode>,
        check: &VmTupleSetCheck,
    ) -> Result<Flag, WalkError> {
        if let CollectKeysBase::Active(base) = self.state.collect_keys_base {
            let Some(inner) = self.state.slots.as_slice().get(base.0..) else {
                return Err(WalkError::Library);
            };
            for col in &check.cols {
                if checks::slot_bound_in_slice(inner, col.slot) == Flag::Lowered {
                    return Ok(Flag::Raised);
                }
            }
        }
        self.state.clear_tuple_buf();
        let mut defined = Flag::Raised;
        for col in &check.cols {
            let BoundSlotLookup::Found(bound) = self.state.find_latest_slot(col.slot) else {
                defined = Flag::Lowered;
                break;
            };
            match col.property {
                MatchProperty::Text => {
                    let span = ByteSpan {
                        start: bound.start,
                        end: bound.end,
                    };
                    let bytes = local::slice_of(run.step.source, span)?;
                    if col.lower == Flag::Raised {
                        checks::append_tuple_col_lower(&mut self.state.tuple_buf, bytes)?;
                    } else {
                        checks::append_tuple_col_exact(&mut self.state.tuple_buf, bytes)?;
                    }
                }
                MatchProperty::Fact(prop) => {
                    let val = self.read_lexical_bound_fact(bound.node, prop)?;
                    let bytes = match &val {
                        SyntaxValue::Text(text) => text.as_bytes(),
                        SyntaxValue::BindingState(state) => NameText::from(*state).0.as_bytes(),
                        SyntaxValue::BindingAccess(access) => NameText::from(*access).0.as_bytes(),
                        SyntaxValue::PatternStatus(status) => NameText::from(*status).0.as_bytes(),
                        SyntaxValue::Absent
                        | SyntaxValue::Number(_)
                        | SyntaxValue::Expression(_)
                        | SyntaxValue::FloatOrder { .. }
                        | SyntaxValue::Items(_) => {
                            defined = Flag::Lowered;
                            break;
                        }
                    };
                    if col.lower == Flag::Raised {
                        checks::append_tuple_col_lower(
                            &mut self.state.tuple_buf,
                            SourceBytes(bytes),
                        )?;
                    } else {
                        checks::append_tuple_col_exact(
                            &mut self.state.tuple_buf,
                            SourceBytes(bytes),
                        )?;
                    }
                }
                MatchProperty::File
                | MatchProperty::FileLines
                | MatchProperty::FileExecutable
                | MatchProperty::FileModule
                | MatchProperty::FileReadable
                | MatchProperty::Op
                | MatchProperty::FieldIndex
                | MatchProperty::Start
                | MatchProperty::End
                | MatchProperty::Line
                | MatchProperty::EndLine
                | MatchProperty::Column => {
                    defined = Flag::Lowered;
                    break;
                }
            }
        }
        Ok(if defined == Flag::Lowered {
            Flag::Lowered
        } else {
            let present = check.set.contains(self.state.tuple_buf.0.as_slice());
            if present == (check.negated == Flag::Lowered) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        })
    }

    /// Execute `VmOp::CapturePattern` on a lexical session.
    pub(super) fn exec_lexical_capture(
        &mut self,
        run: &mut VmRun<'_, '_, LexicalNoNode>,
        pc: Count,
        cand: Cand<LexicalNoNode>,
        slot: SlotTarget,
        pattern: &CapturePattern,
    ) -> Result<MatchFlow, WalkError> {
        let saved = self.state.slots.len();
        let SlotTarget::Slot(slot_id) = slot else {
            let ok = match pattern {
                CapturePattern::Whole => Flag::Raised,
                CapturePattern::Group(regex) => {
                    if regex
                        .0
                        .is_match(local::slice_of(run.step.source, cand.span())?.0)
                    {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
            };
            if ok == Flag::Lowered {
                return Ok(MatchFlow::Continue);
            }
            return self.exec_lexical_ops(run, Count(pc.0 + 1));
        };
        match pattern {
            CapturePattern::Whole => {
                self.state.slots.push(local::make_bound_slot(slot_id, cand));
                let flow_res = self.exec_lexical_ops(run, Count(pc.0 + 1));
                self.state.truncate_slots(saved);
                flow_res
            }
            CapturePattern::Group(regex) => {
                let meta = checks::cand_meta(cand);
                let target_group = if regex.0.captures_len() > 1 { 1 } else { 0 };
                for cap in regex
                    .0
                    .captures_iter(local::slice_of(run.step.source, meta.span)?.0)
                {
                    let Some(found) = cap.get(target_group) else {
                        continue;
                    };
                    let Ok(start_off) = u32::try_from(found.start()) else {
                        return Err(WalkError::Library);
                    };
                    let Ok(end_off) = u32::try_from(found.end()) else {
                        return Err(WalkError::Library);
                    };
                    self.state.slots.push(BoundSlot {
                        slot: slot_id,
                        id: meta.id,
                        start: Offset(meta.span.start.0 + start_off),
                        end: Offset(meta.span.start.0 + end_off),
                        field_index: meta.fi,
                        node: DirectBoundNode::Leaf,
                        anc_ref: AncKindsRef::None,
                    });
                    let flow_res = self.exec_lexical_ops(run, Count(pc.0 + 1));
                    self.state.truncate_slots(saved);
                    if flow_res? == MatchFlow::Stop {
                        return Ok(MatchFlow::Stop);
                    }
                }
                Ok(MatchFlow::Continue)
            }
        }
    }
}
