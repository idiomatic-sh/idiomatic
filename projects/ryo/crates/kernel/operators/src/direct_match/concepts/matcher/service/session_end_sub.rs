//! `EndSub` continuation handler for sealed VM sub-blocks.

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, CollectKeysBase, EndFrame, KeyCacheTarget, MatchFlow, MatchKeyProbe, SlotLookup,
    VmRun,
};
use super::{MatcherSessionService, cache, dispatch, keyed_extract};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

/// Verify any exact sibling key filter anchored at continuation depth `top`.
fn verify_active_key_filter<Owner, T>(
    session: &MatcherSessionService<'_, Owner, T>,
    run: &VmRun<'_, '_, T::Node>,
    top: usize,
) -> Result<Flag, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let Some(filter) = session
        .state
        .key_stack
        .iter()
        .rev()
        .find(|entry| entry.depth.0 == top)
    else {
        return Ok(Flag::Raised);
    };
    let SlotLookup::Found(bound) = session.state.find_slot(filter.sibling) else {
        return Ok(Flag::Lowered);
    };
    keyed_extract::slot_matches_key(
        session,
        run.step.source,
        bound,
        filter.property,
        &filter.wanted,
    )
}

/// Execute `cont_pc` under the owner's ancestor stack restored from `anc_delta`.
fn run_stream_with_anc_delta<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    cont_pc: Count,
    anc_delta: AncDelta,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    match anc_delta {
        AncDelta::Unchanged => dispatch::exec_ops(session, run, cont_pc),
        AncDelta::Pushed { saved_extra_len } => {
            let save_start = session.state.anc_save.len();
            if let Some(pushed) = run.step.extra_ancestors.get(saved_extra_len.0..) {
                session.state.anc_save.extend_from_slice(pushed);
            }
            run.step.extra_ancestors.truncate(saved_extra_len.0);
            let flow = dispatch::exec_ops(session, run, cont_pc);
            if let Some(restored) = session.state.anc_save.get(save_start..) {
                run.step.extra_ancestors.extend_from_slice(restored);
            }
            session.state.anc_save.truncate(save_start);
            flow
        }
        AncDelta::Truncated {
            saved_base_len,
            ne,
            tail_start,
            tail_len,
        } => {
            let cur_base = run.step.base_ancestors;
            let save_start = session.state.anc_save.len();
            if let Some(pushed) = run.step.extra_ancestors.get(ne.0..) {
                session.state.anc_save.extend_from_slice(pushed);
            }
            run.step.extra_ancestors.truncate(ne.0);
            if let Some(saved_tail) = session
                .state
                .anc_save
                .get(tail_start.0..tail_start.0 + tail_len.0)
            {
                run.step.extra_ancestors.extend_from_slice(saved_tail);
            }
            run.step.base_ancestors = run
                .orig_base
                .get(..saved_base_len.0)
                .ok_or(WalkError::Library)?;
            let flow = dispatch::exec_ops(session, run, cont_pc);
            run.step.base_ancestors = cur_base;
            run.step.extra_ancestors.truncate(ne.0);
            if let Some(restored) = session.state.anc_save.get(save_start..) {
                run.step.extra_ancestors.extend_from_slice(restored);
            }
            session.state.anc_save.truncate(save_start);
            flow
        }
    }
}

