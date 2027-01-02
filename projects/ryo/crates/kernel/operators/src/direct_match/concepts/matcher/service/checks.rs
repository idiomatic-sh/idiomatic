//! Out-of-line cold check and sub-span capture handlers kept off `exec_ops`'s hot L1i loop.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::schema::{
    BoundSlotLookup, CandMeta, CollectKeysBase, JoinIdx, LiteralWordSet, MatchFlow, RegIdx,
    TupleKeyBuf,
};
use super::super::types::{CachedDirectItem, Cand, NodeStep, VmRun};
use super::{MatcherSessionService, OwnerItemPos, local};
use crate::direct_match::concepts::program_ir::schema::{
    AncCountQuery, AncKindsRef, BorrowedTextFact, DirectBoundNode, SlotAncCount,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactTest, JoinTarget, LineExact, OpSpellingFilter,
    SlotTarget, SourceBytes,
};
use crate::direct_match::concepts::vm_ops::schema::{
    DirectItemsGranularity, OpCheckData, RegexCheckData, SourceCheckData, VmTupleSetCheck,
};
use crate::direct_match::schema::{BoundSlot, NodeIdentity};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, SyntaxFactBytesView};
use ryo_language::{ByteSpan, Count, Flag, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::MatchProperty;
use std::str;

/// Project span, identity, and field ordinal metadata from a VM register candidate.
#[inline]
pub(super) const fn cand_meta<N>(cand: Cand<N>) -> CandMeta
where
    N: Copy,
{
    match cand {
        Cand::Node { facts, fi, .. } => CandMeta {
            span: facts.span,
            id: NodeIdentity {
                start: facts.span.start,
                end: facts.span.end,
                kind: facts.kind,
            },
            fi,
        },
        Cand::Token { token, fi, .. } => CandMeta {
            span: token.span,
            id: NodeIdentity {
                start: token.span.start,
                end: token.span.end,
                kind: token.kind,
            },
            fi,
        },
    }
}

/// Encode verbatim tuple-set column bytes into `buf`.
#[inline]
pub(super) fn append_tuple_col_exact(
    buf: &mut TupleKeyBuf,
    bytes: SourceBytes<'_>,
) -> Result<(), WalkError> {
    let Ok(len) = u32::try_from(bytes.0.len()) else {
        return Err(WalkError::Library);
    };
    buf.0.push(0x01_u8);
    buf.0.extend_from_slice(&len.to_le_bytes());
    buf.0.extend_from_slice(bytes.0);
    Ok(())
}

/// Encode lowercase tuple-set column bytes into `buf`.
#[inline]
pub(super) fn append_tuple_col_lower(
    buf: &mut TupleKeyBuf,
    bytes: SourceBytes<'_>,
) -> Result<(), WalkError> {
    if bytes.0.is_ascii() {
        let Ok(len) = u32::try_from(bytes.0.len()) else {
            return Err(WalkError::Library);
        };
        buf.0.push(0x01_u8);
        buf.0.extend_from_slice(&len.to_le_bytes());
        buf.0.extend(bytes.0.iter().map(u8::to_ascii_lowercase));
    } else {
        let Ok(text) = str::from_utf8(bytes.0) else {
            return Err(WalkError::Library);
        };
        buf.0.push(0x01_u8);
        let len_pos = buf.0.len();
        buf.0.extend_from_slice(&0_u32.to_le_bytes());
        let start = buf.0.len();
        let mut utf8_buf = [0_u8; 4];
        for lc in text.chars().flat_map(char::to_lowercase) {
            buf.0
                .extend_from_slice(lc.encode_utf8(&mut utf8_buf).as_bytes());
        }
        let Ok(len) = u32::try_from(buf.0.len().saturating_sub(start)) else {
            return Err(WalkError::Library);
        };
        if let Some(len_slot) = buf.0.get_mut(len_pos..start) {
            len_slot.copy_from_slice(&len.to_le_bytes());
        }
    }
    Ok(())
}

/// Return `Flag::Raised` when `queries` contains at least one `ancestor_count` query for `slot`.
#[inline]
pub(super) fn slot_needs_anc_count(queries: &[AncCountQuery], slot: Count) -> Flag {
    if queries.iter().any(|query| query.slot == slot) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return `Flag::Raised` when `slot` is bound inside `inner_slots`.
#[inline]
pub(super) fn slot_bound_in_slice<Node>(inner_slots: &[BoundSlot<Node>], slot: Count) -> Flag {
    for bound in inner_slots {
        if bound.slot == slot {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

impl<Owner, T> MatcherSessionService<'_, Owner, T>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Read syntax fact `prop` from a previously bound capture node or token.
    #[inline]
    pub(super) fn read_bound_fact(
        &self,
        node: DirectBoundNode<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match node {
            DirectBoundNode::Node(ast_node) => self.tree.fact(ast_node, prop),
            DirectBoundNode::Token { owner, token } => self.tree.token_fact(owner, token, prop),
            DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
        }
    }

    /// Read syntax fact `prop` from a live VM register candidate.
    #[inline]
    pub(super) fn read_fact(
        &self,
        cand: Cand<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        match cand {
            Cand::Node { node, .. } => self.tree.fact(node, prop),
            Cand::Token { owner, token, .. } => self.tree.token_fact(owner.node, token, prop),
        }
    }

    /// A borrowed fact reads the provider node alone. Missing values fail every comparison.
    #[inline]
    pub(super) fn test_borrowed(
        &self,
        node: T::Node,
        test: &CompiledFactTest,
    ) -> Result<Flag, WalkError> {
        let fact = self.tree.fact_bytes(node, test.property)?;
        Ok(match SyntaxFactBytesView::from(&fact) {
            SyntaxFactBytesView::Bytes(slice) => {
                local::check_fact_test_bytes(SourceBytes(slice.into()), test)
            }
            SyntaxFactBytesView::Absent => Flag::Lowered,
        })
    }

    /// Lazily resolve the zero-based field ordinal of `cand` within its enclosing parent.
    #[inline(never)]
    pub(super) fn resolve_field_index(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
    ) -> Result<Count, WalkError> {
        let parent = match cand {
            Cand::Token { fi, .. } | Cand::Node { fi, .. } if fi != UNRESOLVED_FI => return Ok(fi),
            Cand::Token { owner, pos, .. } => {
                let location = self.token_location(run, owner.node, pos)?;
                return Ok(location.ordinal);
            }
            Cand::Node { .. } => {
                let Some(parent) = run
                    .step
                    .extra_ancestors
                    .last()
                    .or_else(|| run.step.base_ancestors.last())
                else {
                    return Ok(Count(0));
                };
                parent.node
            }
        };
        let sidx =
            self.ensure_direct_items_exact(run.step, parent, DirectItemsGranularity::NodesOnly);
        let OwnerItemPos::Found { pos, .. } = self.find_owner_item_pos(sidx, cand) else {
            return Ok(Count(0));
        };
        Ok(
            match self
                .state
                .direct_items
                .slots
                .get(sidx.0)
                .and_then(|slot| slot.active.items.get(pos.0))
                .copied()
            {
                Some(CachedDirectItem::Node { idx, .. } | CachedDirectItem::Token { idx, .. }) => {
                    idx
                }
                None => Count(0),
            },
        )
    }

    /// Evaluate a disjunctive list of fact tests on register `reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_fact_or_cold(
        &self,
        reg: RegIdx,
        tests: &[CompiledFactTest],
    ) -> Result<Flag, WalkError> {
        let cand = self.state.reg(reg)?;
        let mut any = Flag::Lowered;
        for test in tests {
            let matched = if let Cand::Node { node, .. } = cand
                && BorrowedTextFact::from(test.property).0 == Flag::Raised
            {
                self.test_borrowed(node, test)?
            } else {
                let val = self.read_fact(cand, test.property)?;
                local::check_fact_test(&val, test)
            };
            if matched == Flag::Raised {
                any = Flag::Raised;
                break;
            }
        }
        Ok(any)
    }

    /// Check operator spelling constraints on register `reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_op_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        data: &OpCheckData,
    ) -> Result<Flag, WalkError> {
        if matches!(data.allow, OpSpellingFilter::Impossible) {
            return Ok(Flag::Lowered);
        }
        let Cand::Node { node, .. } = self.state.reg(reg)? else {
            return Ok(Flag::Lowered);
        };
        let NodeOperator::Present { span: op_span, .. } = self.tree.operator(node) else {
            return Ok(Flag::Lowered);
        };
        let bytes = local::slice_of(run.step.source, op_span)?;
        if let OpSpellingFilter::OneOf(allowed) = &data.allow
            && !allowed.iter().any(|entry| entry.as_ref() == bytes.0)
        {
            return Ok(Flag::Lowered);
        }
        if data.exclude.iter().any(|entry| entry.as_ref() == bytes.0) {
            Ok(Flag::Lowered)
        } else {
            Ok(Flag::Raised)
        }
    }

    /// Check exact source-text allow/exclude sets on register `reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_source_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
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

    /// Check exact 1-based line number and leading-whitespace line-head constraints on `reg`.
    #[inline(never)]
    pub(super) fn check_line_cold(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        line_head: AncScope,
        exact: LineExact,
    ) -> Result<Flag, WalkError> {
        let Ok(lo) = usize::try_from(self.state.reg(reg)?.span().start.0) else {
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

    /// Check pre-filter needles and regex match/exclude predicates on `reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_regex_cold(
        &self,
        run: &VmRun<'_, '_, T::Node>,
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

    /// Evaluate pushed two-slot join `join_idx` on `self_reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_join_cold(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        self_reg: RegIdx,
        join_idx: JoinIdx,
    ) -> Result<Flag, WalkError> {
        let join_test = run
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
        let mut cand = self.state.reg(self_reg)?;
        if (join_test.self_prop == MatchProperty::FieldIndex
            || (matches!(join_test.other, JoinTarget::SelfCand)
                && join_test.other_prop == MatchProperty::FieldIndex))
            && let Cand::Token {
                fi: UNRESOLVED_FI, ..
            } = cand
        {
            let ordinal = self.resolve_field_index(run, cand)?;
            if let Cand::Token { fi, .. } = &mut cand {
                *fi = ordinal;
            }
        }
        self.check_join(run, cand, join_test)
    }

    /// Record O(1) precomputed `ancestor_count` results for `slot` into the flat `anc_pool`.
    #[inline(never)]
    pub(super) fn capture_anc_kinds(
        &mut self,
        step: &NodeStep<'_, T::Node>,
        cand: Cand<T::Node>,
        slot: Count,
        queries: &[AncCountQuery],
    ) -> Result<AncKindsRef, WalkError> {
        let start_usize = self.state.anc_pool.len();
        let Ok(start) = u32::try_from(start_usize) else {
            return Err(WalkError::Library);
        };
        let extra_token_owner_kind = if let Cand::Token { owner, .. } = cand {
            let last_node = step
                .extra_ancestors
                .last()
                .or_else(|| step.base_ancestors.last())
                .map(|frame| frame.node);
            if last_node == Some(owner.node) {
                None
            } else {
                Some(owner.kind)
            }
        } else {
            None
        };
        for (idx, query) in queries.iter().enumerate() {
            if query.slot != slot {
                continue;
            }
            let Ok(query_idx) = u16::try_from(idx) else {
                return Err(WalkError::Library);
            };
            let base_count = self
                .state
                .anc_query_counts
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?
                .0;
            let count = if let Some(owner_kind) = extra_token_owner_kind
                && query.kinds.binary_search(&owner_kind).is_ok()
            {
                base_count.checked_add(1).ok_or(WalkError::Library)?
            } else {
                base_count
            };
            self.state.anc_pool.push(SlotAncCount {
                slot,
                query_idx,
                count,
            });
        }
        let added = self.state.anc_pool.len().saturating_sub(start_usize);
        if self.state.anc_pool.len() > self.state.anc_pool_peak.0 {
            self.state.anc_pool_peak = Count(self.state.anc_pool.len());
        }
        if added == 0 {
            return Ok(AncKindsRef::None);
        }
        let Ok(len) = u16::try_from(added) else {
            return Err(WalkError::Library);
        };
        Ok(AncKindsRef::Range { start, len })
    }

    /// Execute `VmOp::CapturePattern` for whole-span or regex capture-group bindings.
    pub(super) fn exec_capture(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        pc: Count,
        cand: Cand<T::Node>,
        slot: SlotTarget,
        pattern: &CapturePattern,
    ) -> Result<MatchFlow, WalkError> {
        let saved = self.state.slots.len();
        let saved_anc = Count(self.state.anc_pool.len());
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
            return self.exec_ops(run, Count(pc.0 + 1));
        };
        let anc_ref = if !run.anc_count_queries.is_empty()
            && slot_needs_anc_count(run.anc_count_queries, slot_id) == Flag::Raised
        {
            self.capture_anc_kinds(run.step, cand, slot_id, run.anc_count_queries)?
        } else {
            AncKindsRef::None
        };
        match pattern {
            CapturePattern::Whole => {
                let mut bound = local::make_bound_slot(slot_id, cand);
                bound.anc_ref = anc_ref;
                self.state.slots.push(bound);
                let flow_res = self.exec_ops(run, Count(pc.0 + 1));
                self.state.truncate_slots(saved);
                self.state.unwind_anc_pool(saved_anc);
                flow_res
            }
            CapturePattern::Group(regex) => {
                let mut meta = cand_meta(cand);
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
                    if meta.fi == UNRESOLVED_FI && run.indexed_slots.binary_search(&slot_id).is_ok()
                    {
                        meta.fi = self.resolve_field_index(run, cand)?;
                    }
                    self.state.slots.push(BoundSlot {
                        slot: slot_id,
                        id: meta.id,
                        start: Offset(meta.span.start.0 + start_off),
                        end: Offset(meta.span.start.0 + end_off),
                        field_index: meta.fi,
                        node: DirectBoundNode::Leaf,
                        anc_ref,
                    });
                    let flow_res = self.exec_ops(run, Count(pc.0 + 1));
                    self.state.truncate_slots(saved);
                    if flow_res? == MatchFlow::Stop {
                        self.state.unwind_anc_pool(saved_anc);
                        return Ok(MatchFlow::Stop);
                    }
                }
                self.state.unwind_anc_pool(saved_anc);
                Ok(MatchFlow::Continue)
            }
        }
    }

    /// Append one verbatim fact-typed column value into `self.state.tuple_buf`.
    fn append_tuple_fact_col_exact(
        &mut self,
        bound: BoundSlot<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError> {
        if let DirectBoundNode::Node(node) = bound.node
            && BorrowedTextFact::from(prop).0 == Flag::Raised
        {
            let fact = self.tree.fact_bytes(node, prop)?;
            return match SyntaxFactBytesView::from(&fact) {
                SyntaxFactBytesView::Bytes(slice) => {
                    append_tuple_col_exact(&mut self.state.tuple_buf, SourceBytes(slice.into()))?;
                    Ok(Flag::Raised)
                }
                SyntaxFactBytesView::Absent => Ok(Flag::Lowered),
            };
        }
        let val = self.read_bound_fact(bound.node, prop)?;
        let bytes_opt = match &val {
            SyntaxValue::Text(text) => Some(text.as_bytes()),
            SyntaxValue::BindingState(state) => Some(NameText::from(*state).0.as_bytes()),
            SyntaxValue::BindingAccess(access) => Some(NameText::from(*access).0.as_bytes()),
            SyntaxValue::PatternStatus(status) => Some(NameText::from(*status).0.as_bytes()),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => None,
        };
        let Some(bytes) = bytes_opt else {
            return Ok(Flag::Lowered);
        };
        append_tuple_col_exact(&mut self.state.tuple_buf, SourceBytes(bytes))?;
        Ok(Flag::Raised)
    }

    /// Append one lowercased fact-typed column value into `self.state.tuple_buf`.
    fn append_tuple_fact_col_lower(
        &mut self,
        bound: BoundSlot<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError> {
        if let DirectBoundNode::Node(node) = bound.node
            && BorrowedTextFact::from(prop).0 == Flag::Raised
        {
            let fact = self.tree.fact_bytes(node, prop)?;
            return match SyntaxFactBytesView::from(&fact) {
                SyntaxFactBytesView::Bytes(slice) => {
                    append_tuple_col_lower(&mut self.state.tuple_buf, SourceBytes(slice.into()))?;
                    Ok(Flag::Raised)
                }
                SyntaxFactBytesView::Absent => Ok(Flag::Lowered),
            };
        }
        let val = self.read_bound_fact(bound.node, prop)?;
        let bytes_opt = match &val {
            SyntaxValue::Text(text) => Some(text.as_bytes()),
            SyntaxValue::BindingState(state) => Some(NameText::from(*state).0.as_bytes()),
            SyntaxValue::BindingAccess(access) => Some(NameText::from(*access).0.as_bytes()),
            SyntaxValue::PatternStatus(status) => Some(NameText::from(*status).0.as_bytes()),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => None,
        };
        let Some(bytes) = bytes_opt else {
            return Ok(Flag::Lowered);
        };
        append_tuple_col_lower(&mut self.state.tuple_buf, SourceBytes(bytes))?;
        Ok(Flag::Raised)
    }

    /// Evaluate a multi-column tuple membership check (`VmOp::CheckTupleSet`).
    #[inline]
    pub(super) fn check_tuple_set(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        check: &VmTupleSetCheck,
    ) -> Result<Flag, WalkError> {
        if let CollectKeysBase::Active(base) = self.state.collect_keys_base {
            let Some(inner) = self.state.slots.as_slice().get(base.0..) else {
                return Err(WalkError::Library);
            };
            for col in &check.cols {
                if slot_bound_in_slice(inner, col.slot) == Flag::Lowered {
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
                        append_tuple_col_lower(&mut self.state.tuple_buf, bytes)?;
                    } else {
                        append_tuple_col_exact(&mut self.state.tuple_buf, bytes)?;
                    }
                }
                MatchProperty::Fact(prop) => {
                    let ok = if col.lower == Flag::Raised {
                        self.append_tuple_fact_col_lower(bound, prop)?
                    } else {
                        self.append_tuple_fact_col_exact(bound, prop)?
                    };
                    if ok == Flag::Lowered {
                        defined = Flag::Lowered;
                        break;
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
        let ok = if defined == Flag::Lowered {
            Flag::Lowered
        } else {
            let present = check.set.contains(self.state.tuple_buf.0.as_slice());
            let want = check.negated == Flag::Lowered;
            if present == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        };
        Ok(ok)
    }
}
