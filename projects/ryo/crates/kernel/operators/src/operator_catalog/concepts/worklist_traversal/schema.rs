//! Data contracts for worker-owned frontier, state changes, and transition emission.
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::{CellWord, RowNumber};
use std::collections::VecDeque;

/// Source location of a scheduled vertex; the worker reads the word from the relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduled {
    /// Initial root from the root table.
    Root(RowNumber),
    /// Target reached through this input edge.
    Target(RowNumber),
    /// No more vertices remain in this root.
    Complete,
}

/// One emitted transition. The validated physical edge uniquely fixes its source, prior state and rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Transition {
    /// Physical transition in this partition.
    pub(crate) edge: RowNumber,
    /// State actually reached, which can increase on a later visit.
    pub(crate) reached: StateId,
}

/// Reusable state for a root's monotone traversal through the input transitions.
#[derive(Default, Debug)]
pub struct Traversal {
    /// Current state at each reached vertex.
    pub(crate) held: FxHashMap<CellWord, StateId>,
    /// Vertices to revisit after their state increases.
    pub(crate) queue: VecDeque<Scheduled>,
    /// Transitions already reported for the current root.
    pub(crate) emitted: FxHashSet<Transition>,
}

/// State remembered for the vertex under the current root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldState {
    /// First visit starts at the least state.
    Unvisited,
    /// Saved join of all earlier visits.
    Known(StateId),
}

/// Distinctness decision for a physical transition and its joined state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emission {
    /// The same edge and joined state have already been reported.
    Duplicate,
    /// Write one transition with this state.
    Emit(StateId),
}
