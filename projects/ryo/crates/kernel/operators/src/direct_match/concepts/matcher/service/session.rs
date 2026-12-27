//! Unified `Seal` quantifier state machine (`AxisSession`).

use super::super::interface::MatcherServicePort;
use super::super::types::{
    AncDelta, AxisSession, AxisStep, Cand, CollectKeysBase, EndFrame, MatchFlow, PcPos, RegIdx,
    SubLen, VmRun,
};
use super::{MatcherSessionService, cache, dispatch};
use crate::direct_match::concepts::vm_ir::schema::AxisExec;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Count, Flag};

impl AxisSession {
    /// Return the quantifier execution mode for this axis session.
    #[inline]
    pub(super) const fn exec(&self) -> AxisExec {
        self.exec
    }

    /// Return `Flag::Raised` once at least one candidate matched this axis session.
    #[inline]
    pub(super) const fn has_hit(&self) -> Flag {
        if self.cand_count.0 > 0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Test whether `count` strictly exceeds a `u32` cardinality bound without `as` casts.
#[inline]
fn count_exceeds(count: usize, limit: u32) -> Flag {
    if usize::try_from(limit).is_ok_and(|bound| count > bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Test whether `count` equals a `u32` cardinality bound without `as` casts.
#[inline]
fn count_equals(count: usize, limit: u32) -> Flag {
    if usize::try_from(limit).is_ok_and(|bound| count == bound) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Initialize a new `AxisSession` frame at instruction `pc`.
#[inline]
pub(super) fn begin_axis<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    dst: RegIdx,
    pc: Count,
    sub_len: SubLen,
    exec: AxisExec,
) -> AxisSession
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let cont_pc = pc.0 + usize::from(sub_len.0);
    let saved_anc_counts = cache::anc_counts_save(
        &session.state.anc_query_counts,
        &mut session.state.anc_query_save,
    );
    AxisSession {
        dst: Count(usize::from(dst.0)),
        sub_pc: Count(pc.0 + 1),
        cont_pc: Count(cont_pc),
        end_pc: PcPos(u16::try_from(cont_pc.saturating_sub(1)).unwrap_or(u16::MAX)),
        exec,
        saved_slots: Count(session.state.slots.len()),
        saved_anc_pool: Count(session.state.anc_pool.len()),
        saved_anc_counts,
        cand_count: Count(0),
        snap_base_slots: Count(session.state.snap_slots.len()),
        snap_base_ends: Count(session.state.snap_ends.len()),
        anc_delta: AncDelta::Unchanged,
        key_pushed: Flag::Lowered,
    }
}

/// Evaluate one candidate under a `Probe*` quantifier frame.
#[inline]
fn step_cand_probe<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &mut AxisSession,
    depth: usize,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let frame_slot = session
        .state
        .conts
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *frame_slot = EndFrame::Probe { hit: Flag::Lowered };
    session.state.cont_depth = Count(depth + 1);
    let exec_res = dispatch::exec_ops(session, run, sess.sub_pc);
    session.state.cont_depth = Count(depth);
    session.state.slots.truncate(sess.saved_slots.0);
    session.state.anc_pool.truncate(sess.saved_anc_pool.0);
    match exec_res? {
        MatchFlow::Continue | MatchFlow::Stop => {}
    }
    if matches!(
        session.state.conts.get(depth),
        Some(EndFrame::Probe { hit: Flag::Raised })
    ) {
        sess.cand_count.0 += 1;
        match sess.exec {
            AxisExec::ProbeAbsent => return Ok(AxisStep::Abort),
            AxisExec::ProbeExists => return Ok(AxisStep::Done),
            AxisExec::ProbeCount(limit)
                if count_exceeds(sess.cand_count.0, limit) == Flag::Raised =>
            {
                return Ok(AxisStep::Abort);
            }
            AxisExec::ProbeMoreThan(limit)
                if count_exceeds(sess.cand_count.0, limit) == Flag::Raised =>
            {
                return Ok(AxisStep::Done);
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
    Ok(AxisStep::More)
}

/// Evaluate one candidate under a `Stream*` quantifier frame.
#[inline]
fn step_cand_stream<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &mut AxisSession,
    depth: usize,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let snap_before = session.state.snap_slots.len();
    let prev_ckb = session.state.collect_keys_base;
    let restore_ckb = if sess.exec == AxisExec::StreamFirst {
        session.state.collect_keys_base = CollectKeysBase::Inactive;
        prev_ckb
    } else {
        CollectKeysBase::Inactive
    };
    let frame_slot = session
        .state
        .conts
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *frame_slot = EndFrame::Stream {
        cont_pc: sess.cont_pc,
        anc_delta: sess.anc_delta,
        cand_hit: Flag::Lowered,
        restore_ckb,
        saved_anc_counts: sess.saved_anc_counts,
    };
    session.state.cont_depth = Count(depth + 1);
    let flow_res = dispatch::exec_ops(session, run, sess.sub_pc);
    session.state.collect_keys_base = prev_ckb;
    session.state.cont_depth = Count(depth);
    session.state.slots.truncate(sess.saved_slots.0);
    if session.state.snap_slots.len() == snap_before {
        session.state.anc_pool.truncate(sess.saved_anc_pool.0);
    }
    let flow = flow_res?;
    if matches!(
        session.state.conts.get(depth),
        Some(EndFrame::Stream {
            cand_hit: Flag::Raised,
            ..
        })
    ) {
        sess.cand_count.0 += 1;
        if flow == MatchFlow::Stop {
            return Ok(AxisStep::PropagateStop);
        }
        if sess.exec == AxisExec::StreamFirst {
            return Ok(AxisStep::Done);
        }
    } else if flow == MatchFlow::Stop {
        return Ok(AxisStep::PropagateStop);
    } else {
        // Candidate did not match; continue scanning remaining candidates.
    }
    Ok(AxisStep::More)
}

/// Evaluate one candidate under a `Collect*` quantifier frame.
#[inline]
fn step_cand_collect<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &mut AxisSession,
    depth: usize,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let cand_snap_slots = session.state.snap_slots.len();
    let cand_snap_ends = session.state.snap_ends.len();
    let cand_anc_pool = session.state.anc_pool.len();
    let frame_slot = session
        .state
        .conts
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *frame_slot = EndFrame::Collect {
        base_slot_len: sess.saved_slots,
        cand_hit: Flag::Lowered,
    };
    session.state.cont_depth = Count(depth + 1);
    let prev_ckb = session.state.collect_keys_base;
    session.state.collect_keys_base = CollectKeysBase::Inactive;
    let exec_res = dispatch::exec_ops(session, run, sess.sub_pc);
    session.state.collect_keys_base = prev_ckb;
    session.state.cont_depth = Count(depth);
    session.state.slots.truncate(sess.saved_slots.0);
    let cand_matched = matches!(
        session.state.conts.get(depth),
        Some(EndFrame::Collect {
            cand_hit: Flag::Raised,
            ..
        })
    );
    if !cand_matched {
        session.state.anc_pool.truncate(cand_anc_pool);
    }
    match exec_res? {
        MatchFlow::Continue | MatchFlow::Stop => {}
    }
    if cand_matched {
        sess.cand_count.0 += 1;
        if sess.exec == AxisExec::CollectLast && cand_snap_ends > sess.snap_base_ends.0 {
            let new_slot_end = session.state.snap_slots.len();
            let delta = cand_snap_slots.saturating_sub(sess.snap_base_slots.0);
            session
                .state
                .snap_slots
                .copy_within(cand_snap_slots..new_slot_end, sess.snap_base_slots.0);
            session
                .state
                .snap_slots
                .truncate(sess.snap_base_slots.0 + new_slot_end.saturating_sub(cand_snap_slots));
            let count = session.state.snap_ends.len().saturating_sub(cand_snap_ends);
            for offset in 0..count {
                let Some(&src_end) = session.state.snap_ends.get(cand_snap_ends + offset) else {
                    break;
                };
                if let Some(dst_end) = session
                    .state
                    .snap_ends
                    .get_mut(sess.snap_base_ends.0 + offset)
                {
                    *dst_end = Count(src_end.0.saturating_sub(delta));
                }
            }
            session
                .state
                .snap_ends
                .truncate(sess.snap_base_ends.0 + count);
        }
        if let AxisExec::CollectCount(limit) = sess.exec
            && count_exceeds(sess.cand_count.0, limit) == Flag::Raised
        {
            return Ok(AxisStep::Abort);
        }
    }
    Ok(AxisStep::More)
}

/// Bind `cand` into `sess.dst`, execute the sealed sub-block, and update quantifier state.
#[inline]
pub(super) fn step_cand<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &mut AxisSession,
    cand: Cand<T::Node>,
) -> Result<AxisStep, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    session.state.set_reg(sess.dst, cand);
    session.state.slots.truncate(sess.saved_slots.0);
    let depth = session.state.cont_depth.0;
    let end_slot = session
        .state
        .cont_end_pc
        .get_mut(depth)
        .ok_or(WalkError::Library)?;
    *end_slot = sess.end_pc;
    match sess.exec {
        AxisExec::ProbeExists
        | AxisExec::ProbeAbsent
        | AxisExec::ProbeCount(_)
        | AxisExec::ProbeMoreThan(_) => step_cand_probe(session, run, sess, depth),
        AxisExec::StreamExists | AxisExec::StreamFirst => {
            step_cand_stream(session, run, sess, depth)
        }
        AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
            step_cand_collect(session, run, sess, depth)
        }
    }
}

