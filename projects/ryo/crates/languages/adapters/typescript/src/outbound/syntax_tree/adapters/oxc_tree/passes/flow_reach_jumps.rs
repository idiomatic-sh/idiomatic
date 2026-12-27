//! O(D + K + J) structured break/continue and `try ... finally` jump tracker for `flow_reach`.

use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::Flag;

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
}

/// Sparse O(1)-per-target/guard jump tracker replacing quadratic `try ... finally` target snapshots.
pub(super) struct JumpTracker<'a> {
    /// Active jump targets inside the current function/program body.
    targets: Vec<TargetFrame>,
    /// Undo stack of active `(label_name, previous_target_idx)` entries bound to `targets`.
    label_names: Vec<(&'a str, Option<usize>)>,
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
        self.label_names.push((name, None));
    }

    /// Push a new jump target frame owning `label_names[labels_start..]`.
    pub(super) fn push_target(&mut self, kind: TargetKind, labels_start: usize) {
        let target_idx = self.targets.len();
        for slot in self.label_names.iter_mut().skip(labels_start) {
            slot.1 = self.label_map.insert(slot.0, target_idx);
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
        });
    }

    /// Open a `TcNode` guard for a `try ... finally` statement in O(1) time.
    pub(super) fn open_try_guard(&mut self) -> u32 {
        let Ok(tc_id) = u32::try_from(self.tc_nodes.len()) else {
            return NO_NODE;
        };
        if tc_id == NO_NODE {
            return NO_NODE;
        }
        let parent = self.open_tc.last().copied().unwrap_or(NO_NODE);
        let base_target_len = u32::try_from(self.targets.len()).unwrap_or(u32::MAX);
        self.tc_nodes.push(TcNode {
            parent,
            base_target_len,
            status: TcStatus::Pending,
        });
        self.open_tc.push(tc_id);
        tc_id
    }

    /// Leave the `try`/`catch` phase of `tc_id` upon entering its `finally` block.
    #[inline]
    pub(super) fn enter_finally_guard(&mut self, tc_id: u32) {
        if tc_id != NO_NODE && self.open_tc.last().copied() == Some(tc_id) {
            self.open_tc.truncate(self.open_tc.len().saturating_sub(1));
        }
    }

    /// Record `status` on `tc_id` once its `finally` block completes.
    #[inline]
    fn set_finally_status(&mut self, tc_id: u32, status: TcStatus) {
        if let Some(node) = usize::try_from(tc_id)
            .ok()
            .and_then(|idx| self.tc_nodes.get_mut(idx))
        {
            node.status = status;
        }
    }

    /// Finalize `tc_id` as survived when its `finally` block completes normally.
    #[inline]
    pub(super) fn finish_finally_normal(&mut self, tc_id: u32) {
        self.set_finally_status(tc_id, TcStatus::Survived);
    }

    /// Finalize `tc_id` as killed when its `finally` block completes abruptly.
    #[inline]
    pub(super) fn finish_finally_abrupt(&mut self, tc_id: u32) {
        self.set_finally_status(tc_id, TcStatus::Killed);
    }

    /// Resolve whether `start` survived all inner `try ... finally` blocks with path compression.
    fn tc_survived(&mut self, start: u32) -> Flag {
        let mut cur = start;
        let mut root = NO_NODE;
        while let Some(&node) = usize::try_from(cur)
            .ok()
            .and_then(|idx| self.tc_nodes.get(idx))
        {
            if node.status == TcStatus::Survived {
                cur = node.parent;
            } else {
                root = cur;
                break;
            }
        }
        let survived = match usize::try_from(root)
            .ok()
            .and_then(|idx| self.tc_nodes.get(idx))
        {
            Some(node) if node.status == TcStatus::Killed => Flag::Lowered,
            _ => Flag::Raised,
        };
        let mut walk = start;
        while walk != root {
            let Ok(idx) = usize::try_from(walk) else {
                break;
            };
            let Some(node) = self.tc_nodes.get_mut(idx) else {
                break;
            };
            if node.status != TcStatus::Survived {
                break;
            }
            let next = node.parent;
            node.parent = root;
            walk = next;
        }
        survived
    }

    /// Whether any tentative guarded jump in the chain rooted at `head` survived all inner `finally` blocks.
    fn has_surviving_guarded_jump(&mut self, head: u32) -> Flag {
        let mut cur = head;
        while let Some(&jump) = usize::try_from(cur)
            .ok()
            .and_then(|idx| self.target_jumps.get(idx))
        {
            if self.tc_survived(jump.tc_id) == Flag::Raised {
                return Flag::Raised;
            }
            cur = jump.next;
        }
        Flag::Lowered
    }

    /// Pop the innermost target frame, unbind its labels, and return `(broke, continued)`.
    pub(super) fn pop_target(&mut self) -> (Flag, Flag) {
        let Some(frame) = self.targets.pop() else {
            return (Flag::Lowered, Flag::Lowered);
        };
        let target_idx = self.targets.len();
        if matches!(frame.kind, TargetKind::Loop | TargetKind::Switch)
            && self.nearest_breakable.last().copied() == Some(target_idx)
        {
            self.nearest_breakable
                .truncate(self.nearest_breakable.len().saturating_sub(1));
        }
        if frame.kind == TargetKind::Loop && self.nearest_loop.last().copied() == Some(target_idx) {
            self.nearest_loop
                .truncate(self.nearest_loop.len().saturating_sub(1));
        }
        for (name, prev) in self.label_names.drain(frame.labels_start..).rev() {
            match prev {
                Some(old_idx) => self.label_map.extend([(name, old_idx)]),
                None => if self.label_map.remove(name).is_some() {},
            }
        }
        let broke = if frame.broke == Flag::Raised {
            Flag::Raised
        } else {
            self.has_surviving_guarded_jump(frame.broke_head)
        };
        let continued = if frame.continued == Flag::Raised {
            Flag::Raised
        } else {
            self.has_surviving_guarded_jump(frame.continued_head)
        };
        (broke, continued)
    }

    /// Return the active enclosing `try ... finally` guard if `target_idx` lies outside it.
    fn guarded_tc_for(&self, target_idx: usize) -> Option<u32> {
        self.open_tc.last().copied().filter(|&tc_id| {
            usize::try_from(tc_id)
                .ok()
                .and_then(|idx| self.tc_nodes.get(idx))
                .is_some_and(|node| {
                    usize::try_from(node.base_target_len).is_ok_and(|base| target_idx < base)
                })
        })
    }

    /// Push `tc_id` onto the singly-linked guarded-jump list rooted at `head`, deduplicating adjacent repeats.
    fn push_guarded_jump(target_jumps: &mut Vec<TargetJump>, head: &mut u32, tc_id: u32) {
        if usize::try_from(*head)
            .ok()
            .and_then(|idx| target_jumps.get(idx))
            .is_some_and(|top| top.tc_id == tc_id)
        {
            return;
        }
        if let Ok(new_idx) = u32::try_from(target_jumps.len())
            && new_idx != NO_NODE
        {
            target_jumps.push(TargetJump { tc_id, next: *head });
            *head = new_idx;
        }
    }

    /// Record a reachable `break` statement against its matching target frame in O(1) time.
    pub(super) fn record_break(&mut self, label: TargetLabel<'a>) {
        let target_idx = match label {
            TargetLabel::None => self.nearest_breakable.last().copied(),
            TargetLabel::Named(wanted) => self.label_map.get(wanted).copied(),
        };
        let Some(idx) = target_idx else {
            return;
        };
        let guarded_tc = self.guarded_tc_for(idx);
        let Some(frame) = self.targets.get_mut(idx) else {
            return;
        };
        if frame.broke == Flag::Raised {
            return;
        }
        match guarded_tc {
            None => frame.broke = Flag::Raised,
            Some(tc_id) => {
                Self::push_guarded_jump(&mut self.target_jumps, &mut frame.broke_head, tc_id);
            }
        }
    }

    /// Record a reachable `continue` statement against its matching enclosing loop frame in O(1) time.
    pub(super) fn record_continue(&mut self, label: TargetLabel<'a>) {
        let target_idx = match label {
            TargetLabel::None => self.nearest_loop.last().copied(),
            TargetLabel::Named(wanted) => self.label_map.get(wanted).copied().filter(|&idx| {
                self.targets
                    .get(idx)
                    .is_some_and(|frame| frame.kind == TargetKind::Loop)
            }),
        };
        let Some(idx) = target_idx else {
            return;
        };
        let guarded_tc = self.guarded_tc_for(idx);
        let Some(frame) = self.targets.get_mut(idx) else {
            return;
        };
        if frame.continued == Flag::Raised {
            return;
        }
        match guarded_tc {
            None => frame.continued = Flag::Raised,
            Some(tc_id) => {
                Self::push_guarded_jump(&mut self.target_jumps, &mut frame.continued_head, tc_id);
            }
        }
    }
}
