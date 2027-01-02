//! Scoped attribute directive resolution, dense slot lookup, flat-pool views, and file-guard checks.

use super::super::constants::FACT_HEAD_EMPTY_RAW;
use super::super::schema::{
    AttributeDecision, BindingSlotPos, BindingsView, BoundLookup, EvalReject, NearestDirective,
    OverlayIdx, PoolRange, PoolSlotCount, PoolSlotIdx, PreorderKey, SharedBytes, SpanWidth,
};
use super::super::types::{
    BindingSource, CondEvalScratch, EvalCtx, FactView, RowBindings, WinScalar,
};
use crate::direct_match::concepts::matched_hits::schema::{HitHeader, MatchedHits};
use crate::direct_match::concepts::program_ir::schema::{CompiledPolicy, SlotAncCount};
use crate::direct_match::concepts::vm_ir::schema::SourceBytes;
use crate::direct_match::schema::{
    BoundSlot, CompiledClause, CompiledCondition, CompiledOrGroup, DirectHit, DirectProgramBody,
    RuleOrdinal,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, ScopedDirective,
};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use ryo_plan::pattern_plan::types::PolicyScope;
use ryo_relations::table::types::Count;
use std::marker::PhantomData;
use std::rc::Rc;

impl WinScalar {
    /// Share this window scalar in O(1) without duplicating backing bytes.
    #[inline]
    pub(super) fn share(&self) -> Self {
        match self {
            Self::Number(num) => Self::Number(*num),
            Self::Bytes(bytes) => Self::Bytes(SharedBytes(Rc::clone(&bytes.0))),
        }
    }
}

impl<'a> FactView<'a> {
    /// Look up `(slot, prop)` in either a direct slice or a linked chain inside `fact_pool`.
    #[inline]
    pub(super) fn lookup(
        self,
        slot: Count,
        prop: SyntaxProperty,
    ) -> Result<&'a SyntaxValue, EvalReject> {
        match self {
            Self::Direct(direct) => {
                for fact in direct {
                    if fact.direct_slot == slot && fact.direct_prop == prop {
                        return Ok(&fact.direct_val);
                    }
                }
            }
            Self::Pool { pool, mut head } => {
                while head.0 != FACT_HEAD_EMPTY_RAW {
                    let Ok(idx) = usize::try_from(head.0) else {
                        break;
                    };
                    let Some(node) = pool.get(idx) else {
                        break;
                    };
                    if node.entry.direct_slot == slot && node.entry.direct_prop == prop {
                        return Ok(&node.entry.direct_val);
                    }
                    head = node.prev;
                }
            }
        }
        Err(EvalReject::Undefined)
    }

    /// Return whether `(slot, prop)` is already materialized in `self`.
    #[inline]
    pub(super) fn has(self, slot: Count, prop: SyntaxProperty) -> Flag {
        if self.lookup(slot, prop).is_ok() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Slice a flat pool by a compact `PoolRange`, returning an empty slice if out of bounds.
#[inline]
pub(super) fn pool_slice<T>(pool: &[T], range: PoolRange) -> &[T] {
    let (Ok(start), Ok(end)) = (usize::try_from(range.start.0), usize::try_from(range.end.0))
    else {
        return &[];
    };
    match pool.get(start..end) {
        Some(slice) => slice,
        None => &[],
    }
}

/// Slice a flat pool by `(start, len)`, returning an empty slice if out of bounds.
#[inline]
fn binding_slice<T>(pool: &[T], start: PoolSlotIdx, len: PoolSlotCount) -> &[T] {
    let Ok(base) = usize::try_from(start.0) else {
        return &[];
    };
    let Some(end) = base.checked_add(usize::from(len.0)) else {
        return &[];
    };
    match pool.get(base..end) {
        Some(slice) => slice,
        None => &[],
    }
}

impl<'a, N> BindingSource<'a, N>
where
    N: Copy,
{
    /// Resolve `self` to a `BindingsView` borrowing either direct slices or `binding_pool`.
    #[inline]
    pub(super) fn bindings_view<'p>(self, binding_pool: &'p [BoundSlot<N>]) -> BindingsView<'p, N>
    where
        'a: 'p,
    {
        match self {
            Self::Direct { bindings, .. } => BindingsView::Slice(bindings),
            Self::Pooled { bindings, .. } => bindings.view(binding_pool),
        }
    }

    /// Resolve `self` to a `SlotAncCount` slice borrowing either direct slices or `anc_pool`.
    #[inline]
    pub(super) fn anc_slice<'p>(self, anc_pool: &'p [SlotAncCount]) -> &'p [SlotAncCount]
    where
        'a: 'p,
    {
        match self {
            Self::Direct { anc_counts, .. } => anc_counts,
            Self::Pooled { anc_counts, .. } => pool_slice(anc_pool, anc_counts),
        }
    }
}

