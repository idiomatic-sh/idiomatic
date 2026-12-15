//! Data contracts for the finite worklist order and its least-upper-bound table.
use ryo_table::table::types::{Count, RowNumber};

/// Dense ordinals index the reflexive, transitive order and its least-upper-bound table.
#[derive(Default, Debug)]
pub(crate) struct Lattice {
    /// Distinct states in ascending numeric order.
    pub states: Vec<BoundRow>,
    /// A row records all states above one lower bound.
    pub above: Vec<Reach>,
    /// Least upper bounds of every ordered pair.
    pub joins: Vec<StateId>,
    /// Number of upper bounds reachable from each state.
    pub counts: Vec<Count>,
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
pub(crate) struct StateId(pub usize);

/// The borrowed columns that supply every state spelling.
pub(crate) struct Bounds<C> {
    /// Original lower states.
    pub lower: C,
    /// Original upper states.
    pub upper: C,
}

/// The validated lattice and the live relation from which its state words resolve.
pub(crate) struct Order<'a, C> {
    /// Borrowed dictionary of finite states.
    pub bounds: Bounds<C>,
    /// Original locations and computed joins for the current run.
    pub lattice: &'a Lattice,
    /// Least state of the validated order.
    pub bottom: StateId,
}

/// Whether the upper state is reachable from the lower state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Reach {
    /// This upper state cannot be reached.
    Absent,
    /// This upper state can be reached.
    Present,
}
