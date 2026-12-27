//! O(D + K + J) structured break/continue and `try ... finally` jump tracker for `flow_reach`.

use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;
use ryo_language::connection::errors::WalkError;

/// Sentinel index indicating no `TcNode` or end of a `TargetJump` linked list.
pub(super) const NO_NODE: u32 = u32::MAX;

/// Bounded retained capacity for per-body jump tracker scratch buffers.
const SCRATCH_CAP: usize = 64_usize;

/// Kind of structured jump target on the active break/continue stack.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetKind {
    /// Loop statement (`while`, `do-while`, `for`, `for-in`, `for-of`).
    Loop,
    /// `switch` statement (accepts unlabeled `break`, not `continue`).
    Switch,
    /// Labeled non-loop/non-switch statement (accepts only matching labeled `break`).
    Label,
}

/// Outcome of popping one structured jump target frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TargetOutcome {
    /// Whether a reachable `break` exited this target without being overridden by `finally`.
    pub broke: Flag,
    /// Whether a reachable `continue` re-entered this loop without being overridden by `finally`.
    pub continued: Flag,
    /// Whether a `switch` target saw a `default:` clause.
    pub has_default: Flag,
}

/// Which guarded-jump linked list on `TargetFrame` is being appended to.
#[derive(Clone, Copy)]
enum JumpSlot {
    /// Guarded `break` jump list (`TargetFrame::broke_head`).
    Break,
    /// Guarded `continue` jump list (`TargetFrame::continued_head`).
    Continue,
}

/// Unified single-loop state for checking guarded jump survival with path compression.
enum GuardWalkState {
    /// Inspect the next tentative jump node in the target's linked list.
    NextJump(u32),
    /// Walk `TcNode::parent` pointers until reaching an un-survived root or `NO_NODE`.
    FindRoot {
        /// Remaining tentative jump list after this jump.
        next_jump: u32,
        /// Starting `TcNode` for path compression.
        start: u32,
        /// Current `TcNode` cursor.
        cur: u32,
    },
    /// Compress `TcNode::parent` pointers from `walk` up to `root`.
    Compress {
        /// Remaining tentative jump list after this jump.
        next_jump: u32,
        /// Current `TcNode` being compressed.
        walk: u32,
        /// Target root `TcNode` (`NO_NODE` if all guards survived).
        root: u32,
        /// Whether this tentative jump survived all enclosing `finally` blocks.
        survived: Flag,
    },
}

/// Whether a jump target lies outside an active `try ... finally` guard.
#[derive(Clone, Copy)]
enum GuardedTc {
    /// No enclosing `try ... finally` intercepts jumps to this target.
    None,
    /// Active `TcNode` guard intercepting jumps to this target.
    Guarded(u32),
}

/// Optional label name on a `break` or `continue` statement.
#[derive(Clone, Copy)]
pub(super) enum TargetLabel<'a> {
    /// Unlabeled `break` or `continue`.
    None,
    /// Labeled `break name` or `continue name`.
    Named(&'a str),
}

/// Resolution status of one `try ... finally` block's `try`/`catch` phase.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TcStatus {
    /// Still executing `try`, `catch`, or `finally`.
    Pending,
    /// `finally` completed normally (`try`/`catch` jumps propagate).
    Survived,
    /// `finally` completed abruptly (`try`/`catch` jumps were overridden).
    Killed,
}

/// One `try`-with-`finally` guard node in the path-compressed survival forest.
#[derive(Clone, Copy)]
struct TcNode {
    /// Enclosing `open_tc` node when this `try` began (`NO_NODE` if outermost).
    parent: u32,
    /// `targets.len()` at entry to this `try`; only jumps to `idx < base_target_len` can be killed.
    base_target_len: u32,
    /// Finalized or pending survival outcome of this `try`'s `finally` clause.
    status: TcStatus,
}

/// One tentative jump to an outer `TargetFrame` guarded by an enclosing `try ... finally`.
#[derive(Clone, Copy)]
struct TargetJump {
    /// Innermost `TcNode` active when this jump executed.
    tc_id: u32,
    /// Next entry in the target's singly-linked tentative jump list (`NO_NODE` at end).
    next: u32,
}

/// Prior target binding displaced when shadowing an active label name.
#[derive(Clone, Copy)]
enum PrevLabelTarget {
    /// Label name was not previously bound on the active stack.
    Absent,
    /// Label name previously mapped to `usize` in `JumpTracker::targets`.
    Bound(usize),
}