impl<N> RowBindings<N>
where
    N: Copy,
{
    /// Borrow a lightweight `Copy` view over these bindings inside `pool` without allocating.
    #[inline]
    pub(super) fn view(self, pool: &[BoundSlot<N>]) -> BindingsView<'_, N> {
        match self {
            Self::Pool { start, len } => BindingsView::Slice(binding_slice(pool, start, len)),
            Self::Overlay {
                base_start,
                base_len,
                patch_idx,
                patch_slot,
                ..
            } => {
                if let Ok(slot_idx) = usize::try_from(patch_slot.0)
                    && let Some(&patch) = pool.get(slot_idx)
                {
                    BindingsView::Overlay {
                        base: binding_slice(pool, base_start, base_len),
                        patch_idx: Count(usize::from(patch_idx.0)),
                        patch,
                    }
                } else {
                    BindingsView::Slice(binding_slice(pool, base_start, base_len))
                }
            }
        }
    }

    /// Locate the position of `slot` inside `self` for targeted witness-span patching.
    #[inline]
    pub(super) fn slot_pos(self, pool: &[BoundSlot<N>], slot: Count) -> BindingSlotPos {
        let slice = match self {
            Self::Pool { start, len } => binding_slice(pool, start, len),
            Self::Overlay {
                base_start,
                base_len,
                patch_idx,
                patch_slot,
                ..
            } => {
                if let Ok(slot_idx) = usize::try_from(patch_slot.0)
                    && let Some(patch) = pool.get(slot_idx)
                    && patch.slot == slot
                {
                    return BindingSlotPos::At(Count(usize::from(patch_idx.0)));
                }
                binding_slice(pool, base_start, base_len)
            }
        };
        if let Some(entry) = slice.get(slot.0)
            && entry.slot == slot
        {
            return BindingSlotPos::At(slot);
        }
        for (idx, entry) in slice.iter().enumerate() {
            if entry.slot == slot {
                return BindingSlotPos::At(Count(idx));
            }
        }
        BindingSlotPos::Absent
    }

    /// Read the entry at `pos` inside `pool` without mutating or allocating.
    #[inline]
    pub(super) fn get_at(self, pool: &[BoundSlot<N>], pos: Count) -> BoundLookup<N> {
        match self {
            Self::Pool { start, len } => match binding_slice(pool, start, len).get(pos.0) {
                Some(&entry) => BoundLookup::Found(entry),
                None => BoundLookup::Absent,
            },
            Self::Overlay {
                base_start,
                base_len,
                patch_idx,
                patch_slot,
                ..
            } => {
                if usize::from(patch_idx.0) == pos.0 {
                    match usize::try_from(patch_slot.0) {
                        Ok(slot_idx) => match pool.get(slot_idx) {
                            Some(&entry) => BoundLookup::Found(entry),
                            None => BoundLookup::Absent,
                        },
                        Err(_) => BoundLookup::Absent,
                    }
                } else {
                    match binding_slice(pool, base_start, base_len).get(pos.0) {
                        Some(&entry) => BoundLookup::Found(entry),
                        None => BoundLookup::Absent,
                    }
                }
            }
        }
    }
}

