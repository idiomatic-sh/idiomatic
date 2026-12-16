//! Manage one root's frontier and suppress repeated physical transitions.
use super::schema::Scheduled;
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use ryo_table::table::types::{CellWord, RowNumber};

/// The reusable monotone frontier of one root.
pub(crate) trait WorklistTraversalServicePort {
    /// Clear earlier results and seed the first vertex.
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId);
    /// Take the next vertex in discovery order.
    fn next(&mut self) -> Option<Scheduled>;
    /// Read the state held at this vertex, if visited.
    fn state(&self, from: CellWord) -> Option<StateId>;
    /// Record an already joined state and return it only for a new physical transition.
    fn reach(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Option<StateId>;
}
