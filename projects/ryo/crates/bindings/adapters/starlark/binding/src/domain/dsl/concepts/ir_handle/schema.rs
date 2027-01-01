//! Stack-safe zero-allocation `Clone`, `Drop`, and handle conversions for persistent `ir_handle` types.

use super::super::ir_ids::types::TickCount;
use super::types::{
    BranchHandle, BranchMetaHandle, GlobScopeHandle, MaterializedQuery, QueryHandle, SelectorStep,
    StarBranch, StarBranchMeta, StarSelector, StepHandle, StepSlot,
};
use core::mem;
use ryo::query::select::{GlobScope, Query};
use std::sync::Arc;

/// Closed borrow of a uniquely owned [`SelectorStep`] inside a [`StepSlot`].
enum InnerSlot<'a> {
    /// Slot is empty or shared (`Arc::strong_count > 1`).
    None,
    /// Slot holds the sole reference to a [`SelectorStep`].
    Node(&'a mut SelectorStep),
}

/// Closed borrow of a [`SelectorStep`]'s owned child slot(s) for zero-allocation iterative `Drop`.
enum StepSlots<'a> {
    /// Root seed step with no child slots.
    Leaf,
    /// Single linear predecessor slot.
    Linear(&'a mut StepSlot),
    /// Predecessor slot plus attached [`BranchHandle`].
    Branch(&'a mut StepSlot, &'a mut BranchHandle),
}

/// Closed outcome of advancing one step during zero-allocation intrusive tree-rotation `Drop`.
enum DrainAdvance {
    /// Current node was drained and freed; continue with its next child `StepSlot`.
    Advance(StepSlot),
    /// Rotated secondary branch child onto the spine; attach `cur` into `rotated.prev` and continue.
    Rotate(StepSlot),
}

