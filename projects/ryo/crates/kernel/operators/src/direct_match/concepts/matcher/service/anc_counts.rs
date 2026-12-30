//! Incremental `AncCountQuery` arithmetic and snapshot helpers.

use super::super::constants::SCRATCH_RETAIN_CAP;
use super::super::schema::{AncCount, BaseCountSum, SnapEnd, WorkSteps};
use super::super::types::AncKindCount;
use crate::direct_match::concepts::program_ir::schema::AncCountQuery;
use crate::direct_walk::schema::AncestorFrame;
use ryo_language::connection::errors::WalkError;
use ryo_language::{Count, KindBits};

/// Return the highest `anc_pool` index referenced by any currently live collector snapshot.
#[inline]
pub(super) fn live_anc_pin(snap_ends: &[SnapEnd]) -> Count {
    match snap_ends.last() {
        Some(end) => end.anc_end,
        None => Count(0),
    }
}

/// Sum `base_counts` over one `AncCountQuery`'s constant-sized kind list in O(|kinds|).
#[inline]
pub(super) fn sum_query_base_counts(
    kinds: &[KindBits],
    base_counts: &[AncKindCount],
) -> Result<BaseCountSum, WalkError> {
    let mut sum = 0_u32;
    let mut steps = 0_u64;
    for &kind in kinds {
        let kidx = usize::from(u16::from(kind));
        let val = match base_counts.get(kidx) {
            Some(&count) => count.0,
            None => 0,
        };
        sum = sum.checked_add(val).ok_or(WalkError::Library)?;
        steps = steps.saturating_add(1);
    }
    Ok(BaseCountSum {
        sum: AncCount(sum),
        steps: WorkSteps(steps),
    })
}

/// Increment every `AncCountQuery` counter whose sorted `kinds` contains `kind` in O(Q).
#[inline]
pub(super) fn anc_counts_add_kind(
    counts: &mut [AncCount],
    queries: &[AncCountQuery],
    kind: KindBits,
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for (count, query) in counts.iter_mut().zip(queries.iter()) {
        if query.kinds.binary_search(&kind).is_ok() {
            count.0 = count.0.checked_add(1).ok_or(WalkError::Library)?;
        }
    }
    Ok(())
}

/// Decrement every `AncCountQuery` counter whose sorted `kinds` contains `kind` in O(Q), failing loudly on underflow.
#[inline]
pub(super) fn anc_counts_sub_kind(
    counts: &mut [AncCount],
    queries: &[AncCountQuery],
    kind: KindBits,
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for (count, query) in counts.iter_mut().zip(queries.iter()) {
        if query.kinds.binary_search(&kind).is_ok() {
            count.0 = count.0.checked_sub(1).ok_or(WalkError::Library)?;
        }
    }
    Ok(())
}

/// Initialize `counts` from a semantic-edge ancestor slice `extra`.
pub(super) fn anc_counts_init_slice<Node>(
    counts: &mut Vec<AncCount>,
    queries: &[AncCountQuery],
    extra: &[AncestorFrame<Node>],
) -> Result<(), WalkError> {
    counts.clear();
    if counts.capacity() > SCRATCH_RETAIN_CAP {
        counts.shrink_to(SCRATCH_RETAIN_CAP);
    }
    if queries.is_empty() {
        return Ok(());
    }
    counts.resize(queries.len(), AncCount(0));
    for frame in extra {
        anc_counts_add_kind(counts, queries, frame.kind)?;
    }
    Ok(())
}

/// Subtract counts for every frame in `frames` from `counts`, failing loudly on underflow.
pub(super) fn anc_counts_sub_slice<Node>(
    counts: &mut [AncCount],
    queries: &[AncCountQuery],
    frames: &[AncestorFrame<Node>],
) -> Result<(), WalkError> {
    if queries.is_empty() {
        return Ok(());
    }
    for frame in frames {
        anc_counts_sub_kind(counts, queries, frame.kind)?;
    }
    Ok(())
}

/// Load a saved snapshot at `pos` from `save` into `counts` without truncating `save`.
#[inline]
pub(super) fn anc_counts_load_snapshot(
    counts: &mut [AncCount],
    save: &[AncCount],
    pos: Count,
) -> Result<(), WalkError> {
    if counts.is_empty() {
        return Ok(());
    }
    let end = pos.0.checked_add(counts.len()).ok_or(WalkError::Library)?;
    let slice = save.get(pos.0..end).ok_or(WalkError::Library)?;
    counts.copy_from_slice(slice);
    Ok(())
}

/// Add the relative count delta `(cand_abs - owner_abs)` into `counts` in O(Q) with loud underflow/overflow checks.
#[inline]
pub(super) fn anc_counts_add_relative(
    counts: &mut [AncCount],
    cand_abs: &[AncCount],
    owner_abs: &[AncCount],
) -> Result<(), WalkError> {
    if counts.len() != cand_abs.len() || counts.len() != owner_abs.len() {
        return Err(WalkError::Library);
    }
    for ((dst, &cand_c), &owner_c) in counts.iter_mut().zip(cand_abs.iter()).zip(owner_abs.iter()) {
        let delta = cand_c.0.checked_sub(owner_c.0).ok_or(WalkError::Library)?;
        dst.0 = dst.0.checked_add(delta).ok_or(WalkError::Library)?;
    }
    Ok(())
}
