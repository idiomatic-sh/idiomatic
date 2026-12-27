//! Out-of-line cold check and sub-span capture handlers kept off `exec_ops`'s hot L1i loop.

use super::super::constants::UNRESOLVED_FI;
use super::super::interface::MatcherServicePort;
use super::super::types::{
    CachedDirectItem, Cand, CandMeta, CollectKeysBase, JoinIdx, MatchFlow, NodeStep, RegIdx,
    SlotLookup, TimeStamp, VmRun,
};
use super::{MatcherSessionService, local, sibling};
use crate::direct_match::concepts::vm_ir::ops::{
    OpCheckData, RegexCheckData, SourceCheckData, VmTupleSetCheck,
};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CapturePattern, CompiledFactTest, LineExact, OpSpellingFilter, SlotTarget,
};
use crate::direct_match::concepts::vm_ir::search::MatchedByteGroup;
use crate::direct_match::schema::internal::{
    AncCountQuery, AncKindsRef, DirectBoundNode, SlotAncCount,
};
use crate::direct_match::schema::{BoundSlot, MatcherTiming, NodeIdentity};
use instrumentation::Instruments as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{FactBytesMatch, NodeOperator};
use ryo_language::{ByteSpan, Count, Flag, NameText, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::MatchProperty;

/// Project span, identity, and field ordinal metadata from a VM register candidate.
#[inline]
const fn cand_meta<N>(cand: Cand<N>) -> CandMeta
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

/// Static ZST column codec for encoding tuple-set columns without runtime case-fold branches.
trait TupleColCodec {
    /// Encode `bytes` into `buf` with length-prefixed framing.
    fn append(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), WalkError>;
}

/// Encode tuple-set column bytes verbatim.
struct ExactTupleCol;

impl TupleColCodec for ExactTupleCol {
    #[inline]
    fn append(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), WalkError> {
        let Ok(len) = u32::try_from(bytes.len()) else {
            return Err(WalkError::Library);
        };
        buf.push(0x01_u8);
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(bytes);
        Ok(())
    }
}

/// Encode tuple-set column bytes in lowercase.
struct LowerTupleCol;

impl LowerTupleCol {
    /// Append the Unicode lowercase expansion of one scalar `ch` (at most 3 chars) to `buf`.
    #[inline]
    fn push_char_lowercase_utf8(ch: char, buf: &mut Vec<u8>) {
        let mut utf8_buf = [0_u8; 4];
        for lc in ch.to_lowercase() {
            buf.extend_from_slice(lc.encode_utf8(&mut utf8_buf).as_bytes());
        }
    }
}

impl TupleColCodec for LowerTupleCol {
    #[inline]
    fn append(buf: &mut Vec<u8>, bytes: &[u8]) -> Result<(), WalkError> {
        if bytes.is_ascii() {
            let Ok(len) = u32::try_from(bytes.len()) else {
                return Err(WalkError::Library);
            };
            buf.push(0x01_u8);
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend(bytes.iter().map(u8::to_ascii_lowercase));
        } else {
            let Ok(text) = std::str::from_utf8(bytes) else {
                return Err(WalkError::Library);
            };
            buf.push(0x01_u8);
            let len_pos = buf.len();
            buf.extend_from_slice(&0_u32.to_le_bytes());
            let start = buf.len();
            for ch in text.chars() {
                Self::push_char_lowercase_utf8(ch, buf);
            }
            let Ok(len) = u32::try_from(buf.len().saturating_sub(start)) else {
                return Err(WalkError::Library);
            };
            if let Some(len_slot) = buf.get_mut(len_pos..start) {
                len_slot.copy_from_slice(&len.to_le_bytes());
            }
        }
        Ok(())
    }
}

/// Read syntax fact `prop` from a previously bound capture node or token.
#[inline]
pub(super) fn read_bound_fact<Owner, T>(
    session: &MatcherSessionService<'_, Owner, T>,
    node: DirectBoundNode<T::Node>,
    prop: SyntaxProperty,
) -> Result<SyntaxValue, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match node {
        DirectBoundNode::Node(ast_node) => session.tree.fact(ast_node, prop),
        DirectBoundNode::Token { owner, token } => session.tree.token_fact(owner, token, prop),
        DirectBoundNode::Leaf => Ok(SyntaxValue::Absent),
    }
}

