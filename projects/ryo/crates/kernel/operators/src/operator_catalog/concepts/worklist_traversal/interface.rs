//! Manage one root's frontier and suppress repeated physical transitions.
use super::schema::Scheduled;
use super::schema::Traversal;
use super::schema::{Emission, HeldState};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use ryo_table::table::types::{CellWord, RowNumber};

/// The reusable monotone frontier of one root.
pub trait WorklistTraversalSessionServicePort {
    /// Clear earlier results and seed the first vertex.
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId);
    /// Take the next vertex in discovery order.
    fn next(&mut self) -> Scheduled;
    /// Read the state held at this vertex, if visited.
    fn state(&self, from: CellWord) -> HeldState;
    /// Record an already joined state and return it only for a new physical transition.
    fn record_transition(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Emission;
}

/// Select frontier scheduling once for all worklist scans on this worker.
pub trait WorklistTraversalServicePort: Clone + Send + Sync {
    /// Shared worker selection retained across scans.
    type Policy;
    /// Borrow the configured policy for one scan.
    fn traversal_policy(&self) -> &Self::Policy;
    /// A session borrows only this worker's resources for the current step.
    type Session<'a>: WorklistTraversalSessionServicePort
        + From<(&'a Self::Policy, &'a mut Traversal)>
        + 'a
    where
        Self: 'a;
}
