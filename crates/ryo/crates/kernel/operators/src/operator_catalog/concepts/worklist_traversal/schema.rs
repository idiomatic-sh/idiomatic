//! Worker-owned frontier, state changes, and transition emission for a worklist root.
use crate::operator_catalog::concepts::worklist_lattice::schema::{
    Order, StateId, bottom, join_states, state_id,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, CellWord, ColumnRead, RowNumber, TableWrite};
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
struct Transition {
    /// Physical transition in this partition.
    edge: RowNumber,
    /// State actually reached, which can increase on a later visit.
    reached: StateId,
}

/// Reusable state for a root's monotone traversal through the input transitions.
#[derive(Default, Debug)]
pub(crate) struct Traversal {
    /// Current state at each reached vertex.
    held: rustc_hash::FxHashMap<CellWord, StateId>,
    /// Vertices to revisit after their state increases.
    queue: VecDeque<Scheduled>,
    /// Transitions already reported for the current root.
    emitted: rustc_hash::FxHashSet<Transition>,
}

/// Begin a root independently of earlier successes and refusals.
pub(crate) fn start(traversal: &mut Traversal, first: RowNumber, origin: CellWord, state: StateId) {
    traversal.held.clear();
    let _: Option<StateId> = traversal.held.insert(origin, state);
    traversal.queue.clear();
    traversal.queue.push_back(Scheduled::Root(first));
    traversal.emitted.clear();
}

/// Take the next vertex in transition discovery order.
pub(crate) fn next(traversal: &mut Traversal) -> Option<Scheduled> {
    traversal.queue.pop_front()
}

/// Every queued vertex has an active state.
pub(crate) fn state(traversal: &Traversal, from: CellWord) -> Result<StateId, OperatorFault> {
    traversal
        .held
        .get(&from)
        .copied()
        .ok_or(OperatorFault::NotALattice)
}

/// Schedule an increased state and report each physical transition at that state once.
pub(crate) fn reach(
    traversal: &mut Traversal,
    lattice: &Order<'_, impl ColumnRead>,
    edge: RowNumber,
    to: CellWord,
    after: CellWord,
) -> Result<Option<StateId>, OperatorFault> {
    let old = traversal.held.entry(to).or_insert(bottom(lattice));
    let reached = join_states(lattice, *old, state_id(lattice, after)?)?;
    if reached != *old {
        *old = reached;
        traversal.queue.push_back(Scheduled::Target(edge));
    }
    Ok(traversal
        .emitted
        .insert(Transition { edge, reached })
        .then_some(reached))
}

/// One output transition, borrowing its partition prefix directly from the input row.
pub(crate) struct Output {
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

/// Forward the original partition columns and the six computed transition fields to the writer.
pub(crate) fn emit(
    writer: &mut impl TableWrite,
    kinds: &[CellKind],
    first: RowNumber,
    keys: &[impl ColumnRead],
    row: &Output,
) {
    let prefix = keys.len();
    crate::kernels::concepts::columns::schema::append(
        writer,
        (prefix + 6).into(),
        |column| {
            let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(&kind) = kinds.get(slot) {
                return kind;
            }
            match slot - prefix {
                0..=2 => row.kinds[0],
                3 => CellKind::Number,
                _ => row.kinds[1],
            }
        },
        |column| {
            let slot = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
            if let Some(cursor) = keys.get(slot) {
                return cursor.at(first);
            }
            match slot - prefix {
                0 => row.origin,
                1 => row.from,
                2 => row.to,
                3 => row.rank,
                4 => row.before,
                _ => row.reached,
            }
        },
    );
}