/// Push a single-slot pooled overlay onto `binding_pool` over a prepared `Pool` base.
#[inline]
pub(super) fn overlay_bindings<N>(
    binding_pool: &mut Vec<BoundSlot<N>>,
    base_bindings: RowBindings<N>,
    patch_idx: Count,
    patch: BoundSlot<N>,
) -> Result<RowBindings<N>, WalkError>
where
    N: Copy,
{
    let patch_idx_u16 = u16::try_from(patch_idx.0).map_err(|_| WalkError::Library)?;
    let patch_slot = u32::try_from(binding_pool.len()).map_err(|_| WalkError::Library)?;
    binding_pool.push(patch);
    Ok(match base_bindings {
        RowBindings::Pool { start, len } => RowBindings::Overlay {
            base_start: start,
            base_len: len,
            patch_idx: OverlayIdx(patch_idx_u16),
            patch_slot: PoolSlotIdx(patch_slot),
            marker: PhantomData,
        },
        RowBindings::Overlay {
            base_start,
            base_len,
            ..
        } => RowBindings::Overlay {
            base_start,
            base_len,
            patch_idx: OverlayIdx(patch_idx_u16),
            patch_slot: PoolSlotIdx(patch_slot),
            marker: PhantomData,
        },
    })
}

/// Materialize an existing overlay into `binding_pool` only if a different slot is about to be overlaid.
pub(super) fn prepare_overlay_base<N>(
    binding_pool: &mut Vec<BoundSlot<N>>,
    bindings: RowBindings<N>,
    target_pos: BindingSlotPos,
) -> Result<RowBindings<N>, WalkError>
where
    N: Copy,
{
    let RowBindings::Overlay {
        base_start,
        base_len,
        patch_idx,
        patch_slot,
        ..
    } = bindings
    else {
        return Ok(bindings);
    };
    let patch_idx_usize = usize::from(patch_idx.0);
    if matches!(target_pos, BindingSlotPos::At(pos) if pos.0 == patch_idx_usize) {
        return Ok(RowBindings::Pool {
            start: base_start,
            len: base_len,
        });
    }
    let patch = match usize::try_from(patch_slot.0) {
        Ok(slot_idx) => binding_pool.get(slot_idx).copied(),
        Err(_) => None,
    };
    let start = binding_pool.len();
    let base_from = usize::try_from(base_start.0).map_err(|_| WalkError::Library)?;
    let base_end = base_from
        .checked_add(usize::from(base_len.0))
        .ok_or(WalkError::Library)?;
    if base_end <= binding_pool.len() {
        binding_pool.extend_from_within(base_from..base_end);
    }
    if let Some(patch_entry) = patch
        && let Some(dst) = binding_pool.get_mut(start + patch_idx_usize)
    {
        *dst = patch_entry;
    }
    let new_start = u32::try_from(start).map_err(|_| WalkError::Library)?;
    let new_len =
        u16::try_from(binding_pool.len().saturating_sub(start)).map_err(|_| WalkError::Library)?;
    Ok(RowBindings::Pool {
        start: PoolSlotIdx(new_start),
        len: PoolSlotCount(new_len),
    })
}