/// Resume a `Stream` continuation at `cont_pc` while restoring/re-applying `anc_delta` and `anc_query_counts`.
fn exec_end_sub_stream<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    top: usize,
    cont_pc: Count,
    anc_delta: AncDelta,
    restore_ckb: CollectKeysBase,
    saved_anc_counts: Count,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let saved_end_pc = session
        .state
        .cont_end_pc
        .get(top)
        .copied()
        .ok_or(WalkError::Library)?;
    let updated = EndFrame::Stream {
        cont_pc,
        anc_delta,
        cand_hit: Flag::Raised,
        restore_ckb,
        saved_anc_counts,
    };
    let saved_ckb = session.state.collect_keys_base;
    if !matches!(restore_ckb, CollectKeysBase::Inactive) {
        session.state.collect_keys_base = restore_ckb;
    }
    let saved_filter = if session
        .state
        .key_stack
        .last()
        .is_some_and(|filter| filter.depth.0 == top)
    {
        session.state.key_stack.pop()
    } else {
        None
    };
    let cand_counts_pos = cache::anc_counts_save(
        &session.state.anc_query_counts,
        &mut session.state.anc_query_save,
    );
    cache::anc_counts_load_snapshot(
        &mut session.state.anc_query_counts,
        &session.state.anc_query_save,
        saved_anc_counts,
    )?;
    session.state.cont_depth = Count(top);
    let res = run_stream_with_anc_delta(session, run, cont_pc, anc_delta);
    cache::anc_counts_restore(
        &mut session.state.anc_query_counts,
        &mut session.state.anc_query_save,
        cand_counts_pos,
    );
    session.state.collect_keys_base = saved_ckb;
    if let Some(filter) = saved_filter {
        session.state.key_stack.push(filter);
    }
    if let Some(frame_slot) = session.state.conts.get_mut(top) {
        *frame_slot = updated;
    }
    if let Some(end_slot) = session.state.cont_end_pc.get_mut(top) {
        *end_slot = saved_end_pc;
    }
    session.state.cont_depth = Count(top + 1);
    res
}

/// Dispatch the top continuation frame when `VmOp::EndSub` is reached.
pub(super) fn exec_end_sub<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let top = session
        .state
        .cont_depth
        .0
        .checked_sub(1)
        .ok_or(WalkError::Library)?;
    if verify_active_key_filter(session, run, top)? == Flag::Lowered {
        return Ok(MatchFlow::Continue);
    }
    let frame = session
        .state
        .conts
        .get(top)
        .copied()
        .ok_or(WalkError::Library)?;
    match frame {
        EndFrame::Emit => Ok(MatchFlow::Continue),
        EndFrame::Probe { .. } => {
            if let Some(frame_slot) = session.state.conts.get_mut(top) {
                *frame_slot = EndFrame::Probe { hit: Flag::Raised };
            }
            Ok(MatchFlow::Stop)
        }
        EndFrame::Stream {
            cont_pc,
            anc_delta,
            restore_ckb,
            saved_anc_counts,
            ..
        } => exec_end_sub_stream(
            session,
            run,
            top,
            cont_pc,
            anc_delta,
            restore_ckb,
            saved_anc_counts,
        ),
        EndFrame::Collect { base_slot_len, .. } => {
            if let Some(frame_slot) = session.state.conts.get_mut(top) {
                *frame_slot = EndFrame::Collect {
                    base_slot_len,
                    cand_hit: Flag::Raised,
                };
            }
            if let Some(captured) = session.state.slots.get(base_slot_len.0..) {
                session.state.snap_slots.extend_from_slice(captured);
            }
            session
                .state
                .snap_ends
                .push(Count(session.state.snap_slots.len()));
            Ok(MatchFlow::Continue)
        }
        EndFrame::CollectKeys {
            target,
            base_slot_len,
            sibling,
            property,
            idx,
            kslot,
            build_gen,
        } => {
            if let Some(bound) = session
                .state
                .slots
                .get(base_slot_len.0..)
                .and_then(|slice| slice.iter().find(|entry| entry.slot == sibling).copied())
                && let MatchKeyProbe::Present(key_hash) =
                    keyed_extract::eval_key_hash(session, run.step.source, bound, property)?
            {
                match target {
                    KeyCacheTarget::Sibling => {
                        let Some(index_slot) = session.state.sibling_index.slots.get_mut(kslot.0)
                        else {
                            return Err(WalkError::Library);
                        };
                        if index_slot.build_gen != build_gen {
                            return Err(WalkError::Library);
                        }
                        keyed_extract::record_key_hash(index_slot, key_hash, idx);
                    }
                    KeyCacheTarget::Descendant => {
                        let Some(index_slot) = session.state.desc_index.slots.get_mut(kslot.0)
                        else {
                            return Err(WalkError::Library);
                        };
                        if index_slot.build_gen != build_gen {
                            return Err(WalkError::Library);
                        }
                        keyed_extract::record_desc_key_hash(index_slot, key_hash, idx);
                    }
                }
            }
            Ok(MatchFlow::Continue)
        }
    }
}
