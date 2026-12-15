//! Data contracts for worker-owned frontier, state changes, and transition emission.
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::collections::VecDeque;

/// Source location of a scheduled vertex; the worker reads the word from the relation.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Scheduled {
    /// Initial root from the root table.
    Root(RowNumber),
    /// Target reached through this input edge.
    Target(RowNumber),
}

/// One emitted transition. The validated physical edge uniquely fixes its source, prior state and rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Transition {
    /// Physical transition in this partition.
    pub edge: RowNumber,
    /// State actually reached, which can increase on a later visit.
    pub reached: StateId,
}

/// Reusable state for a root's monotone traversal through the input transitions.
#[derive(Default, Debug)]
pub(crate) struct Traversal {
    /// Current state at each reached vertex.
    pub held: FxHashMap<CellWord, StateId>,
    /// Vertices to revisit after their state increases.
    pub queue: VecDeque<Scheduled>,
    /// Transitions already reported for the current root.
    pub emitted: FxHashSet<Transition>,
}

/// One output transition, borrowing its partition prefix directly from the input row.
pub(crate) struct TransitionOutput {
    /// Root vertex of this traversal.
    pub origin: CellWord,
    /// Current edge's source.
    pub from: CellWord,
    /// Current edge's destination.
    pub to: CellWord,
    /// Authored edge ordering cell.
    pub rank: CellWord,
    /// Entering lattice state.
    pub before: CellWord,
    /// State after this transition.
    pub reached: CellWord,
    /// Vertex and state kinds from the two original root columns.
    pub kinds: [CellKind; 2],
}