/// Active enclosing jump target frame for structured `break`/`continue` tracking.
#[derive(Clone, Copy)]
struct TargetFrame {
    /// Start index in `JumpTracker::label_names` for labels attached to this target.
    labels_start: usize,
    /// Target construct category.
    kind: TargetKind,
    /// Whether an unguarded reachable `break` exited this target.
    broke: Flag,
    /// Head of tentative `break` jumps guarded by inner `try ... finally` blocks (`NO_NODE` = empty).
    broke_head: u32,
    /// Whether an unguarded reachable `continue` re-entered this loop.
    continued: Flag,
    /// Head of tentative `continue` jumps guarded by inner `try ... finally` blocks (`NO_NODE` = empty).
    continued_head: u32,
    /// Whether a `switch` target saw a `default:` clause.
    has_default: Flag,
}

/// Sparse O(1)-per-target/guard jump tracker replacing quadratic `try ... finally` target snapshots.
pub(super) struct JumpTracker<'a> {
    /// Active jump targets inside the current function/program body.
    targets: Vec<TargetFrame>,
    /// Undo stack of active `(label_name, previous_target_idx)` entries bound to `targets`.
    label_names: Vec<(&'a str, PrevLabelTarget)>,
    /// O(1) lookup from active label name to its owning index in `targets`.
    label_map: FxHashMap<&'a str, usize>,
    /// Indices of active `Loop | Switch` frames for O(1) unlabeled `break`.
    nearest_breakable: Vec<usize>,
    /// Indices of active `Loop` frames for O(1) unlabeled `continue`.
    nearest_loop: Vec<usize>,
    /// Stack of open `try`/`catch` `TcNode` indices whose `finally` has not started yet.
    open_tc: Vec<u32>,
    /// Flat arena of `TcNode`s for the current body (O(K) memory, path-compressed on lookup).
    tc_nodes: Vec<TcNode>,
    /// Flat pool of tentative guarded jumps for the current body (O(J) memory).
    target_jumps: Vec<TargetJump>,
}

impl<'a> JumpTracker<'a> {
    /// Construct an empty jump tracker with zero heap allocations.
    pub(super) fn empty() -> Self {
        Self {
            targets: Vec::new(),
            label_names: Vec::new(),
            label_map: FxHashMap::with_hasher(FxBuildHasher),
            nearest_breakable: Vec::new(),
            nearest_loop: Vec::new(),
            open_tc: Vec::new(),
            tc_nodes: Vec::new(),
            target_jumps: Vec::new(),
        }
    }

    /// Clear and bound all per-body scratch buffers before starting a new body slice.
    pub(super) fn reset(&mut self) {
        self.targets.clear();
        if self.targets.capacity() > SCRATCH_CAP {
            self.targets.shrink_to(SCRATCH_CAP);
        }
        self.label_names.clear();
        if self.label_names.capacity() > SCRATCH_CAP {
            self.label_names.shrink_to(SCRATCH_CAP);
        }
        self.label_map.clear();
        if self.label_map.capacity() > SCRATCH_CAP {
            self.label_map.shrink_to(SCRATCH_CAP);
        }
        self.nearest_breakable.clear();
        if self.nearest_breakable.capacity() > SCRATCH_CAP {
            self.nearest_breakable.shrink_to(SCRATCH_CAP);
        }
        self.nearest_loop.clear();
        if self.nearest_loop.capacity() > SCRATCH_CAP {
            self.nearest_loop.shrink_to(SCRATCH_CAP);
        }
        self.open_tc.clear();
        if self.open_tc.capacity() > SCRATCH_CAP {
            self.open_tc.shrink_to(SCRATCH_CAP);
        }
        self.tc_nodes.clear();
        if self.tc_nodes.capacity() > SCRATCH_CAP {
            self.tc_nodes.shrink_to(SCRATCH_CAP);
        }
        self.target_jumps.clear();
        if self.target_jumps.capacity() > SCRATCH_CAP {
            self.target_jumps.shrink_to(SCRATCH_CAP);
        }
    }

    /// Current start mark in `label_names` for attaching zero or more contiguous labels.
    #[inline]
    pub(super) fn label_mark(&self) -> usize {
        self.label_names.len()
    }

    /// Queue one contiguous label name prior to calling `push_target`.
    #[inline]
    pub(super) fn push_label_name(&mut self, name: &'a str) {
        self.label_names.push((name, PrevLabelTarget::Absent));
    }