impl Drop for StepSlot {
    fn drop(&mut self) {
        let step_slots: fn(&mut SelectorStep) -> StepSlots<'_> = |step| match step {
            SelectorStep::Seed(_) => StepSlots::Leaf,
            SelectorStep::HasBranch { prev, branch }
            | SelectorStep::NoBranch { prev, branch }
            | SelectorStep::CountBranch { prev, branch, .. } => {
                StepSlots::Branch(&mut prev.0, branch)
            }
            SelectorStep::Nav { prev, .. }
            | SelectorStep::Boundary { prev, .. }
            | SelectorStep::Check { prev, .. }
            | SelectorStep::Flow { prev, .. }
            | SelectorStep::Emit { prev, .. }
            | SelectorStep::EmitLine { prev, .. }
            | SelectorStep::EmitFirst { prev, .. }
            | SelectorStep::Keyed { prev, .. }
            | SelectorStep::Span { prev, .. }
            | SelectorStep::FlowVoid { prev, .. }
            | SelectorStep::WithFields { prev, .. }
            | SelectorStep::Suppress { prev, .. } => StepSlots::Linear(&mut prev.0),
        };
        let take_branch = |branch: &mut BranchHandle| {
            Arc::get_mut(&mut branch.0).map_or(Self::Empty, |branch_mut| {
                mem::replace(&mut branch_mut.target.step.0, Self::Empty)
            })
        };
        let get_inner: fn(&mut Self) -> InnerSlot<'_> = |slot| match slot {
            Self::Node(arc) => match Arc::get_mut(arc) {
                Some(inner) => InnerSlot::Node(inner),
                None => InnerSlot::None,
            },
            Self::Empty => InnerSlot::None,
        };
        let InnerSlot::Node(root) = get_inner(self) else {
            return;
        };
        let (mut cur, mut second_root) = match step_slots(root) {
            StepSlots::Leaf => return,
            StepSlots::Linear(slot) => (mem::replace(slot, Self::Empty), Self::Empty),
            StepSlots::Branch(slot, branch) => {
                (mem::replace(slot, Self::Empty), take_branch(branch))
            }
        };
        loop {
            let InnerSlot::Node(inner) = get_inner(&mut cur) else {
                cur = mem::replace(&mut second_root, Self::Empty);
                if matches!(cur, Self::Empty) {
                    break;
                }
                continue;
            };
            let outcome = match step_slots(inner) {
                StepSlots::Leaf => DrainAdvance::Advance(Self::Empty),
                StepSlots::Linear(slot) => DrainAdvance::Advance(mem::replace(slot, Self::Empty)),
                StepSlots::Branch(slot, branch) => {
                    let branch_slot = take_branch(branch);
                    if matches!(*slot, Self::Empty) {
                        DrainAdvance::Advance(branch_slot)
                    } else if matches!(branch_slot, Self::Empty) {
                        DrainAdvance::Advance(mem::replace(slot, Self::Empty))
                    } else {
                        DrainAdvance::Rotate(branch_slot)
                    }
                }
            };
            let mut rotated = match outcome {
                DrainAdvance::Advance(next_slot) => {
                    cur = next_slot;
                    continue;
                }
                DrainAdvance::Rotate(slot) => slot,
            };
            let InnerSlot::Node(b_inner) = get_inner(&mut rotated) else {
                drop(rotated);
                continue;
            };
            let x_slot = match step_slots(b_inner) {
                StepSlots::Leaf => {
                    drop(rotated);
                    continue;
                }
                StepSlots::Linear(b_prev) | StepSlots::Branch(b_prev, _) => {
                    mem::replace(b_prev, Self::Empty)
                }
            };
            if let InnerSlot::Node(cur_re_inner) = get_inner(&mut cur)
                && let StepSlots::Branch(_, branch) = step_slots(cur_re_inner)
                && let Some(branch_mut) = Arc::get_mut(&mut branch.0)
            {
                branch_mut.target.step.0 = x_slot;
            }
            let old_cur = mem::replace(&mut cur, Self::Empty);
            if let InnerSlot::Node(b_re_inner) = get_inner(&mut rotated)
                && let StepSlots::Linear(b_prev) | StepSlots::Branch(b_prev, _) =
                    step_slots(b_re_inner)
            {
                *b_prev = old_cur;
            }
            cur = rotated;
        }
    }
}

impl Clone for StepHandle {
    fn clone(&self) -> Self {
        match &self.0 {
            StepSlot::Empty => Self(StepSlot::Empty),
            StepSlot::Node(arc) => Self(StepSlot::Node(Arc::clone(arc))),
        }
    }
}

impl From<SelectorStep> for StepHandle {
    fn from(step: SelectorStep) -> Self {
        Self(StepSlot::Node(Arc::new(step)))
    }
}

impl Drop for StepHandle {
    fn drop(&mut self) {
        if matches!(self.0, StepSlot::Node(_)) {
            drop(mem::replace(&mut self.0, StepSlot::Empty));
        }
    }
}

impl Drop for SelectorStep {
    fn drop(&mut self) {
        match self {
            Self::Seed(_) => {}
            Self::HasBranch { prev, branch }
            | Self::NoBranch { prev, branch }
            | Self::CountBranch { prev, branch, .. } => {
                if matches!(prev.0, StepSlot::Node(_)) {
                    drop(mem::replace(&mut prev.0, StepSlot::Empty));
                }
                if let Some(branch_mut) = Arc::get_mut(&mut branch.0)
                    && matches!(branch_mut.target.step.0, StepSlot::Node(_))
                {
                    drop(mem::replace(&mut branch_mut.target.step.0, StepSlot::Empty));
                }
            }
            Self::Nav { prev, .. }
            | Self::Boundary { prev, .. }
            | Self::Check { prev, .. }
            | Self::Flow { prev, .. }
            | Self::Emit { prev, .. }
            | Self::EmitLine { prev, .. }
            | Self::EmitFirst { prev, .. }
            | Self::Keyed { prev, .. }
            | Self::Span { prev, .. }
            | Self::FlowVoid { prev, .. }
            | Self::WithFields { prev, .. }
            | Self::Suppress { prev, .. } => {
                if matches!(prev.0, StepSlot::Node(_)) {
                    drop(mem::replace(&mut prev.0, StepSlot::Empty));
                }
            }
        }
    }
}