/// Read syntax fact `prop` from a live VM register candidate.
#[inline]
pub(super) fn read_fact<Owner, T>(
    session: &MatcherSessionService<'_, Owner, T>,
    cand: Cand<T::Node>,
    prop: SyntaxProperty,
) -> Result<SyntaxValue, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match cand {
        Cand::Node { node, .. } => session.tree.fact(node, prop),
        Cand::Token { owner, token, .. } => session.tree.token_fact(owner.node, token, prop),
    }
}

/// Accumulate elapsed local-predicate nanoseconds when timing is active.
#[inline]
pub(super) fn record_local_ns<Owner, T>(
    session: &MatcherSessionService<'_, Owner, T>,
    started: TimeStamp,
    step: &mut NodeStep<'_, T::Node>,
) where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) = (started, &mut step.timing) {
        tm.local_ns += session.instruments.now_ns().saturating_sub(start.0);
    }
}

/// Collect precomputed O(1) `SlotAncCount` entries for active bound slots from the flat `anc_pool`.
pub(super) fn collect_hit_anc_counts<Node>(
    slots: &[BoundSlot<Node>],
    anc_pool: &[SlotAncCount],
) -> Result<Vec<SlotAncCount>, WalkError> {
    let mut out = Vec::new();
    for bound in slots {
        if let AncKindsRef::Range { start, len } = bound.anc_ref {
            let Ok(lo) = usize::try_from(start) else {
                return Err(WalkError::Library);
            };
            let hi = lo.checked_add(usize::from(len)).ok_or(WalkError::Library)?;
            let slice = anc_pool.get(lo..hi).ok_or(WalkError::Library)?;
            out.extend_from_slice(slice);
        }
    }
    Ok(out)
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
fn slot_bound_in_slice<Node>(inner_slots: &[BoundSlot<Node>], slot: Count) -> Flag {
    for bound in inner_slots {
        if bound.slot == slot {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Borrowed execution stage for `checks.rs`.
pub(super) struct ChecksStage<'m, S> {
    /// Borrowed matcher session service.
    pub(super) svc: &'m mut S,
}

impl<Owner, T> ChecksStage<'_, MatcherSessionService<'_, Owner, T>>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    /// Lazily resolve the zero-based field ordinal of `cand` within its enclosing parent.
    #[inline(never)]
    pub(super) fn resolve_field_index(
        &mut self,
        run: &VmRun<'_, '_, T::Node>,
        cand: Cand<T::Node>,
    ) -> Count {
        match cand {
            Cand::Token { fi, .. } => fi,
            Cand::Node { fi, .. } if fi != UNRESOLVED_FI => fi,
            Cand::Node { .. } => {
                let Some(parent) = run
                    .step
                    .extra_ancestors
                    .last()
                    .or_else(|| run.step.base_ancestors.last())
                    .copied()
                else {
                    return Count(0);
                };
                let sidx =
                    super::sibling_items::SiblingItemsStage { svc: self.svc }
                        .ensure_direct_items_for::<sibling::NodesOnlyItems>(run.step, parent.node);
                match sibling::find_owner_item_pos(self.svc, sidx, cand) {
                    sibling::OwnerItemPos::Found { pos, .. } => match self
                        .svc
                        .state
                        .direct_items
                        .slots
                        .get(sidx.0)
                        .and_then(|slot| slot.items.get(pos))
                        .copied()
                    {
                        Some(CachedDirectItem::Node { idx, .. }) => idx,
                        Some(CachedDirectItem::Token { .. }) | None => Count(0),
                    },
                    sibling::OwnerItemPos::Absent => Count(0),
                }
            }
        }
    }

    /// Evaluate a disjunctive list of fact tests on register `reg` (out-of-line cold path).
    #[inline(never)]
    pub(super) fn check_fact_or_cold(
        &self,
        run: &mut VmRun<'_, '_, T::Node>,
        reg: RegIdx,
        tests: &[CompiledFactTest],
    ) -> Result<Flag, WalkError> {
        let started = self.svc.stamp(run.step);
        let cand = self.svc.state.reg(reg)?;
        let mut any = Flag::Lowered;
        for test in tests {
            let val = read_fact(self.svc, cand, test.property)?;
            if local::check_fact_test(&val, test) == Flag::Raised {
                any = Flag::Raised;
                break;
            }
        }
        record_local_ns(self.svc, started, run.step);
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
        let Cand::Node { node, .. } = self.svc.state.reg(reg)? else {
            return Ok(Flag::Lowered);
        };
        let NodeOperator::Present { span: op_span, .. } = self.svc.tree.operator(node) else {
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
        let bytes = local::slice_of(run.step.source, self.svc.state.reg(reg)?.span())?;
        for group in &data.allow {
            if local::word_list_matches(group, bytes.0) == Flag::Lowered {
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
        let Ok(lo) = usize::try_from(self.svc.state.reg(reg)?.span().start.0) else {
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
            let line_start = starts
                .get(line.saturating_sub(1))
                .map_or(0, |offset| offset.0);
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
        let bytes = local::slice_of(run.step.source, self.svc.state.reg(reg)?.span())?;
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
        if let CollectKeysBase::Active(base) = self.svc.state.collect_keys_base
            && let crate::direct_match::concepts::vm_ir::schema::JoinTarget::Slot(other_slot) =
                join_test.other
            && !self
                .svc
                .state
                .slots
                .get(base.0..)
                .is_some_and(|inner| inner.iter().any(|bound| bound.slot == other_slot))
        {
            return Ok(Flag::Raised);
        }
        let cand = self.svc.state.reg(self_reg)?;
        super::local_join::LocalJoinStage { svc: self.svc }.check_join(run, cand, join_test)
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
        let start_usize = self.svc.state.anc_pool.len();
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
                .svc
                .state
                .anc_query_counts
                .get(idx)
                .copied()
                .ok_or(WalkError::Library)?;
            let count = if let Some(owner_kind) = extra_token_owner_kind
                && query.kinds.binary_search(&owner_kind).is_ok()
            {
                base_count.checked_add(1).ok_or(WalkError::Library)?
            } else {
                base_count
            };
            self.svc.state.anc_pool.push(SlotAncCount {
                slot,
                query_idx,
                count,
            });
        }
        let added = self.svc.state.anc_pool.len().saturating_sub(start_usize);
        if self.svc.state.anc_pool.len() > self.svc.state.anc_pool_peak {
            self.svc.state.anc_pool_peak = self.svc.state.anc_pool.len();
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
        let saved = self.svc.state.slots.len();
        let saved_anc = self.svc.state.anc_pool.len();
        let SlotTarget::Slot(slot_id) = slot else {
            let ok = match pattern {
                CapturePattern::Whole => Flag::Raised,
                CapturePattern::Group(regex) => {
                    regex.is_match(local::slice_of(run.step.source, cand.span())?.0)
                }
            };
            if ok == Flag::Lowered {
                return Ok(MatchFlow::Continue);
            }
            return super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, Count(pc.0 + 1));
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
                self.svc.state.slots.push(bound);
                let flow_res =
                    super::dispatch::DispatchStage { svc: self.svc }.exec_ops(run, Count(pc.0 + 1));
                self.svc.state.truncate_slots(saved);
                self.svc.state.unwind_anc_pool(saved_anc);
                flow_res
            }
            CapturePattern::Group(regex) => {
                let meta = cand_meta(cand);
                for matched in
                    regex.primary_captures_iter(local::slice_of(run.step.source, meta.span)?.0)
                {
                    let MatchedByteGroup::Matched {
                        start: group_start,
                        end: group_end,
                        ..
                    } = matched
                    else {
                        continue;
                    };
                    let Ok(start_off) = u32::try_from(group_start) else {
                        return Err(WalkError::Library);
                    };
                    let Ok(end_off) = u32::try_from(group_end) else {
                        return Err(WalkError::Library);
                    };
                    self.svc.state.slots.push(BoundSlot {
                        slot: slot_id,
                        id: meta.id,
                        start: Offset(meta.span.start.0 + start_off),
                        end: Offset(meta.span.start.0 + end_off),
                        field_index: meta.fi,
                        node: DirectBoundNode::Leaf,
                        anc_ref,
                    });
                    let flow_res = super::dispatch::DispatchStage { svc: self.svc }
                        .exec_ops(run, Count(pc.0 + 1));
                    self.svc.state.truncate_slots(saved);
                    if flow_res? == MatchFlow::Stop {
                        self.svc.state.unwind_anc_pool(saved_anc);
                        return Ok(MatchFlow::Stop);
                    }
                }
                self.svc.state.unwind_anc_pool(saved_anc);
                Ok(MatchFlow::Continue)
            }
        }
    }

    /// Append one fact-typed column value into `self.svc.state.tuple_buf`, returning `Flag::Lowered` if absent.
    fn append_tuple_fact_col<C>(
        &mut self,
        bound: BoundSlot<T::Node>,
        prop: SyntaxProperty,
    ) -> Result<Flag, WalkError>
    where
        C: TupleColCodec,
    {
        if let DirectBoundNode::Node(node) = bound.node
            && local::is_borrowed_text_fact(prop) == Flag::Raised
        {
            let mut status: Result<(), WalkError> = Ok(());
            let found = self.svc.tree.with_fact_bytes(node, prop, |bytes| {
                status = C::append(&mut self.svc.state.tuple_buf, bytes);
            })?;
            status?;
            return Ok(match found {
                FactBytesMatch::Found(()) => Flag::Raised,
                FactBytesMatch::Absent => Flag::Lowered,
            });
        }
        let val = read_bound_fact(self.svc, bound.node, prop)?;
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
        C::append(&mut self.svc.state.tuple_buf, bytes)?;
        Ok(Flag::Raised)
    }

    /// Evaluate a multi-column tuple membership check (`VmOp::CheckTupleSet`).
    #[inline]
    pub(super) fn check_tuple_set(
        &mut self,
        run: &mut VmRun<'_, '_, T::Node>,
        check: &VmTupleSetCheck,
    ) -> Result<Flag, WalkError> {
        let started = self.svc.stamp(run.step);
        if let CollectKeysBase::Active(base) = self.svc.state.collect_keys_base {
            let Some(inner) = self.svc.state.slots.get(base.0..) else {
                return Err(WalkError::Library);
            };
            for col in &check.cols {
                if slot_bound_in_slice(inner, col.slot) == Flag::Lowered {
                    return Ok(Flag::Raised);
                }
            }
        }
        self.svc.state.clear_tuple_buf();
        let mut defined = Flag::Raised;
        for col in &check.cols {
            let SlotLookup::Found(bound) = self.svc.state.find_latest_slot(col.slot) else {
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
                        LowerTupleCol::append(&mut self.svc.state.tuple_buf, bytes.0)?;
                    } else {
                        ExactTupleCol::append(&mut self.svc.state.tuple_buf, bytes.0)?;
                    }
                }
                MatchProperty::Fact(prop) => {
                    let ok = if col.lower == Flag::Raised {
                        self.append_tuple_fact_col::<LowerTupleCol>(bound, prop)?
                    } else {
                        self.append_tuple_fact_col::<ExactTupleCol>(bound, prop)?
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
            let present = check.set.contains(self.svc.state.tuple_buf.as_slice());
            let want = check.negated == Flag::Lowered;
            if present == want {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        };
        if let (TimeStamp::Recorded(start), MatcherTiming::Active(tm)) =
            (started, &mut run.step.timing)
        {
            tm.local_ns += self.svc.instruments.now_ns().saturating_sub(start.0);
        }
        Ok(ok)
    }
}