    /// Push a new jump target frame owning `label_names[labels_start..]`.
    pub(super) fn push_target(&mut self, kind: TargetKind, labels_start: usize) {
        let target_idx = self.targets.len();
        for slot in self.label_names.iter_mut().skip(labels_start) {
            slot.1 = match self.label_map.insert(slot.0, target_idx) {
                Some(prev) => PrevLabelTarget::Bound(prev),
                None => PrevLabelTarget::Absent,
            };
        }
        if matches!(kind, TargetKind::Loop | TargetKind::Switch) {
            self.nearest_breakable.push(target_idx);
        }
        if kind == TargetKind::Loop {
            self.nearest_loop.push(target_idx);
        }
        self.targets.push(TargetFrame {
            labels_start,
            kind,
            broke: Flag::Lowered,
            broke_head: NO_NODE,
            continued: Flag::Lowered,
            continued_head: NO_NODE,
            has_default: Flag::Lowered,
        });
    }

    /// Mark the innermost active `switch` target frame as having a `default:` clause.
    #[inline]
    pub(super) fn mark_switch_default(&mut self) -> Result<(), WalkError> {
        let Some(frame) = self.targets.last_mut() else {
            return Err(WalkError::Library);
        };
        frame.has_default = Flag::Raised;
        Ok(())
    }

    /// Open a `TcNode` guard for a `try ... finally` statement in O(1) time.
    pub(super) fn open_try_guard(&mut self) -> Result<u32, WalkError> {
        let Ok(tc_id) = u32::try_from(self.tc_nodes.len()) else {
            return Err(WalkError::Library);
        };
        if tc_id == NO_NODE {
            return Err(WalkError::Library);
        }
        let parent = self.open_tc.last().copied().unwrap_or(NO_NODE);
        let Ok(base_target_len) = u32::try_from(self.targets.len()) else {
            return Err(WalkError::Library);
        };
        self.tc_nodes.push(TcNode {
            parent,
            base_target_len,
            status: TcStatus::Pending,
        });
        self.open_tc.push(tc_id);
        Ok(tc_id)
    }

    /// Leave the `try`/`catch` phase of `tc_id` upon entering its `finally` block.
    #[inline]
    pub(super) fn enter_finally_guard(&mut self, tc_id: u32) -> Result<(), WalkError> {
        if tc_id == NO_NODE || self.open_tc.last().copied() != Some(tc_id) {
            return Err(WalkError::Library);
        }
        self.open_tc.truncate(self.open_tc.len().saturating_sub(1));
        if self.open_tc.capacity() > SCRATCH_CAP {
            self.open_tc.shrink_to(SCRATCH_CAP);
        }
        Ok(())
    }

    /// Record `status` on `tc_id` once its `finally` block completes.
    #[inline]
    fn set_finally_status(&mut self, tc_id: u32, status: TcStatus) -> Result<(), WalkError> {
        let Ok(idx) = usize::try_from(tc_id) else {
            return Err(WalkError::Library);
        };
        let Some(node) = self.tc_nodes.get_mut(idx) else {
            return Err(WalkError::Library);
        };
        node.status = status;
        Ok(())
    }

    /// Finalize `tc_id` as survived when its `finally` block completes normally.
    #[inline]
    pub(super) fn finish_finally_normal(&mut self, tc_id: u32) -> Result<(), WalkError> {
        self.set_finally_status(tc_id, TcStatus::Survived)
    }

    /// Finalize `tc_id` as killed when its `finally` block completes abruptly.
    #[inline]
    pub(super) fn finish_finally_abrupt(&mut self, tc_id: u32) -> Result<(), WalkError> {
        self.set_finally_status(tc_id, TcStatus::Killed)
    }

