//! Recipe lifetime and temporary ownership for the selected worker.
use super::interface::WorkerRecipeServicePort;
use crate::compare::types::{
    AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BoundPredicate, Scalar,
};
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope};
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort;
use crate::run::concepts::recipe_session::schema::{RecipeHandle, RecipeLookup};
use crate::run::concepts::writers::interface::{WriterSessionServicePort as _, WritersServicePort};
use crate::run::types::{FileBuffers, NodeTable, Publication, WriterSlot};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Own the observer across short frame borrows.
#[derive(Clone)]
pub(super) struct WorkerRecipeService<I, Y, Frame = ()> {
    /// Selected once by the composition root.
    instruments: I,
    /// Policy for prepared outputs on this worker.
    writers: Y,
    /// Exclusive storage while a recipe session is active.
    frame: Frame,
}
impl<I, Y> AsRef<Y> for WorkerRecipeService<I, Y> {
    fn as_ref(&self) -> &Y {
        &self.writers
    }
}
impl<I: Instruments, Y: WritersServicePort> WorkerRecipeService<I, Y> {
    /// Keep this worker's observer for all recipe sessions.
    pub(super) const fn new(instruments: I, writers: Y) -> Self {
        Self {
            instruments,
            writers,
            frame: (),
        }
    }
}
impl<I: Instruments, Y: WritersServicePort> WorkerRecipeServicePort for WorkerRecipeService<I, Y> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Session<'a, S>
        = WorkerRecipeService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>>
    where
        Self: 'a,
        S: Tables + 'a;
}

impl<'a, I, S, W, Y: WritersServicePort> From<(&'a W, FrameLoan<&'a mut FileBuffers<S>>)>
    for WorkerRecipeService<&'a I, &'a Y, FrameLoan<&'a mut FileBuffers<S>>>
where
    I: Instruments,
    W: WorkerRecipeServicePort<Kit = I> + AsRef<Y>,
    S: Tables,
{
    fn from((worker, frame): (&'a W, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self {
            instruments: worker.observer(),
            writers: worker.as_ref(),
            frame,
        }
    }
}
impl<I: Instruments, Y: WritersServicePort, S: Tables> RecipeSessionServicePort<S>
    for WorkerRecipeService<&I, &Y, FrameLoan<&mut FileBuffers<S>>>
{
    fn cached_recipe(&mut self, id: PlanNodeId, node: &BoundNode) -> RecipeLookup {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::cached_recipe)).into(),
            || {
                let state = &mut self.frame.0.scratch;
                let ordinal = NodeAddress::from(id).0;
                let found = if let Some(shared) = &node.binding
                    && shared.as_ref().as_ref().scope == RecipeScope::Graph
                {
                    Some(Arc::clone(shared))
                } else {
                    state
                        .steps
                        .get(ordinal)
                        .and_then(Option::as_ref)
                        .map(Arc::clone)
                };
                if found.is_some() {
                    let _slot = Y::Session::from((self.writers, FrameLoan::from(&mut self.frame)))
                        .ensure_output_slot(WriterSlot::Output(id), &node.shape);
                }
                match found {
                    Some(step) => RecipeLookup::Hit(RecipeHandle(step)),
                    None => RecipeLookup::Miss,
                }
            },
        )
    }
    fn store_recipe(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        mut step: PreparedStep,
    ) -> Result<RecipeHandle, OperatorFault> {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::store_recipe)).into(),
            || {
                let state = &mut self.frame.0.scratch;
                let ordinal = NodeAddress::from(id).0;
                if let BoundOperation::Select(selection) = &mut step.0.data {
                    retain(&mut selection.condition, &mut state.answers);
                    for value in &mut selection.values {
                        retain(value, &mut state.answers);
                    }
                }
                if state.steps.len() <= ordinal {
                    state.steps.resize_with(ordinal + 1, || None);
                }
                let Some(slot) = state.steps.get_mut(ordinal) else {
                    return Err(OperatorFault::NotRun);
                };
                let bound = Arc::new(step);
                *slot = Some(Arc::clone(&bound));
                let _slot = Y::Session::from((self.writers, FrameLoan::from(&mut self.frame)))
                    .ensure_output_slot(WriterSlot::Output(id), &node.shape);
                Ok(RecipeHandle(bound))
            },
        )
    }
    fn output_rows(&self, output: &Publication<S::Table>) -> RowCount {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::output_rows)).into(),
            || match &output.0 {
                NodeTable::Materialized(value) => self.frame.0.store.read(value.as_ref()).rows(),
                NodeTable::Absent | NodeTable::Empty => 0.into(),
            },
        )
    }
    fn release_temporaries(&mut self, mark: Count) {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::release_temporaries)).into(),
            || {
                let FileBuffers {
                    store,
                    scratch: state,
                    ..
                } = &mut *self.frame.0;
                for owned in state.temporaries.drain(usize::from(mark)..) {
                    store.release(owned);
                }
            },
        );
    }
}

/// Allocate lock-free answer page slots for the regex/glob predicates in one worker’s private expression.
fn retain(expr: &mut Scalar, bank: &mut AnswerBank) {
    match expr {
        Scalar::Test(test, subject, scope) => {
            if matches!(
                test.as_ref(),
                BoundPredicate::Regex(_) | BoundPredicate::Globs(_)
            ) {
                let slot = AnswerSlot(bank.matchers.len());
                bank.matchers.push(AnswerPages::default());
                *scope = AnswerScope::Worker(slot);
            }
            retain(subject, bank);
        }
        Scalar::Compare(_, left, right) | Scalar::And(left, right) | Scalar::Or(left, right) => {
            retain(left, bank);
            retain(right, bank);
        }
        Scalar::Member(left, items, _) => {
            retain(left, bank);
            for item in items {
                retain(item, bank);
            }
        }
        Scalar::MemberSet(left, ..) | Scalar::Not(left) => retain(left, bank),
        Scalar::Call(_, operands) | Scalar::RejectedPattern(_, _, operands) => {
            for item in operands {
                retain(item, bank);
            }
        }
        Scalar::Column(..) | Scalar::Value(..) => {}
    }
}