/// Replay collected slot snapshots for `Collect*` quantifiers and truncate the snapshot stack.
fn finish_axis_collect<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &AxisSession,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    let ok = match sess.exec {
        AxisExec::CollectLast => sess.cand_count.0 > 0,
        AxisExec::CollectCount(limit) => count_equals(sess.cand_count.0, limit) == Flag::Raised,
        AxisExec::CollectMoreThan(limit) => count_exceeds(sess.cand_count.0, limit) == Flag::Raised,
        AxisExec::ProbeExists
        | AxisExec::ProbeAbsent
        | AxisExec::ProbeCount(_)
        | AxisExec::ProbeMoreThan(_)
        | AxisExec::StreamExists
        | AxisExec::StreamFirst => false,
    };
    let mut flow = MatchFlow::Continue;
    if ok {
        let my_ends = session.state.snap_ends.len();
        for snap_idx in sess.snap_base_ends.0..my_ends {
            let lo = if snap_idx == sess.snap_base_ends.0 {
                sess.snap_base_slots.0
            } else {
                session
                    .state
                    .snap_ends
                    .get(snap_idx.saturating_sub(1))
                    .copied()
                    .ok_or(WalkError::Library)?
                    .0
            };
            let hi = session
                .state
                .snap_ends
                .get(snap_idx)
                .copied()
                .ok_or(WalkError::Library)?
                .0;
            let replay_anc_base = session.state.anc_pool.len();
            let replay_snap_base = session.state.snap_slots.len();
            session.state.slots.truncate(sess.saved_slots.0);
            let slice = session
                .state
                .snap_slots
                .get(lo..hi)
                .ok_or(WalkError::Library)?;
            session.state.slots.extend_from_slice(slice);
            let replay_res = dispatch::exec_ops(session, run, sess.cont_pc);
            session.state.slots.truncate(sess.saved_slots.0);
            if session.state.snap_slots.len() == replay_snap_base {
                session.state.anc_pool.truncate(replay_anc_base);
            }
            flow = replay_res?;
            if flow == MatchFlow::Stop {
                break;
            }
        }
    }
    let outer_snap_grown = session.state.snap_slots.len() > sess.snap_base_slots.0
        && session.state.snap_ends.len() > sess.snap_base_ends.0;
    let outer_had_snaps = sess.snap_base_slots.0 > 0;
    session.state.snap_slots.truncate(sess.snap_base_slots.0);
    session.state.snap_ends.truncate(sess.snap_base_ends.0);
    if !outer_had_snaps || !outer_snap_grown {
        session.state.anc_pool.truncate(sess.saved_anc_pool.0);
    }
    Ok(flow)
}