    /// Whether any tentative guarded jump in the chain rooted at `head` survived all inner `finally` blocks.
    fn has_surviving_guarded_jump(&mut self, head: u32) -> Result<Flag, WalkError> {
        let mut state = GuardWalkState::NextJump(head);
        loop {
            match state {
                GuardWalkState::NextJump(cur) => {
                    if cur == NO_NODE {
                        return Ok(Flag::Lowered);
                    }
                    let Ok(idx) = usize::try_from(cur) else {
                        return Err(WalkError::Library);
                    };
                    let Some(&jump) = self.target_jumps.get(idx) else {
                        return Err(WalkError::Library);
                    };
                    state = GuardWalkState::FindRoot {
                        next_jump: jump.next,
                        start: jump.tc_id,
                        cur: jump.tc_id,
                    };
                }
                GuardWalkState::FindRoot {
                    next_jump,
                    start,
                    cur,
                } => {
                    if cur == NO_NODE {
                        state = GuardWalkState::Compress {
                            next_jump,
                            walk: start,
                            root: NO_NODE,
                            survived: Flag::Raised,
                        };
                        continue;
                    }
                    let Ok(idx) = usize::try_from(cur) else {
                        return Err(WalkError::Library);
                    };
                    let Some(&node) = self.tc_nodes.get(idx) else {
                        return Err(WalkError::Library);
                    };
                    if node.status == TcStatus::Survived {
                        state = GuardWalkState::FindRoot {
                            next_jump,
                            start,
                            cur: node.parent,
                        };
                    } else {
                        let survived = if node.status == TcStatus::Killed {
                            Flag::Lowered
                        } else {
                            Flag::Raised
                        };
                        state = GuardWalkState::Compress {
                            next_jump,
                            walk: start,
                            root: cur,
                            survived,
                        };
                    }
                }
                GuardWalkState::Compress {
                    next_jump,
                    walk,
                    root,
                    survived,
                } => {
                    if walk == root {
                        if survived == Flag::Raised {
                            return Ok(Flag::Raised);
                        }
                        state = GuardWalkState::NextJump(next_jump);
                        continue;
                    }
                    let Ok(idx) = usize::try_from(walk) else {
                        return Err(WalkError::Library);
                    };
                    let Some(node) = self.tc_nodes.get_mut(idx) else {
                        return Err(WalkError::Library);
                    };
                    if node.status != TcStatus::Survived {
                        if survived == Flag::Raised {
                            return Ok(Flag::Raised);
                        }
                        state = GuardWalkState::NextJump(next_jump);
                        continue;
                    }
                    let next = node.parent;
                    node.parent = root;
                    state = GuardWalkState::Compress {
                        next_jump,
                        walk: next,
                        root,
                        survived,
                    };
                }
            }
        }
    }

    /// Pop the innermost target frame, unbind its labels, and return its resolved `TargetOutcome`.
    pub(super) fn pop_target(&mut self) -> Result<TargetOutcome, WalkError> {
        let Some(frame) = self.targets.pop() else {
            return Err(WalkError::Library);
        };
        let target_idx = self.targets.len();
        if matches!(frame.kind, TargetKind::Loop | TargetKind::Switch)
            && self.nearest_breakable.last().copied() == Some(target_idx)
        {
            self.nearest_breakable
                .truncate(self.nearest_breakable.len().saturating_sub(1));
            if self.nearest_breakable.capacity() > SCRATCH_CAP {
                self.nearest_breakable.shrink_to(SCRATCH_CAP);
            }
        }
        if frame.kind == TargetKind::Loop && self.nearest_loop.last().copied() == Some(target_idx) {
            self.nearest_loop
                .truncate(self.nearest_loop.len().saturating_sub(1));
            if self.nearest_loop.capacity() > SCRATCH_CAP {
                self.nearest_loop.shrink_to(SCRATCH_CAP);
            }
        }
        for (name, prev) in self.label_names.drain(frame.labels_start..).rev() {
            match prev {
                PrevLabelTarget::Bound(old_idx) => self.label_map.extend([(name, old_idx)]),
                PrevLabelTarget::Absent => if self.label_map.remove(name).is_some() {},
            }
        }
        let broke = if frame.broke == Flag::Raised {
            Flag::Raised
        } else {
            self.has_surviving_guarded_jump(frame.broke_head)?
        };
        let continued = if frame.continued == Flag::Raised {
            Flag::Raised
        } else {
            self.has_surviving_guarded_jump(frame.continued_head)?
        };
        Ok(TargetOutcome {
            broke,
            continued,
            has_default: frame.has_default,
        })
    }

    /// Return the active enclosing `try ... finally` guard if `target_idx` lies outside it.
    fn guarded_tc_for(&self, target_idx: usize) -> Result<GuardedTc, WalkError> {
        let Some(&tc_id) = self.open_tc.last() else {
            return Ok(GuardedTc::None);
        };
        let Ok(idx) = usize::try_from(tc_id) else {
            return Err(WalkError::Library);
        };
        let Some(node) = self.tc_nodes.get(idx) else {
            return Err(WalkError::Library);
        };
        let Ok(base) = usize::try_from(node.base_target_len) else {
            return Err(WalkError::Library);
        };
        if target_idx < base {
            Ok(GuardedTc::Guarded(tc_id))
        } else {
            Ok(GuardedTc::None)
        }
    }

