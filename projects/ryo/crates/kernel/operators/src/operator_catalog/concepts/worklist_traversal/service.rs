//! Schedule changed vertices in discovery order and suppress repeated transitions.
use super::interface::WorklistTraversalServicePort;
use super::schema::{Scheduled, Transition, Traversal};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use ryo_table::table::types::{CellWord, RowNumber};

/// First-in, first-out traversal over the worker's reusable frontier.
pub(super) struct WorklistTraversalService<'a> {
    /// Per-root state retained until the next root begins.
    frontier: &'a mut Traversal,
}
impl<'a> WorklistTraversalService<'a> {
    /// Borrow the caller's existing storage.
    pub(super) const fn new(frontier: &'a mut Traversal) -> Self {
        Self { frontier }
    }
}

impl WorklistTraversalServicePort for WorklistTraversalService<'_> {
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId) {
        self.frontier.held.clear();
        let _: Option<StateId> = self.frontier.held.insert(origin, state);
        self.frontier.queue.clear();
        self.frontier.queue.push_back(Scheduled::Root(first));
        self.frontier.emitted.clear();
    }
    fn next(&mut self) -> Option<Scheduled> {
        self.frontier.queue.pop_front()
    }
    fn state(&self, from: CellWord) -> Option<StateId> {
        self.frontier.held.get(&from).copied()
    }
    fn reach(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Option<StateId> {
        let old = self.frontier.held.entry(to).or_insert(bottom);
        if reached != *old {
            *old = reached;
            self.frontier.queue.push_back(Scheduled::Target(edge));
        }
        self.frontier
            .emitted
            .insert(Transition { edge, reached })
            .then_some(reached)
    }
}
