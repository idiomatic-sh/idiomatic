//! Worker recipe caching and installation of completed results.
use super::interface::NodePublicationServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::observation::interface::ObservationServicePort;
use crate::prepare::types::StepScope;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort;
use crate::run::concepts::frame_storage::interface::FrameStorageServicePort as _;
use crate::run::concepts::publication_session::interface::PublicationSessionServicePort;
use crate::run::concepts::worker_recipe::interface::WorkerRecipeServicePort;
use crate::run::schema::SlotReplacement;
use crate::run::types::FileBuffers;
#[cfg(debug_assertions)]
use crate::run::types::FrameColoring;
use crate::run::types::Materialization::{Counted, Unseen};
use crate::run::types::Publication;
use crate::run::types::StopEpoch;
use crate::run::types::{FrameSlot, OperatorsPoint};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Own the recorder that observes frame and constant replacement.
#[derive(Clone)]
pub(super) struct NodePublicationService<I, State> {
    /// Observer shared with the execution that opened this service.
    instruments: I,
    /// The selected recipes at rest, or the borrowed frame during publication.
    state: State,
}
impl<I: Instruments, W: WorkerRecipeServicePort> NodePublicationService<I, W> {
    /// Keep the same observer for constant and file-frame writes.
    pub(super) fn new(instruments: I, recipes: W) -> Self {
        Self {
            instruments,
            state: recipes,
        }
    }
}
impl<I: Instruments, W: WorkerRecipeServicePort> NodePublicationServicePort
    for NodePublicationService<I, W>
{
    type Recipes = W;
    fn recipes(&self) -> &Self::Recipes {
        &self.state
    }
    type Session<'a, S>
        = NodePublicationService<&'a I, FrameLoan<&'a mut FileBuffers<S>>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<I: Instruments, W: WorkerRecipeServicePort> ObservationServicePort
    for NodePublicationService<I, W>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<'a, I, W, S> From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>)>
    for NodePublicationService<&'a I, FrameLoan<&'a mut FileBuffers<S>>>
where
    W: NodePublicationServicePort + ObservationServicePort<Kit = I>,
    S: Tables,
{
    fn from((worker, frame): (&'a W, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self {
            instruments: worker.operation_observer(),
            state: frame,
        }
    }
}
impl<I: Instruments, S: Tables> PublicationSessionServicePort<S>
    for NodePublicationService<&I, FrameLoan<&mut FileBuffers<S>>>
{
    fn install(&mut self, node: PlanNodeId, publication: Publication<S::Table>, scope: StepScope) {
        let buffers = &mut *self.state.0;
        let value = publication.0;
        let kit = self.instruments;
        let point = OperatorsPoint::Install.into();
        let start = kit.enter(point);

        let state = &mut buffers.scratch;
        let overwritten = match scope {
            StepScope::CrossFile => self.replace_constant(node, value),
            StepScope::PerFile => {
                #[cfg(debug_assertions)]
                if matches!(state.coloring, FrameColoring::Colored(_)) {
                    debug_assert!(
                        !state.released_nodes.contains(&node),
                        "writing PlanNodeId({node:?}) after static release in same file"
                    );
                }
                let slot = FrameSlot::from((&state.coloring, &state.protected, node));
                self.replace_frame(slot, node, value)
            }
        };
        if overwritten == SlotReplacement::Overwritten {
            self.clear_known();
        }
        kit.outcome(point, overwritten.into());
        kit.leave(start, &[]);
    }
}

impl<I, S: Tables> FrameAccessServicePort
    for NodePublicationService<&I, FrameLoan<&mut FileBuffers<S>>>
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.state.0
    }
}

impl<W: FrameAccessServicePort> FrameAccountingServicePort for &mut W {
    fn count_run(self, node: PlanNodeId) {
        let state = &mut self.frame_state().scratch;
        let ordinal = NodeAddress::from(node).0;
        let first_run = if let Some(made) = state.made.get_mut(ordinal) {
            std::mem::replace(made, Counted) == Unseen
        } else {
            state.made.resize(ordinal, Unseen);
            state.made.push(Counted);
            true
        };
        if first_run {
            state.counts.nodes_made = (u64::from(state.counts.nodes_made) + 1).into();
        }
        state.counts.step_runs = (u64::from(state.counts.step_runs) + 1).into();
    }

    fn clear_temporary_subgraph(self, nodes: &[PlanNodeId]) {
        for &node in nodes {
            self.release_frame_slot(node);
            let state = &mut self.frame_state().scratch;
            if let Some(known) = state.known.get_mut(NodeAddress::from(node).0) {
                known.epoch = StopEpoch(0);
            }
        }
    }
}