impl Clone for StarSelector {
    fn clone(&self) -> Self {
        Self {
            step: self.step.clone(),
            stage: self.stage,
            cursor_var: self.cursor_var,
            primary_var: self.primary_var,
            node_count: self.node_count,
            cond_count: self.cond_count,
            field_count: self.field_count,
            payload_bytes: self.payload_bytes,
            step_bytes: self.step_bytes,
        }
    }
}

impl Drop for StarSelector {
    fn drop(&mut self) {
        if matches!(self.step.0, StepSlot::Node(_)) {
            drop(mem::replace(&mut self.step.0, StepSlot::Empty));
        }
    }
}

impl Clone for GlobScopeHandle {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl From<GlobScope> for GlobScopeHandle {
    fn from(scope: GlobScope) -> Self {
        Self(Arc::new(scope))
    }
}

impl AsRef<GlobScope> for GlobScopeHandle {
    fn as_ref(&self) -> &GlobScope {
        self.0.as_ref()
    }
}

impl Clone for BranchMetaHandle {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl From<StarBranchMeta> for BranchMetaHandle {
    fn from(meta: StarBranchMeta) -> Self {
        Self(Arc::new(meta))
    }
}

impl AsRef<StarBranchMeta> for BranchMetaHandle {
    fn as_ref(&self) -> &StarBranchMeta {
        self.0.as_ref()
    }
}

impl Clone for StarBranch {
    fn clone(&self) -> Self {
        Self {
            meta: self.meta.clone(),
            seal: self.seal,
            root_key: self.root_key,
            target: self.target.clone(),
            root_var: self.root_var,
        }
    }
}

impl Drop for StarBranch {
    fn drop(&mut self) {
        if matches!(self.target.step.0, StepSlot::Node(_)) {
            drop(mem::replace(&mut self.target.step.0, StepSlot::Empty));
        }
    }
}

impl Clone for BranchHandle {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl From<StarBranch> for BranchHandle {
    fn from(branch: StarBranch) -> Self {
        Self(Arc::new(branch))
    }
}

impl AsRef<StarBranch> for BranchHandle {
    fn as_ref(&self) -> &StarBranch {
        self.0.as_ref()
    }
}

impl Drop for BranchHandle {
    fn drop(&mut self) {
        if let Some(branch) = Arc::get_mut(&mut self.0)
            && matches!(branch.target.step.0, StepSlot::Node(_))
        {
            drop(mem::replace(&mut branch.target.step.0, StepSlot::Empty));
        }
    }
}

impl PartialEq for QueryHandle {
    fn eq(&self, other: &Self) -> bool {
        self.query == other.query
    }
}

impl Eq for QueryHandle {}

impl Clone for QueryHandle {
    fn clone(&self) -> Self {
        Self {
            query: Arc::clone(&self.query),
            estimated_bytes: self.estimated_bytes,
        }
    }
}

impl From<Query> for QueryHandle {
    fn from(query: Query) -> Self {
        Self {
            query: Arc::new(query),
            estimated_bytes: TickCount(128_usize),
        }
    }
}

impl From<MaterializedQuery> for QueryHandle {
    fn from(built: MaterializedQuery) -> Self {
        Self {
            query: Arc::new(built.query),
            estimated_bytes: built.estimated_bytes,
        }
    }
}

impl From<QueryHandle> for Arc<Query> {
    fn from(handle: QueryHandle) -> Self {
        handle.query
    }
}

impl AsRef<Query> for QueryHandle {
    fn as_ref(&self) -> &Query {
        self.query.as_ref()
    }
}
