//! Runtime scope-enter/leave evaluation for hoisted closed ancestor guards in `WalkPassReader`.

use super::{WalkPassReader, WalkPassService};
use crate::direct_match::concepts::decision_dag::interface::DecisionDagSessionServicePort;
use crate::direct_match::concepts::matcher::interface::MatcherSessionServicePort;
use crate::direct_match::concepts::matcher::types::{MatchTarget, NodeStep, RootTokenCache};
use crate::direct_match::concepts::screener::interface::ScreenerServicePort;
use crate::direct_match::concepts::token_roots::interface::TokenRootsServicePort;
use crate::direct_match::schema::{
    BitWord, ClauseId, DirectProgramBody, ExecutionObserver, ScopedAncestorGuard,
};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts};
use ryo_language::{Count, Flag};

/// Maximum retained capacity for the scoped-guard unwind stack across files.
const GUARD_UNDO_RETAIN_CAP: usize = 64;

/// Non-generic live scoped-guard computation shared across all tree/observer monomorphizations.
#[inline(never)]
fn compute_live_guards(admitted_bits: &[BitWord], body: &DirectProgramBody) -> (u64, KindMask) {
    if body.scoped_guards.is_empty() {
        return (0, KindMask::EMPTY);
    }
    let mut live_mask = 0_u64;
    for (word_idx, &word) in admitted_bits.iter().enumerate() {
        let mut bits = word.0;
        let base_cid = word_idx << 6_u32;
        while bits != 0 {
            let bit = usize::try_from(bits.trailing_zeros()).unwrap_or(0);
            bits &= bits - 1;
            if let Some(clause) = body.clauses.get(base_cid | bit) {
                live_mask |= clause.scoped_guards.req | clause.scoped_guards.forbid;
            }
        }
    }
    if live_mask == 0 {
        return (0, KindMask::EMPTY);
    }
    let mut trigger_mask = KindMask::EMPTY;
    let mut rem = live_mask;
    while rem != 0 {
        let gid = usize::try_from(rem.trailing_zeros()).unwrap_or(0);
        rem &= rem - 1;
        if let Some(guard) = body.scoped_guards.get(gid) {
            trigger_mask.extend(guard.trigger_kinds.iter().copied());
        }
    }
    (live_mask, trigger_mask)
}

/// Compute the live scoped-guard bitmask and trigger `KindMask` for the current admitted pass.
pub(super) fn prepare_live_guards<Sc, Tr, I, T, O, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
) where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
{
    reader.active_guards = 0;
    reader.guard_depths = [0; 64];
    reader.guard_undo.clear();
    if reader.guard_undo.capacity() > GUARD_UNDO_RETAIN_CAP {
        reader.guard_undo.shrink_to(GUARD_UNDO_RETAIN_CAP);
    }
    reader.guard_hits.clear_bounded(16, 16, 16);
    let active = reader.owner.screener.active_view(&reader.scratch.screener);
    let (live_mask, trigger_mask) =
        compute_live_guards(active.admitted_bits, &reader.input.program.body);
    reader.live_guards_mask = live_mask;
    reader.guard_trigger_mask = trigger_mask;
}

/// Fast O(1) parent/grandparent kind prefilter check before running a guard VM.
#[inline]
fn passes_parent_prefilter<Node>(
    guard: &ScopedAncestorGuard,
    ancestors: &[crate::direct_walk::schema::AncestorFrame<Node>],
) -> Flag {
    if guard.has_parent_mask == Flag::Raised {
        let Some(par) = ancestors.last() else {
            return Flag::Lowered;
        };
        if guard.parent_mask[par.kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    if guard.has_grandparent_mask == Flag::Raised {
        let Some(grand_idx) = ancestors.len().checked_sub(2) else {
            return Flag::Lowered;
        };
        let Some(grand) = ancestors.get(grand_idx) else {
            return Flag::Lowered;
        };
        if guard.grandparent_mask[grand.kind] == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Evaluate all live scoped ancestor guards triggered by `node` before descending into its children.
#[inline(never)]
pub(super) fn enter_scoped_guards<Sc, Tr, I, T, O, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, WalkPassService<Sc, Tr, I>, T, O, MS, TDS>,
    node: T::Node,
    facts: NodeFacts,
    trig_mask: u64,
    next_depth: Count,
) -> Result<(), WalkError>
where
    Sc: ScreenerServicePort,
    Tr: TokenRootsServicePort,
    I: Instruments,
    T: SyntaxTreeServicePort,
    O: ExecutionObserver,
    MS: MatcherSessionServicePort<T::Node>,
    TDS: DecisionDagSessionServicePort<T::Node>,
{
    let guards = &reader.input.program.body.scoped_guards;
    let source = reader.input.source;
    let mut session_begun = Flag::Lowered;
    let mut rem = trig_mask;
    while rem != 0 {
        let gid = usize::try_from(rem.trailing_zeros()).unwrap_or(0);
        rem &= rem - 1;
        let Some(guard) = guards.get(gid) else {
            continue;
        };
        if passes_parent_prefilter(guard, &reader.ancestors) == Flag::Lowered {
            continue;
        }
        if session_begun == Flag::Lowered {
            if !reader.extra_anc.is_empty() {
                reader.extra_anc.clear();
            }
            reader.matcher.begin_node(node, RootTokenCache::Direct);
            session_begun = Flag::Raised;
        }
        reader.guard_hits.clear_bounded(16, 16, 16);
        let mut nstep = NodeStep {
            source,
            line_starts: &mut reader.scratch.line_starts,
            base_ancestors: &reader.ancestors,
            base_anc_counts: &reader.scratch.anc_kind_counts,
            extra_ancestors: &mut reader.extra_anc,
            line_tokens: &[],
        };
        let mut target = MatchTarget {
            step: &mut nstep,
            hits: &mut reader.guard_hits,
        };
        reader
            .matcher
            .match_root(&mut target, ClauseId(0), node, facts, &guard.clause)?;
        if reader.guard_hits.is_empty() == Flag::Lowered {
            let Ok(gid_u8) = u8::try_from(gid) else {
                continue;
            };
            if let Some(depth_slot) = reader.guard_depths.get_mut(gid) {
                *depth_slot = depth_slot.checked_add(1).ok_or(WalkError::Library)?;
            }
            reader.active_guards |= 1_u64 << gid;
            reader.guard_undo.push((next_depth, gid_u8));
        }
    }
    Ok(())
}

/// Unwind any scoped ancestor guards activated at `reader.walk_depth` upon leaving a node.
#[inline]
pub(super) fn leave_scoped_guards<Owner, T, O, MS, TDS>(
    reader: &mut WalkPassReader<'_, '_, Owner, T, O, MS, TDS>,
) where
    T: SyntaxTreeServicePort,
{
    while reader
        .guard_undo
        .last()
        .is_some_and(|&(depth, _)| depth == reader.walk_depth)
    {
        if let Some((_, gid_u8)) = reader.guard_undo.pop() {
            let gid = usize::from(gid_u8);
            if let Some(depth_slot) = reader.guard_depths.get_mut(gid) {
                *depth_slot = depth_slot.saturating_sub(1);
                if *depth_slot == 0 {
                    reader.active_guards &= !(1_u64 << gid);
                }
            }
        }
    }
}
