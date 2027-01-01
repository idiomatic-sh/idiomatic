//! Field-edge pre-strip hint extractors (`through_fields`, `multi_fields`, `absent_field`) and iterative trie worklist scheduler.

use super::super::types::RawClauseIds;
use super::ir_builders;
use super::{classify, trie_select};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, ThroughFieldKinds,
};
use crate::direct_match::concepts::compiler_trie::constants::{
    ENTRY_BUF_RETAIN_CAP, NO_USED_FIELD, SCRATCH_RETAIN_CAP, WILDCARD_KIND_THRESHOLD,
};
use crate::direct_match::concepts::compiler_trie::schema::{
    BuildStep, Entry, FieldSplitPlan, FirstByteSplitPlan, KindBucketsPlan, KindLutSplitPlan,
    PendingAnyKind, PendingFieldSplit, PendingSplit, PendingTextSlot, PendingThroughSlot,
    SplitBranch, TextSplitPlan, ThroughKindCollector, TrieWorklist,
};
use crate::direct_match::concepts::compiler_trie::types::{
    EdgeSlotOwner, EntrySpan, FieldChildCtxs, OwnedBuildCtx, PendingKindSlot, ResultSlot,
    SmallListLen, TrailSlot, TrieDepth, TrieMask, UsedByteList, UsedFieldIdx, UsedFieldNode,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::vm_ir::schema::{JoinTarget, KeyOrderGuard, TRIE_EMPTY, TrieId};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Count, FieldCode, Flag};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
};
use ryo_relations::description::types::BindingTargetSource;