    /// Push `tc_id` onto the target frame's guarded-jump list, deduplicating adjacent repeats.
    fn push_guarded_jump(
        &mut self,
        target_idx: usize,
        slot: JumpSlot,
        tc_id: u32,
    ) -> Result<(), WalkError> {
        let head = {
            let Some(frame) = self.targets.get(target_idx) else {
                return Err(WalkError::Library);
            };
            match slot {
                JumpSlot::Break => frame.broke_head,
                JumpSlot::Continue => frame.continued_head,
            }
        };
        if head != NO_NODE {
            let Ok(idx) = usize::try_from(head) else {
                return Err(WalkError::Library);
            };
            let Some(top) = self.target_jumps.get(idx) else {
                return Err(WalkError::Library);
            };
            if top.tc_id == tc_id {
                return Ok(());
            }
        }
        let Ok(new_idx) = u32::try_from(self.target_jumps.len()) else {
            return Err(WalkError::Library);
        };
        if new_idx == NO_NODE {
            return Err(WalkError::Library);
        }
        self.target_jumps.push(TargetJump { tc_id, next: head });
        let Some(frame) = self.targets.get_mut(target_idx) else {
            return Err(WalkError::Library);
        };
        match slot {
            JumpSlot::Break => frame.broke_head = new_idx,
            JumpSlot::Continue => frame.continued_head = new_idx,
        }
        Ok(())
    }

    /// Record a reachable `break` statement against its matching target frame in O(1) time.
    pub(super) fn record_break(&mut self, label: TargetLabel<'a>) -> Result<(), WalkError> {
        let target_idx = match label {
            TargetLabel::None => self.nearest_breakable.last().copied(),
            TargetLabel::Named(wanted) => self.label_map.get(wanted).copied(),
        };
        let Some(idx) = target_idx else {
            return Ok(());
        };
        let guarded_tc = self.guarded_tc_for(idx)?;
        let already_broke = self.targets.get(idx).ok_or(WalkError::Library)?.broke == Flag::Raised;
        if already_broke {
            return Ok(());
        }
        match guarded_tc {
            GuardedTc::None => {
                self.targets.get_mut(idx).ok_or(WalkError::Library)?.broke = Flag::Raised;
            }
            GuardedTc::Guarded(tc_id) => {
                self.push_guarded_jump(idx, JumpSlot::Break, tc_id)?;
            }
        }
        Ok(())
    }

    /// Record a reachable `continue` statement against its matching enclosing loop frame in O(1) time.
    pub(super) fn record_continue(&mut self, label: TargetLabel<'a>) -> Result<(), WalkError> {
        let target_idx = match label {
            TargetLabel::None => self.nearest_loop.last().copied(),
            TargetLabel::Named(wanted) => self.label_map.get(wanted).copied().filter(|&idx| {
                self.targets
                    .get(idx)
                    .is_some_and(|frame| frame.kind == TargetKind::Loop)
            }),
        };
        let Some(idx) = target_idx else {
            return Ok(());
        };
        let guarded_tc = self.guarded_tc_for(idx)?;
        let already_continued =
            self.targets.get(idx).ok_or(WalkError::Library)?.continued == Flag::Raised;
        if already_continued {
            return Ok(());
        }
        match guarded_tc {
            GuardedTc::None => {
                self.targets
                    .get_mut(idx)
                    .ok_or(WalkError::Library)?
                    .continued = Flag::Raised;
            }
            GuardedTc::Guarded(tc_id) => {
                self.push_guarded_jump(idx, JumpSlot::Continue, tc_id)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{JumpTracker, NO_NODE};
    use ryo_language::connection::errors::WalkError;

    #[test]
    fn jump_tracker_fails_loudly_on_underflow_and_invalid_guard() {
        let mut tracker = JumpTracker::empty();
        assert_eq!(tracker.pop_target(), Err(WalkError::Library));
        assert_eq!(
            tracker.enter_finally_guard(NO_NODE),
            Err(WalkError::Library)
        );
        assert_eq!(tracker.enter_finally_guard(0), Err(WalkError::Library));
        assert_eq!(
            tracker.finish_finally_normal(NO_NODE),
            Err(WalkError::Library)
        );
        assert_eq!(tracker.finish_finally_abrupt(0), Err(WalkError::Library));
    }
}
