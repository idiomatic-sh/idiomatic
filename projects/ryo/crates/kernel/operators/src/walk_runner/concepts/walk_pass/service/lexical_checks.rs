//! Pure lexical predicate checks and `WalkPassScratch` line/join/tuple-set evaluators.

use super::super::constants::{LEX_SLOT_POS_RETAIN_CAP, LEX_TUPLE_BUF_RETAIN_CAP};
use super::super::types::{
    LexCand, LexExecState, LexFrame, LexReg, LexSlotPos, LexStackMark, LexStepVerdict, LineDelta,
    RegId, WalkPassScratch,
};
use super::{lines, local_helpers};
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CompiledJoinTest, JoinAffix, JoinTarget, LexicalNoNode, LineExact, SlotTarget,
    SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::{
    RegexCheckData, SourceCheckData, VmTupleSetCheck,
};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Count, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::MatchProperty;

/// Read raw text bytes from a lexical span for join / tuple-set checks.
pub(super) fn read_prop_bytes(
    source: SourceBytes<'_>,
    span: ByteSpan,
    prop: MatchProperty,
) -> Result<SourceBytes<'_>, WalkError> {
    match prop {
        MatchProperty::Text => lines::slice_span(source, span),
        MatchProperty::Fact(_)
        | MatchProperty::File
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
        | MatchProperty::Column => Err(WalkError::Library),
    }
}

/// Apply an integer line-offset `JoinAffix::Add` adjustment when present.
#[inline]
pub(super) const fn apply_line_affix(line: LineDelta, affix: &JoinAffix) -> LineDelta {
    match affix {
        JoinAffix::Add(delta) => LineDelta(line.0.saturating_add(*delta)),
        JoinAffix::None | JoinAffix::StripPrefix(_) | JoinAffix::StripSuffix(_) => line,
    }
}

/// Evaluate `VmOp::CheckSource` against `span`.
pub(super) fn eval_check_source(
    source: SourceBytes<'_>,
    span: ByteSpan,
    data: &SourceCheckData,
) -> Result<LexStepVerdict, WalkError> {
    let bytes = lines::slice_span(source, span)?;
    if local_helpers::source_check_matches(data, bytes) == Flag::Lowered {
        return Ok(LexStepVerdict::Reject);
    }
    Ok(LexStepVerdict::Next)
}

/// Evaluate `VmOp::CheckRegex` against `span`.
pub(super) fn eval_check_regex(
    source: SourceBytes<'_>,
    span: ByteSpan,
    data: &RegexCheckData,
) -> Result<LexStepVerdict, WalkError> {
    let bytes = lines::slice_span(source, span)?;
    if local_helpers::needles_ok(&data.needles, bytes) == Flag::Lowered {
        return Ok(LexStepVerdict::Reject);
    }
    for regex in &data.matches {
        if local_helpers::regex_is_match(regex, bytes) == Flag::Lowered {
            return Ok(LexStepVerdict::Reject);
        }
    }
    for regex in &data.excludes {
        if local_helpers::regex_is_match(regex, bytes) == Flag::Raised {
            return Ok(LexStepVerdict::Reject);
        }
    }
    Ok(LexStepVerdict::Next)
}

impl LexCand {
    /// Source byte span of this candidate.
    #[inline]
    pub(super) const fn span(self) -> ByteSpan {
        match self {
            Self::File { span } => span,
            Self::Token { token, .. } => token.span,
        }
    }

    /// Syntactic kind code (`KindBits(0)` for file root).
    #[inline]
    pub(super) const fn kind(self) -> KindBits {
        match self {
            Self::File { .. } => KindBits(0),
            Self::Token { token, .. } => token.kind,
        }
    }

    /// Zero-based positional index (`0` for file root).
    #[inline]
    pub(super) const fn field_index(self) -> Count {
        match self {
            Self::File { .. } => Count(0),
            Self::Token { fi, .. } => fi,
        }
    }

