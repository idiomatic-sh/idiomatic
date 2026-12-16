//! Schedule changed vertices in discovery order and suppress repeated transitions.
use super::interface::WorklistTraversalServicePort;
use super::interface::WorklistTraversalSessionServicePort;
use super::schema::{Emission, HeldState};
use super::schema::{Scheduled, Transition, Traversal};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use instrumentation::Instruments;
use ryo_table::table::types::{CellWord, RowNumber};

/// A configured worker lends its observer to each active traversal session.
#[derive(Clone)]
pub(super) struct WorklistTraversalService<I, A> {
    /// Observer chosen at worker assembly.
    kit: I,
    /// Input borrowed during a scan, empty between scans.
    active: A,
}
impl<I: Instruments> WorklistTraversalService<I, ()> {
    /// Configure this worker before opening its first scan.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, active: () }
    }
}
impl<I: Instruments> WorklistTraversalServicePort for WorklistTraversalService<I, ()> {
    type Policy = I;
    fn traversal_policy(&self) -> &I {
        &self.kit
    }
    type Session<'a>
        = WorklistTraversalService<&'a I, &'a mut Traversal>
    where
        Self: 'a;
}
impl<'a, I: Instruments> From<(&'a I, &'a mut Traversal)>
    for WorklistTraversalService<&'a I, &'a mut Traversal>
{
    fn from((kit, frontier): (&'a I, &'a mut Traversal)) -> Self {
        Self {
            kit,
            active: frontier,
        }
    }
}
impl<'a, I: Instruments> WorklistTraversalSessionServicePort
    for WorklistTraversalService<&'a I, &'a mut Traversal>
{
    fn start(&mut self, first: RowNumber, origin: CellWord, state: StateId) {
        self.kit
            .measure_leaf(concat!(module_path!(), stringify!(::start)).into(), || {
                self.active.held.clear();
                let _: Option<StateId> = self.active.held.insert(origin, state);
                self.active.queue.clear();
                self.active.queue.push_back(Scheduled::Root(first));
                self.active.emitted.clear();
            });
    }
    fn next(&mut self) -> Scheduled {
        self.active.queue.pop_front().unwrap_or(Scheduled::Complete)
    }
    fn state(&self, from: CellWord) -> HeldState {
        self.active
            .held
            .get(&from)
            .copied()
            .map_or(HeldState::Unvisited, HeldState::Known)
    }
    fn record_transition(
        &mut self,
        edge: RowNumber,
        to: CellWord,
        bottom: StateId,
        reached: StateId,
    ) -> Emission {
        let old = self.active.held.entry(to).or_insert(bottom);
        if reached != *old {
            *old = reached;
            self.active.queue.push_back(Scheduled::Target(edge));
        }
        if self.active.emitted.insert(Transition { edge, reached }) {
            Emission::Emit(reached)
        } else {
            Emission::Duplicate
        }
    }
}