/// Finalize `sess` after axis iteration finishes, flushing snapshots and invoking continuations.
#[inline]
pub(super) fn finish_axis<Owner, T>(
    session: &mut MatcherSessionService<'_, Owner, T>,
    run: &mut VmRun<'_, '_, T::Node>,
    sess: &AxisSession,
    step_res: AxisStep,
) -> Result<MatchFlow, WalkError>
where
    Owner: MatcherServicePort,
    T: SyntaxTreeServicePort,
{
    cache::anc_counts_restore(
        &mut session.state.anc_query_counts,
        &mut session.state.anc_query_save,
        sess.saved_anc_counts,
    );
    if sess.key_pushed == Flag::Raised {
        drop(session.state.key_stack.pop());
    }
    if step_res == AxisStep::PropagateStop {
        session.state.snap_slots.truncate(sess.snap_base_slots.0);
        session.state.snap_ends.truncate(sess.snap_base_ends.0);
        if sess.snap_base_slots.0 == 0 {
            session.state.anc_pool.truncate(sess.saved_anc_pool.0);
        }
        return Ok(MatchFlow::Stop);
    }
    if step_res == AxisStep::Abort {
        session.state.snap_slots.truncate(sess.snap_base_slots.0);
        session.state.snap_ends.truncate(sess.snap_base_ends.0);
        if sess.snap_base_slots.0 == 0 {
            session.state.anc_pool.truncate(sess.saved_anc_pool.0);
        }
        return Ok(MatchFlow::Continue);
    }
    match sess.exec {
        AxisExec::StreamExists | AxisExec::StreamFirst => Ok(MatchFlow::Continue),
        AxisExec::ProbeExists => {
            if sess.cand_count.0 > 0 {
                dispatch::exec_ops(session, run, sess.cont_pc)
            } else {
                Ok(MatchFlow::Continue)
            }
        }
        AxisExec::ProbeAbsent => {
            if sess.cand_count.0 == 0 {
                dispatch::exec_ops(session, run, sess.cont_pc)
            } else {
                Ok(MatchFlow::Continue)
            }
        }
        AxisExec::ProbeCount(limit) => {
            if count_equals(sess.cand_count.0, limit) == Flag::Raised {
                dispatch::exec_ops(session, run, sess.cont_pc)
            } else {
                Ok(MatchFlow::Continue)
            }
        }
        AxisExec::ProbeMoreThan(limit) => {
            if count_exceeds(sess.cand_count.0, limit) == Flag::Raised {
                dispatch::exec_ops(session, run, sess.cont_pc)
            } else {
                Ok(MatchFlow::Continue)
            }
        }
        AxisExec::CollectLast | AxisExec::CollectCount(_) | AxisExec::CollectMoreThan(_) => {
            finish_axis_collect(session, run, sess)
        }
    }
}