    /// Convert to a `BoundSlot<LexicalNoNode>` for `slot`.
    #[inline]
    pub(super) const fn into_bound(self, slot: Count) -> BoundSlot<LexicalNoNode> {
        let span = self.span();
        let kind = self.kind();
        let node = match self {
            Self::File { .. } => DirectBoundNode::Leaf,
            Self::Token { token, .. } => DirectBoundNode::Token {
                owner: LexicalNoNode,
                token,
            },
        };
        BoundSlot {
            slot,
            id: NodeIdentity {
                start: span.start,
                end: span.end,
                kind,
            },
            start: span.start,
            end: span.end,
            field_index: self.field_index(),
            node,
            anc_ref: AncKindsRef::None,
        }
    }
}

impl WalkPassScratch {
    /// Assign candidate `cand` into lexical register `reg`, growing `lex_vm.regs` lazily.
    #[inline]
    pub(super) fn lex_set_reg(&mut self, reg: RegId, cand: LexCand) {
        let idx = usize::from(reg.0);
        if idx >= self.lex_vm.regs.len() {
            self.lex_vm.regs.resize(idx + 1, LexReg::Empty);
        }
        if let Some(slot) = self.lex_vm.regs.get_mut(idx) {
            *slot = LexReg::Full(cand);
        }
    }

    /// Read assigned candidate from lexical register `reg`.
    #[inline]
    pub(super) fn lex_reg(&self, reg: RegId) -> Result<LexCand, WalkError> {
        match self.lex_vm.regs.get(usize::from(reg.0)) {
            Some(LexReg::Full(cand)) => Ok(*cand),
            Some(LexReg::Empty) | None => Err(WalkError::Library),
        }
    }

    /// Compute 1-based physical line number of byte offset `off`.
    #[inline]
    pub(super) fn lex_line_of(
        &mut self,
        source: SourceBytes<'_>,
        off: Offset,
    ) -> Result<Count, WalkError> {
        let starts = local_helpers::ensure_line_starts(source, &mut self.line_starts);
        let byte_pos = usize::try_from(off.0).map_err(|_| WalkError::Library)?;
        Ok(Count(starts.partition_point(|&start| start.0 <= byte_pos)))
    }

    /// Evaluate `VmOp::CheckLine` on lexical register `reg`.
    pub(super) fn lex_eval_check_line(
        &mut self,
        source: SourceBytes<'_>,
        reg: RegId,
        line_head: AncScope,
        exact: LineExact,
    ) -> Result<LexStepVerdict, WalkError> {
        let cand = self.lex_reg(reg)?;
        if line_head == AncScope::Track {
            let start_pos = usize::try_from(cand.span().start.0).map_err(|_| WalkError::Library)?;
            let starts = local_helpers::ensure_line_starts(source, &mut self.line_starts);
            let line_idx = starts
                .partition_point(|&start| start.0 <= start_pos)
                .saturating_sub(1);
            let Some(line_start) = starts.get(line_idx) else {
                return Err(WalkError::Library);
            };
            let prefix = source
                .0
                .get(line_start.0..start_pos)
                .ok_or(WalkError::Library)?;
            if !prefix.iter().all(|&byte| byte == b' ' || byte == b'\t') {
                return Ok(LexStepVerdict::Reject);
            }
        }
        if let LineExact::Exact(expected) = exact
            && self.lex_line_of(source, cand.span().start)? != expected
        {
            return Ok(LexStepVerdict::Reject);
        }
        Ok(LexStepVerdict::Next)
    }