/// Test whether `name` matches any target diagnostic name inside `policy`.
#[inline]
fn policy_names_target(policy: &CompiledPolicy, name: SourceBytes<'_>) -> Flag {
    let CompiledPolicy::SuppressAttributes { targets, .. } = policy else {
        return Flag::Lowered;
    };
    for target in targets {
        if target.as_bytes() == name.0 {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Update `nearest` if `width` is strictly narrower than the current innermost enclosing directive.
#[inline]
const fn update_nearest(
    nearest: NearestDirective,
    width: SpanWidth,
    effect: DirectiveEffect,
) -> NearestDirective {
    let is_inner = match nearest {
        NearestDirective::Absent => true,
        NearestDirective::Found { width: prev, .. } => width.0 < prev.0,
    };
    if is_inner {
        NearestDirective::Found { width, effect }
    } else {
        nearest
    }
}

/// Evaluate innermost-span scoped attribute directive precedence for `policy` covering `span`.
///
/// Ties on equal span width resolve to the last directive in source order, matching
/// `directives.iter().rev().min_by_key(|d| d.scope.end - d.scope.start)` semantics exactly.
pub(super) fn decide_scoped_directives(
    directives: &[ScopedDirective],
    policy: &CompiledPolicy,
    span: ByteSpan,
) -> AttributeDecision {
    let mut nearest_specific = NearestDirective::Absent;
    let mut nearest_all_warnings = NearestDirective::Absent;
    for dir in directives.iter().rev() {
        if dir.scope.start > span.start || dir.scope.end < span.end {
            continue;
        }
        let width = SpanWidth(dir.scope.end.0.saturating_sub(dir.scope.start.0));
        match &dir.target {
            DirectiveTarget::Named(name) => {
                if policy_names_target(policy, SourceBytes(name.as_bytes())) == Flag::Raised {
                    nearest_specific = update_nearest(nearest_specific, width, dir.effect);
                }
            }
            DirectiveTarget::AllWarnings => {
                nearest_all_warnings = update_nearest(nearest_all_warnings, width, dir.effect);
            }
        }
    }
    match nearest_specific {
        NearestDirective::Found {
            effect: DirectiveEffect::Suppress,
            ..
        } => AttributeDecision::Suppress,
        NearestDirective::Found {
            effect: DirectiveEffect::Deny,
            ..
        } => AttributeDecision::Publish,
        NearestDirective::Absent
        | NearestDirective::Found {
            effect: DirectiveEffect::Warn,
            ..
        } => match nearest_all_warnings {
            NearestDirective::Found {
                effect: DirectiveEffect::Suppress,
                ..
            } => AttributeDecision::Suppress,
            NearestDirective::Absent
            | NearestDirective::Found {
                effect: DirectiveEffect::Warn | DirectiveEffect::Deny,
                ..
            } => AttributeDecision::Publish,
        },
    }
}

/// Resolve the scope byte span for a scoped attribute suppression check.
pub(super) fn resolve_attribute_span<N>(
    owner: PolicyScope,
    bindings: BindingsView<'_, N>,
    cand: DirectHit,
) -> Result<ByteSpan, WalkError>
where
    N: Copy,
{
    match owner {
        PolicyScope::Binding(idx) => {
            let BoundLookup::Found(owner_slot) = find_bound_slot(bindings, idx) else {
                return Err(WalkError::Library);
            };
            Ok(ByteSpan {
                start: owner_slot.start,
                end: owner_slot.end,
            })
        }
        PolicyScope::Finding => Ok(ByteSpan {
            start: cand.start,
            end: cand.end,
        }),
    }
}

/// Look up `slot` inside `bindings` in O(1) when slots are dense-indexed, scanning remaining slots otherwise.
#[inline]
pub(super) fn find_bound_slot<N>(bindings: BindingsView<'_, N>, slot: Count) -> BoundLookup<N>
where
    N: Copy,
{
    let slice = match bindings {
        BindingsView::Slice(slice) => slice,
        BindingsView::Overlay {
            base,
            patch_idx,
            patch,
        } => {
            if patch.slot == slot {
                return BoundLookup::Found(patch);
            }
            if let Some(&bound) = base.get(slot.0)
                && slot != patch_idx
                && bound.slot == slot
            {
                return BoundLookup::Found(bound);
            }
            for (idx, &bound) in base.iter().enumerate() {
                if idx != patch_idx.0 && bound.slot == slot {
                    return BoundLookup::Found(bound);
                }
            }
            return BoundLookup::Absent;
        }
    };
    if let Some(&bound) = slice.get(slot.0)
        && bound.slot == slot
    {
        return BoundLookup::Found(bound);
    }
    for &bound in slice {
        if bound.slot == slot {
            return BoundLookup::Found(bound);
        }
    }
    BoundLookup::Absent
}

impl<'a> CondEvalScratch<'a> {
    /// Returns [`Flag::Raised`] if every file-level guard in `branch` succeeds under `ctx`.
    pub(super) fn file_branch_holds(
        &mut self,
        branch: &'a [CompiledCondition],
        ctx: &EvalCtx<'_, ()>,
    ) -> Flag {
        for guard in branch {
            if self.eval_cond(guard, ctx).is_err() {
                return Flag::Lowered;
            }
        }
        Flag::Raised
    }

    /// Returns [`Flag::Raised`] if at least one branch in `group` holds under `ctx`.
    pub(super) fn file_or_group_holds(
        &mut self,
        group: &'a CompiledOrGroup,
        ctx: &EvalCtx<'_, ()>,
    ) -> Flag {
        for branch in &group.0 {
            if self.file_branch_holds(branch, ctx) == Flag::Raised {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Return whether finalized hits for `rule` may stream out in bounded chunks mid-walk.
#[inline]
pub(super) fn is_rule_chunk_streamable(body: &DirectProgramBody, rule: RuleOrdinal) -> Flag {
    match body.rule_chunk_streamable.get(rule.0) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Report whether `hits` contains zero structural hits.
#[inline]
pub(super) const fn hits_is_empty<Node>(hits: &MatchedHits<Node>) -> Flag {
    if hits.headers.is_empty() {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Slice the bound capture slots belonging to `header` inside `hits`.
#[inline]
pub(super) fn hits_bindings_of<Node>(
    hits: &MatchedHits<Node>,
    header: HitHeader,
) -> Result<&[BoundSlot<Node>], WalkError> {
    let Ok(start) = usize::try_from(header.bindings_start.0) else {
        return Err(WalkError::Library);
    };
    let end = start
        .checked_add(usize::from(header.bindings_len.0))
        .ok_or(WalkError::Library)?;
    hits.bindings.get(start..end).ok_or(WalkError::Library)
}

/// Slice the precomputed `SlotAncCount` entries belonging to `header` inside `hits`.
#[inline]
pub(super) fn hits_anc_counts_of<Node>(
    hits: &MatchedHits<Node>,
    header: HitHeader,
) -> Result<&[SlotAncCount], WalkError> {
    let Ok(start) = usize::try_from(header.anc_start.0) else {
        return Err(WalkError::Library);
    };
    let end = start
        .checked_add(usize::from(header.anc_len.0))
        .ok_or(WalkError::Library)?;
    hits.anc_counts.get(start..end).ok_or(WalkError::Library)
}

/// Release `bindings` memory immediately after evaluator consumption to bound peak RSS.
#[inline]
pub(super) fn release_hit_bindings<Node>(hits: &mut MatchedHits<Node>) {
    hits.headers.clear();
    hits.bindings = Vec::new();
    hits.anc_counts.clear();
}

/// File preorder uses widest-first among identical starts.
pub(super) const fn binding_order<N>(slot: &BoundSlot<N>) -> PreorderKey {
    PreorderKey {
        start: slot.start,
        inv_end: Offset(u32::MAX - slot.end.0),
    }
}

/// Rewind a flat arena buffer to `mark` with hysteresis relative to `mark`, preventing per-hit
/// thrashing while bounding capacity spikes above `2 * (mark + head_room)`.
#[inline]
pub(super) fn rewind_pool_vec<T>(pool: &mut Vec<T>, mark: Count, head_room: Count) {
    pool.truncate(mark.0);
    let retain = mark.0.saturating_add(head_room.0);
    if pool.capacity() > retain.saturating_mul(2) {
        pool.shrink_to(retain);
    }
}

/// Return whether `clause` contains any group-window condition.
pub(super) fn clause_has_group_win(clause: &CompiledClause) -> Flag {
    if clause
        .conditions
        .iter()
        .any(|cond| cond.meta.has_group_win == Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