/// Reports whether `shape` has a bare absent-field guard for `field`.
pub(super) fn has_absent_field_guard(shape: &CompiledShape, field: FieldCode) -> Flag {
    for edge in &shape.edges {
        if matches!(edge.seal, Seal::Absent | Seal::Count(Count(0)))
            && edge.navigation == Navigation::Field(field)
            && matches!(edge.through, EdgePath::Direct)
            && edge.target.element == MatchElement::Node
            && edge.target.kinds.is_empty()
            && classify::shape_has_no_local_tests(&edge.target) == Flag::Raised
            && edge.target.edges.is_empty()
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Populates `collector` from `edge`'s target kinds and `through` wrappers, returning `Flag::Raised` if narrow and valid.
pub(super) fn collect_through_edge_kinds(
    collector: &mut ThroughKindCollector,
    edge: &CompiledEdge,
    max_kind: Count,
) -> Flag {
    collector.allowed.clear();
    if collector.allowed.capacity() > WILDCARD_KIND_THRESHOLD {
        collector.allowed.shrink_to(WILDCARD_KIND_THRESHOLD);
    }
    collector.seen_set.clear();
    if collector.seen_set.capacity() > WILDCARD_KIND_THRESHOLD {
        collector.seen_set.shrink_to(WILDCARD_KIND_THRESHOLD);
    }
    collector.allowed.extend_from_slice(&edge.target.kinds);
    collector.seen_set.extend(edge.target.kinds.iter().copied());
    match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => return Flag::Lowered,
        EdgePath::Through(wrapper) => {
            if usize::from(u16::from(wrapper.kind)) >= max_kind.0 {
                return Flag::Lowered;
            }
            if collector.seen_set.insert(wrapper.kind) {
                collector.allowed.push(wrapper.kind);
            }
        }
        EdgePath::ThroughAny(branches) => {
            for branch in branches {
                if usize::from(u16::from(branch.kind)) >= max_kind.0 {
                    return Flag::Lowered;
                }
                if collector.seen_set.insert(branch.kind) {
                    collector.allowed.push(branch.kind);
                }
            }
        }
    }
    if !collector.allowed.is_empty() && collector.allowed.len() < WILDCARD_KIND_THRESHOLD {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Extracts the allowed immediate child kinds for a through-wrapped positive field edge.
pub(super) fn through_field_allowed_kinds(
    shape: &CompiledShape,
    field: FieldCode,
    max_kind: Count,
    node_kinds: KindMask,
) -> ThroughFieldKinds {
    let mut saw_any = Flag::Lowered;
    let mut collector = ThroughKindCollector {
        allowed: Vec::with_capacity(WILDCARD_KIND_THRESHOLD),
        seen_set: FxHashSet::with_hasher(FxBuildHasher),
    };
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || edge.navigation != Navigation::Field(field)
            || matches!(edge.through, EdgePath::Direct)
            || trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Lowered
        {
            continue;
        }
        saw_any = Flag::Raised;
        if trie_select::is_narrow_kind_set(&edge.target, max_kind) == Flag::Lowered {
            continue;
        }
        if collect_through_edge_kinds(&mut collector, edge, max_kind) == Flag::Raised {
            return ThroughFieldKinds::Narrow(collector.allowed);
        }
    }
    if saw_any == Flag::Raised {
        ThroughFieldKinds::Any
    } else {
        ThroughFieldKinds::Absent
    }
}

/// Returns the concrete capture slot bound directly by `shape`, or `Count(usize::MAX)` if local.
const fn shape_capture_slot(shape: &CompiledShape) -> Count {
    match shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot,
        CaptureMode::Local => Count(usize::MAX),
    }
}

/// Reports whether two `KindMask` bitsets share no raised bits in O(1) time.
pub(super) fn kind_masks_disjoint(lhs: KindMask, rhs: KindMask) -> Flag {
    let lhs_words = lhs.as_ref();
    let rhs_words = rhs.as_ref();
    let overlap = (lhs_words[0] & rhs_words[0])
        | (lhs_words[1] & rhs_words[1])
        | (lhs_words[2] & rhs_words[2])
        | (lhs_words[3] & rhs_words[3])
        | (lhs_words[4] & rhs_words[4])
        | (lhs_words[5] & rhs_words[5])
        | (lhs_words[6] & rhs_words[6])
        | (lhs_words[7] & rhs_words[7])
        | (lhs_words[8] & rhs_words[8])
        | (lhs_words[9] & rhs_words[9])
        | (lhs_words[10] & rhs_words[10])
        | (lhs_words[11] & rhs_words[11])
        | (lhs_words[12] & rhs_words[12])
        | (lhs_words[13] & rhs_words[13])
        | (lhs_words[14] & rhs_words[14])
        | (lhs_words[15] & rhs_words[15]);
    if overlap == 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `lhs` is bitwise disjoint from any mask in `others`.
fn has_disjoint_mask_with(lhs: KindMask, others: &[KindMask]) -> Flag {
    for &rhs in others {
        if kind_masks_disjoint(lhs, rhs) == Flag::Raised {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Reports whether a direct positive field edge requires a distinct second child by itself.
fn edge_alone_requires_multi(edge: &CompiledEdge) -> Flag {
    let root_keyed_order = edge.order_guard == KeyOrderGuard::AfterOwnerStart
        && matches!(
            edge.key,
            EdgeKey::Equal { sibling, .. }
                if match edge.target.capture {
                    CaptureMode::Project => sibling == Count(0),
                    CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling == slot,
                    CaptureMode::Local => false,
                }
        );
    if matches!(edge.seal, Seal::Count(Count(count)) if count >= 2)
        || matches!(edge.seal, Seal::MoreThan(Count(count)) if count >= 1)
        || root_keyed_order
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether any pair of direct edges on `field` proves two distinct children exist.
fn direct_edges_require_multi(direct_edges: &[&CompiledEdge]) -> Flag {
    let mut slot_owner: FxHashMap<Count, EdgeSlotOwner> = FxHashMap::with_hasher(FxBuildHasher);
    for (idx, edge) in direct_edges.iter().enumerate() {
        let slot = shape_capture_slot(&edge.target);
        if slot.0 != usize::MAX {
            if let Some(owner) = slot_owner.get_mut(&slot) {
                *owner = EdgeSlotOwner::Multiple;
            } else {
                slot_owner.extend([(slot, EdgeSlotOwner::Single(Count(idx)))]);
            }
        }
    }
    let kind_masks: Vec<KindMask> = direct_edges
        .iter()
        .filter(|edge| !edge.target.kinds.is_empty())
        .map(|edge| edge.target.kinds.iter().copied().collect())
        .collect();
    for (idx, &lhs) in kind_masks.iter().enumerate() {
        if let Some(rest) = kind_masks.get(idx + 1..)
            && has_disjoint_mask_with(lhs, rest) == Flag::Raised
        {
            return Flag::Raised;
        }
    }
    let ordered_apart = direct_edges
        .iter()
        .enumerate()
        .flat_map(|(edge_idx, edge)| edge.target.join_tests.iter().map(move |jt| (edge_idx, jt)))
        .any(|(edge_idx, jt)| {
            if jt.other_prop != MatchProperty::Start
                || jt.self_prop != MatchProperty::Start
                || !matches!(
                    jt.operator,
                    Comparison::Less | Comparison::Greater | Comparison::Unequal
                )
            {
                return false;
            }
            let JoinTarget::Slot(slot) = jt.other else {
                return false;
            };
            match slot_owner.get(&slot) {
                Some(EdgeSlotOwner::Multiple) => true,
                Some(EdgeSlotOwner::Single(owner_idx)) => owner_idx.0 != edge_idx,
                None => false,
            }
        });
    if ordered_apart {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Reports whether `shape` requires at least two distinct children in `field`.
pub(super) fn requires_multi_field(
    shape: &CompiledShape,
    field: FieldCode,
    node_kinds: KindMask,
) -> Flag {
    let mut direct_edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        if classify::pos_seal(edge.seal) != Flag::Raised
            || edge.navigation != Navigation::Field(field)
        {
            continue;
        }
        if matches!(edge.through, EdgePath::Direct)
            && trie_select::is_node_only_target(&edge.target, node_kinds) == Flag::Raised
        {
            if edge_alone_requires_multi(edge) == Flag::Raised {
                return Flag::Raised;
            }
            direct_edges.push(edge);
        }
    }
    if direct_edges
        .iter()
        .flat_map(|edge| edge.target.field_index_tests.iter())
        .any(|ft| {
            matches!(
                (ft.operator, ft.expected.0),
                (Comparison::Equal | Comparison::AtLeast, idx) if idx >= 1
            ) || matches!(ft.operator, Comparison::Greater)
        })
    {
        return Flag::Raised;
    }
    if direct_edges.len() >= 2 {
        return direct_edges_require_multi(&direct_edges);
    }
    Flag::Lowered
}

/// Populate `work`'s reusable `used_fields_scratch` and `root_used_fields_scratch` from `ctx`.
pub(super) fn prepare_used_fields(work: &mut TrieWorklist<'_>, ctx: OwnedBuildCtx) {
    work.used_fields_scratch.clear();
    if work.used_fields_scratch.capacity() > SCRATCH_RETAIN_CAP {
        work.used_fields_scratch.shrink_to(SCRATCH_RETAIN_CAP);
    }
    let mut head = ctx.used_fields_head;
    while head != NO_USED_FIELD {
        let Ok(idx) = usize::try_from(head.0) else {
            break;
        };
        let Some(&node) = work.used_field_nodes.get(idx) else {
            break;
        };
        work.used_fields_scratch.push(node.field);
        head = node.parent;
    }
    work.root_used_fields_scratch.clear();
    if work.root_used_fields_scratch.capacity() > SCRATCH_RETAIN_CAP {
        work.root_used_fields_scratch.shrink_to(SCRATCH_RETAIN_CAP);
    }
    let mut root_head = ctx.root_used_fields_head;
    while root_head != NO_USED_FIELD {
        let Ok(idx) = usize::try_from(root_head.0) else {
            break;
        };
        let Some(&node) = work.used_field_nodes.get(idx) else {
            break;
        };
        work.root_used_fields_scratch.push(node.field);
        root_head = node.parent;
    }
}

/// Write one resolved `TrieId` into `results`.
pub(super) fn write_result(results: &mut [TrieId], dest: ResultSlot, id: TrieId) {
    if let Some(slot) = results.get_mut(dest.0) {
        *slot = id;
    }
}

/// Reclaim temporary entry slices appended above `mark`.
pub(super) fn truncate_entry_buf(work: &mut TrieWorklist<'_>, mark: Count) {
    work.entry_buf.truncate(mark.0);
    if work.entry_buf.capacity() > ENTRY_BUF_RETAIN_CAP && mark.0 <= ENTRY_BUF_RETAIN_CAP {
        work.entry_buf.shrink_to(ENTRY_BUF_RETAIN_CAP);
    }
}

/// Allocate one child result slot in `work.results`.
pub(super) fn alloc_result_slot(work: &mut TrieWorklist<'_>) -> ResultSlot {
    let slot = ResultSlot(work.results.len());
    work.results.push(TRIE_EMPTY);
    slot
}

/// Append `entries` to `work.entry_buf` and schedule an `Expand` step writing to `dest`.
pub(super) fn push_expand_vec<'a>(
    work: &mut TrieWorklist<'a>,
    entries: Vec<Entry<'a>>,
    ctx: OwnedBuildCtx,
    dest: ResultSlot,
) {
    let start = work.entry_buf.len();
    let len = entries.len();
    work.entry_buf.extend(entries);
    work.steps.push(BuildStep::Expand {
        entries: EntrySpan {
            start: Count(start),
            len: Count(len),
        },
        ctx,
        dest,
    });
}

/// Schedule a `KindLutSplitPlan` onto `work`.
pub(super) fn schedule_kind_lut<'a>(
    plan: KindLutSplitPlan<'a>,
    dest: ResultSlot,
    work: &mut TrieWorklist<'a>,
) {
    let mark = Count(work.entry_buf.len());
    let branch_clauses = trie_select::live_set(&plan.buckets.entries_flat);
    let base = work.entry_buf.len();
    work.entry_buf.extend(plan.buckets.entries_flat);
    let wild_slot = alloc_result_slot(work);
    let mut slots = Vec::with_capacity(plan.buckets.groups.len());
    let mut expands = Vec::with_capacity(plan.buckets.groups.len());
    for group in plan.buckets.groups {
        let slot = alloc_result_slot(work);
        slots.push(PendingKindSlot {
            key: group.key,
            slot,
        });
        expands.push((
            EntrySpan {
                start: Count(base + group.span.start.0),
                len: group.span.len,
            },
            slot,
        ));
    }
    work.steps.push(BuildStep::TruncateEntries { mark });
    work.steps.push(BuildStep::Assemble {
        pending: PendingSplit::KindLut {
            op: plan.op,
            live: plan.live,
            slots,
            branch_clauses,
            wild_slot,
        },
        dest,
    });
    push_expand_vec(work, plan.wildcard, plan.wild_ctx, wild_slot);
    for (span, slot) in expands.into_iter().rev() {
        work.steps.push(BuildStep::Expand {
            entries: span,
            ctx: plan.branch_ctx,
            dest: slot,
        });
    }
}

/// Schedule a `TextSplitPlan` onto `work`.
pub(super) fn schedule_text_split<'a>(
    plan: TextSplitPlan<'a>,
    dest: ResultSlot,
    binding_target_source: BindingTargetSource,
    work: &mut TrieWorklist<'a>,
) {
    let mark = Count(work.entry_buf.len());
    let base = work.entry_buf.len();
    work.entry_buf.extend(plan.entries_flat);
    let wild_slot = alloc_result_slot(work);
    let mut slots = Vec::with_capacity(plan.groups.len());
    let mut expands = Vec::with_capacity(plan.groups.len());
    for group in plan.groups {
        let slot = alloc_result_slot(work);
        slots.push(PendingTextSlot {
            word: ByteBox(Box::<[u8]>::from(group.word.0)),
            slot,
        });
        expands.push((
            EntrySpan {
                start: Count(base + group.span.start.0),
                len: group.span.len,
            },
            slot,
        ));
    }
    let cids: Vec<u16> = plan.branch_cids.into_iter().map(|cid| cid.0).collect();
    work.steps.push(BuildStep::TruncateEntries { mark });
    work.steps.push(BuildStep::Assemble {
        pending: PendingSplit::Text {
            kind: plan.kind,
            binding_target_source,
            live: plan.live,
            slots,
            branch_clauses: ir_builders::build_clause_set(RawClauseIds(cids)),
            wild_slot,
        },
        dest,
    });
    push_expand_vec(work, plan.wildcard, plan.next_ctx, wild_slot);
    for (span, slot) in expands.into_iter().rev() {
        work.steps.push(BuildStep::Expand {
            entries: span,
            ctx: plan.next_ctx,
            dest: slot,
        });
    }
}

/// Schedule a `FirstByteSplitPlan` onto `work`.
pub(super) fn schedule_first_byte<'a>(
    plan: FirstByteSplitPlan<'a>,
    dest: ResultSlot,
    work: &mut TrieWorklist<'a>,
) {
    let mark = Count(work.entry_buf.len());
    let base = work.entry_buf.len();
    work.entry_buf.extend(plan.entries_flat);
    let non_ascii_slot = alloc_result_slot(work);
    let wild_slot = alloc_result_slot(work);
    let mut bucket_slots = Vec::with_capacity(plan.bucket_spans.len());
    let mut expands = Vec::with_capacity(plan.bucket_spans.len());
    for span in plan.bucket_spans {
        let slot = alloc_result_slot(work);
        bucket_slots.push(slot);
        expands.push((
            EntrySpan {
                start: Count(base + span.start.0),
                len: span.len,
            },
            slot,
        ));
    }
    work.steps.push(BuildStep::TruncateEntries { mark });
    work.steps.push(BuildStep::Assemble {
        pending: PendingSplit::FirstByte {
            live: plan.live,
            lut: plan.lut,
            bucket_slots,
            non_ascii_slot,
            wild_slot,
            branch_clauses: plan.branch_clauses,
        },
        dest,
    });
    push_expand_vec(work, plan.wildcard, plan.next_ctx, wild_slot);
    push_expand_vec(work, plan.non_ascii, plan.next_ctx, non_ascii_slot);
    for (span, slot) in expands.into_iter().rev() {
        work.steps.push(BuildStep::Expand {
            entries: span,
            ctx: plan.next_ctx,
            dest: slot,
        });
    }
}

/// Derive child, fallback, and through contexts for a `Field` split and record `field` in `work`.
pub(super) fn derive_field_ctxs(
    work: &mut TrieWorklist<'_>,
    ctx: OwnedBuildCtx,
    plan: &FieldSplitPlan<'_>,
) -> FieldChildCtxs {
    let next_used_head = match u32::try_from(work.used_field_nodes.len()) {
        Ok(idx) if idx != NO_USED_FIELD.0 => {
            work.used_field_nodes.push(UsedFieldNode {
                parent: ctx.used_fields_head,
                field: plan.field,
            });
            UsedFieldIdx(idx)
        }
        Ok(_) | Err(_) => ctx.used_fields_head,
    };
    let (next_root_head, next_root_len) = if ctx.depth.0 == 0 {
        (
            next_used_head,
            SmallListLen(ctx.root_used_fields_len.0.saturating_add(1)),
        )
    } else {
        (ctx.root_used_fields_head, ctx.root_used_fields_len)
    };
    let next_trail_len = TrailSlot(ctx.trail_len.0.saturating_add(1));
    let child_ctx = OwnedBuildCtx {
        depth: TrieDepth(ctx.depth.0.saturating_add(1)),
        trail_len: next_trail_len,
        used_mask: TrieMask(0),
        root_used_mask: if ctx.depth.0 == 0 {
            ctx.used_mask
        } else {
            ctx.root_used_mask
        },
        used_fields_head: NO_USED_FIELD,
        root_used_fields_head: next_root_head,
        root_used_fields_len: next_root_len,
        used_bytes: UsedByteList {
            items: [CompilerByte(0), CompilerByte(0), CompilerByte(0)],
            len: SmallListLen(0),
        },
        in_multi_field: plan.child_in_multi,
        ..ctx
    };
    let fb_ctx = OwnedBuildCtx {
        used_fields_head: next_used_head,
        root_used_fields_head: next_root_head,
        root_used_fields_len: next_root_len,
        ..ctx
    };
    let through_ctx = OwnedBuildCtx {
        trail_len: next_trail_len,
        ..fb_ctx
    };
    FieldChildCtxs {
        child_ctx,
        fb_ctx,
        through_ctx,
    }
}

/// Push direct and through `KindBucketsPlan` entries onto `work` and return their pending slots.
pub(super) fn push_field_kind_expands<'a>(
    work: &mut TrieWorklist<'a>,
    buckets: KindBucketsPlan<'a>,
    ctx: OwnedBuildCtx,
) -> Vec<PendingKindSlot> {
    let base = work.entry_buf.len();
    work.entry_buf.extend(buckets.entries_flat);
    let mut slots = Vec::with_capacity(buckets.groups.len());
    for group in buckets.groups.into_iter().rev() {
        let slot = alloc_result_slot(work);
        slots.push(PendingKindSlot {
            key: group.key,
            slot,
        });
        work.steps.push(BuildStep::Expand {
            entries: EntrySpan {
                start: Count(base + group.span.start.0),
                len: group.span.len,
            },
            ctx,
            dest: slot,
        });
    }
    slots.reverse();
    slots
}

/// Push through-wrapped `KindBucketsPlan` entries onto `work` and return their pending slots.
pub(super) fn push_field_through_expands<'a>(
    work: &mut TrieWorklist<'a>,
    buckets: KindBucketsPlan<'a>,
    ctx: OwnedBuildCtx,
) -> Vec<PendingThroughSlot> {
    let base = work.entry_buf.len();
    let flat = buckets.entries_flat;
    let mut slots = Vec::with_capacity(buckets.groups.len());
    for group in buckets.groups.into_iter().rev() {
        let slot = alloc_result_slot(work);
        let live = match flat.get(group.span.start.0..group.span.start.0 + group.span.len.0) {
            Some(sub) => trie_select::live_set(sub),
            None => ir_builders::empty_clause_set(),
        };
        slots.push(PendingThroughSlot {
            key: group.key,
            slot,
            live,
        });
        work.steps.push(BuildStep::Expand {
            entries: EntrySpan {
                start: Count(base + group.span.start.0),
                len: group.span.len,
            },
            ctx,
            dest: slot,
        });
    }
    work.entry_buf.extend(flat);
    slots.reverse();
    slots
}

/// Schedule a `FieldSplitPlan` onto `work`.
pub(super) fn schedule_field_split<'a>(
    mut plan: FieldSplitPlan<'a>,
    ctx: OwnedBuildCtx,
    dest: ResultSlot,
    work: &mut TrieWorklist<'a>,
) {
    let mark = Count(work.entry_buf.len());
    let ctxs = derive_field_ctxs(work, ctx, &plan);
    let mut branch_cids = Vec::with_capacity(
        plan.by_kind.entries_flat.len() + plan.through_by_kind.entries_flat.len(),
    );
    for entry in &plan.by_kind.entries_flat {
        branch_cids.push(entry.cid.0);
    }
    for entry in &plan.through_by_kind.entries_flat {
        branch_cids.push(entry.cid.0);
    }
    let branch_clauses = ir_builders::build_clause_set(RawClauseIds(branch_cids));
    let any_slot = alloc_result_slot(work);
    let (any_kind, any_entries, any_ctx) = if !plan.through_present.is_empty()
        && plan.any_kind_entries.is_empty()
        && ctxs.child_ctx.in_multi_field == Flag::Lowered
    {
        let live = trie_select::live_set(&plan.through_present);
        (
            PendingAnyKind::ThroughReset {
                slot: any_slot,
                live,
            },
            plan.through_present,
            ctxs.through_ctx,
        )
    } else {
        plan.wildcard.append(&mut plan.through_present);
        (
            PendingAnyKind::Direct(any_slot),
            plan.any_kind_entries,
            ctxs.child_ctx,
        )
    };
    let absent_slot = alloc_result_slot(work);
    let multi_slot = alloc_result_slot(work);
    let wild_slot = alloc_result_slot(work);
    work.steps.push(BuildStep::TruncateEntries { mark });
    let assemble_idx = work.steps.len();
    work.steps.push(BuildStep::TruncateEntries { mark });
    push_expand_vec(work, plan.wildcard, ctxs.fb_ctx, wild_slot);
    push_expand_vec(work, plan.multi_entries, ctxs.fb_ctx, multi_slot);
    push_expand_vec(work, plan.absent_entries, ctxs.fb_ctx, absent_slot);
    push_expand_vec(work, any_entries, any_ctx, any_slot);
    let through_slots = push_field_through_expands(work, plan.through_by_kind, ctxs.through_ctx);
    let direct_slots = push_field_kind_expands(work, plan.by_kind, ctxs.child_ctx);
    if let Some(slot) = work.steps.get_mut(assemble_idx) {
        *slot = BuildStep::Assemble {
            pending: PendingSplit::Field(Box::new(PendingFieldSplit {
                field: plan.field,
                field_node_id: plan.field_node_id,
                direct_slots,
                through_slots,
                branch_clauses,
                any_kind,
                absent_slot,
                multi_slot,
                wild_slot,
            })),
            dest,
        };
    }
}