    /// Evaluate a two-slot lexical join predicate.
    pub(super) fn lex_eval_join(
        &mut self,
        source: SourceBytes<'_>,
        cand: LexCand,
        test: &CompiledJoinTest,
    ) -> Result<Flag, WalkError> {
        let other_span = match test.other {
            JoinTarget::SelfCand => cand.span(),
            JoinTarget::Slot(slot) => {
                let Some(bound) = self
                    .lex_vm
                    .bindings
                    .iter()
                    .rev()
                    .find(|item| item.slot == slot)
                else {
                    return Ok(Flag::Lowered);
                };
                ByteSpan {
                    start: bound.start,
                    end: bound.end,
                }
            }
        };
        let self_span = cand.span();
        let cmp = match (test.self_prop, test.other_prop) {
            (MatchProperty::Text, MatchProperty::Text) => {
                let lhs = local_helpers::apply_join_affix(
                    &test.self_affix,
                    read_prop_bytes(source, self_span, MatchProperty::Text)?,
                );
                let rhs = local_helpers::apply_join_affix(
                    &test.other_affix,
                    read_prop_bytes(source, other_span, MatchProperty::Text)?,
                );
                local_helpers::apply_ord(test.operator, lhs.0.cmp(rhs.0))
            }
            (MatchProperty::Line, MatchProperty::Line) => {
                let lhs = i64::try_from(self.lex_line_of(source, self_span.start)?.0)
                    .map_err(|_| WalkError::Library)?;
                let rhs = i64::try_from(self.lex_line_of(source, other_span.start)?.0)
                    .map_err(|_| WalkError::Library)?;
                let lhs_adj = apply_line_affix(LineDelta(lhs), &test.self_affix);
                let rhs_adj = apply_line_affix(LineDelta(rhs), &test.other_affix);
                local_helpers::apply_ord(test.operator, lhs_adj.0.cmp(&rhs_adj.0))
            }
            (MatchProperty::Start, MatchProperty::Start) => {
                local_helpers::apply_ord(test.operator, self_span.start.cmp(&other_span.start))
            }
            (MatchProperty::End, MatchProperty::End) => {
                local_helpers::apply_ord(test.operator, self_span.end.cmp(&other_span.end))
            }
            (MatchProperty::Start, MatchProperty::End) => {
                local_helpers::apply_ord(test.operator, self_span.start.cmp(&other_span.end))
            }
            (MatchProperty::End, MatchProperty::Start) => {
                local_helpers::apply_ord(test.operator, self_span.end.cmp(&other_span.start))
            }
            _ => return Err(WalkError::Library),
        };
        Ok(cmp)
    }

    /// Encode UTF-8 lowercased `raw` with a 4-byte little-endian length prefix into `tuple_buf`.
    fn append_utf8_lower(&mut self, raw: SourceBytes<'_>) -> Result<(), WalkError> {
        let Ok(text) = std::str::from_utf8(raw.0) else {
            return Err(WalkError::Library);
        };
        let len_pos = self.lex_vm.tuple_buf.len();
        self.lex_vm
            .tuple_buf
            .extend_from_slice(&0_u32.to_le_bytes());
        let data_start = self.lex_vm.tuple_buf.len();
        let mut utf8_buf = [0_u8; 4];
        text.chars()
            .flat_map(char::to_lowercase)
            .for_each(|lower_ch| {
                self.lex_vm
                    .tuple_buf
                    .extend_from_slice(lower_ch.encode_utf8(&mut utf8_buf).as_bytes());
            });
        let lower_len = u32::try_from(self.lex_vm.tuple_buf.len().saturating_sub(data_start))
            .map_err(|_| WalkError::Library)?;
        if let Some(dst) = self.lex_vm.tuple_buf.get_mut(len_pos..data_start) {
            dst.copy_from_slice(&lower_len.to_le_bytes());
        }
        Ok(())
    }

