//! Data contracts for the finite worklist order and its least-upper-bound table.
use ryo_table::table::types::{Count, RowNumber};

/// Dense ordinals index the reflexive, transitive order and its least-upper-bound table.
#[derive(Default, Debug)]
pub struct Lattice {
    /// Distinct states in ascending numeric order.
    pub(crate) states: Vec<BoundRow>,
    /// A row records all states above one lower bound.
    pub(crate) above: Vec<Reach>,
    /// Least upper bounds of every ordered pair.
    pub(crate) joins: Vec<StateId>,
    /// Number of upper bounds reachable from each state.
    pub(crate) counts: Vec<Count>,
}

/// An original lower or upper bound. Its word stays in the caller's relation.
#[derive(Debug, Clone, Copy)]
pub(crate) enum BoundRow {
    /// Read the lower column of this input row.
    Lower(RowNumber),
    /// Read the upper column of this input row.
    Upper(RowNumber),
}

/// One state in the validated order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StateId(pub usize);

/// Whether the upper state is reachable from the lower state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Reach {
    /// This upper state cannot be reached.
    Absent,
    /// This upper state can be reached.
    Present,
}

/// Starting point of a successfully validated finite order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatticeOrder {
    /// Both source relations must also be empty.
    Empty,
    /// Every new vertex starts at this least state.
    Bottom(StateId),
}