/// Schedule any planned [`SplitBranch`] onto the explicit iterative worklist `work`.
pub(super) fn schedule_split_branch<'a>(
    branch: SplitBranch<'a>,
    dest: ResultSlot,
    binding_target_source: BindingTargetSource,
    work: &mut TrieWorklist<'a>,
) {
    match branch {
        SplitBranch::KindLut(plan) => schedule_kind_lut(*plan, dest, work),
        SplitBranch::Text(plan) => schedule_text_split(*plan, dest, binding_target_source, work),
        SplitBranch::FirstByte(plan) => schedule_first_byte(*plan, dest, work),
        SplitBranch::Binary {
            op,
            live,
            matched,
            wildcard,
            next_ctx,
        } => {
            let mark = Count(work.entry_buf.len());
            let next_slot = alloc_result_slot(work);
            let wild_slot = alloc_result_slot(work);
            work.steps.push(BuildStep::TruncateEntries { mark });
            work.steps.push(BuildStep::Assemble {
                pending: PendingSplit::Binary {
                    op,
                    binding_target_source,
                    live,
                    next_slot,
                    wild_slot,
                },
                dest,
            });
            push_expand_vec(work, wildcard, next_ctx, wild_slot);
            push_expand_vec(work, matched, next_ctx, next_slot);
        }
        SplitBranch::Field { plan, ctx } => schedule_field_split(*plan, ctx, dest, work),
        SplitBranch::ResetToRoot {
            live,
            reset_entries,
            next_ctx,
        } => {
            let mark = Count(work.entry_buf.len());
            let next_slot = alloc_result_slot(work);
            work.steps.push(BuildStep::TruncateEntries { mark });
            work.steps.push(BuildStep::Assemble {
                pending: PendingSplit::ResetToRoot { live, next_slot },
                dest,
            });
            push_expand_vec(work, reset_entries, next_ctx, next_slot);
        }
    }
}