    /// Evaluate a tuple-set membership check over bound lexical slots with O(1) slot lookup and zero heap fold.
    pub(super) fn lex_eval_tuple_set(
        &mut self,
        source: SourceBytes<'_>,
        check: &VmTupleSetCheck,
    ) -> Result<Flag, WalkError> {
        self.lex_vm.slot_pos.clear();
        if self.lex_vm.slot_pos.capacity() > LEX_SLOT_POS_RETAIN_CAP {
            self.lex_vm.slot_pos.shrink_to(LEX_SLOT_POS_RETAIN_CAP);
        }
        for (idx, item) in self.lex_vm.bindings.iter().enumerate() {
            let slot_idx = item.slot.0;
            if slot_idx >= self.lex_vm.slot_pos.len() {
                self.lex_vm
                    .slot_pos
                    .resize(slot_idx + 1, LexSlotPos::Unbound);
            }
            if let Some(entry) = self.lex_vm.slot_pos.get_mut(slot_idx) {
                *entry = LexSlotPos::Bound(LexStackMark(idx));
            }
        }
        self.lex_vm.tuple_buf.clear();
        if self.lex_vm.tuple_buf.capacity() > LEX_TUPLE_BUF_RETAIN_CAP {
            self.lex_vm.tuple_buf.shrink_to(LEX_TUPLE_BUF_RETAIN_CAP);
        }
        for col in &check.cols {
            let Some(LexSlotPos::Bound(bind_mark)) = self.lex_vm.slot_pos.get(col.slot.0).copied()
            else {
                return Ok(Flag::Lowered);
            };
            let Some(bound) = self.lex_vm.bindings.get(bind_mark.0) else {
                return Ok(Flag::Lowered);
            };
            let span = ByteSpan {
                start: bound.start,
                end: bound.end,
            };
            let raw = read_prop_bytes(source, span, col.property)?;
            let raw_len = u32::try_from(raw.0.len()).map_err(|_| WalkError::Library)?;
            self.lex_vm.tuple_buf.push(0x01_u8);
            if col.lower == Flag::Raised && !raw.0.is_ascii() {
                self.append_utf8_lower(raw)?;
            } else if col.lower == Flag::Raised {
                self.lex_vm
                    .tuple_buf
                    .extend_from_slice(&raw_len.to_le_bytes());
                self.lex_vm
                    .tuple_buf
                    .extend(raw.0.iter().map(u8::to_ascii_lowercase));
            } else {
                self.lex_vm
                    .tuple_buf
                    .extend_from_slice(&raw_len.to_le_bytes());
                self.lex_vm.tuple_buf.extend_from_slice(raw.0);
            }
        }
        let present = check.set.contains(self.lex_vm.tuple_buf.as_slice());
        let ok = if check.negated == Flag::Raised {
            !present
        } else {
            present
        };
        Ok(if ok { Flag::Raised } else { Flag::Lowered })
    }

    /// Advance one top `CaptureGroup` frame; sets `exec_state = Step` when resuming a branch.
    pub(super) fn step_capture_group(&mut self) -> Result<(), WalkError> {
        let Some(LexFrame::CaptureGroup {
            next_pc,
            saved_bindings,
            cand_kind,
            cand_fi,
            slot,
            spans_start,
            spans_end,
            cursor,
        }) = self.lex_vm.frames.last_mut()
        else {
            return Err(WalkError::Library);
        };
        self.lex_vm.bindings.truncate(saved_bindings.0);
        if cursor.0 < spans_end.0 {
            let span = *self
                .lex_vm
                .group_spans
                .get(cursor.0)
                .ok_or(WalkError::Library)?;
            cursor.0 += 1;
            if let SlotTarget::Slot(slot_idx) = *slot {
                self.lex_vm.bindings.push(BoundSlot {
                    slot: slot_idx,
                    id: NodeIdentity {
                        start: span.start,
                        end: span.end,
                        kind: *cand_kind,
                    },
                    start: span.start,
                    end: span.end,
                    field_index: *cand_fi,
                    node: DirectBoundNode::Leaf,
                    anc_ref: AncKindsRef::None,
                });
            }
            self.lex_vm.pc = *next_pc;
            self.lex_vm.exec_state = LexExecState::Step;
            return Ok(());
        }
        self.lex_vm.group_spans.truncate(spans_start.0);
        self.lex_vm
            .frames
            .truncate(self.lex_vm.frames.len().saturating_sub(1));
        Ok(())
    }
}
