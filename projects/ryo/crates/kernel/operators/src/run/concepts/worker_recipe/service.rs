//! Recipe lifetime and temporary ownership for the selected worker.
use super::interface::WorkerRecipeServicePort;
use crate::compare::types::{
    AnswerBank, AnswerPages, AnswerScope, AnswerSlot, BoundPredicate, Scalar,
};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::recipe::types::RecipeScope;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort;
use crate::run::concepts::recipe_session::schema::{RecipeHandle, RecipeLookup};
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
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
pub(super) struct WorkerRecipeService<I> {
    /// Selected once by the composition root.
    instruments: I,
}
impl<I: Instruments> WorkerRecipeService<I> {
    /// Keep this worker's observer for all recipe sessions.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> WorkerRecipeServicePort for WorkerRecipeService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.instruments
    }
    type Session<'a, S>
        = RecipeSessionService<'a, I, S>
    where
        Self: 'a,
        S: Tables + 'a;
}

/// The frame supplies both the selected physical store and its retained state.
pub(super) struct RecipeSessionService<'a, I, S: Tables> {
    /// Observer borrowed from the owner of this session.
    instruments: &'a I,
    /// Exclusive access until this operation returns.
    frame: &'a mut FileBuffers<S>,
}
impl<'a, I: Instruments, S: Tables> RecipeSessionService<'a, I, S> {
    /// Open a recipe session without cloning the worker or its storage.
    pub(super) const fn new(instruments: &'a I, frame: &'a mut FileBuffers<S>) -> Self {
        Self { instruments, frame }
    }
}
impl<'a, I, S, W> From<(&'a W, &'a mut FileBuffers<S>)> for RecipeSessionService<'a, I, S>
where
    I: Instruments,
    W: WorkerRecipeServicePort<Kit = I>,
    S: Tables,
{
    fn from((worker, frame): (&'a W, &'a mut FileBuffers<S>)) -> Self {
        Self::new(worker.observer(), frame)
    }
}
impl<I: Instruments, S: Tables> RecipeSessionServicePort<S> for RecipeSessionService<'_, I, S> {
    fn cached_recipe(&mut self, id: PlanNodeId, node: &BoundNode) -> RecipeLookup {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::cached_recipe)).into(),
            || {
                let FileBuffers {
                    store,
                    scratch: state,
                } = &mut *self.frame;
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
                    let _slot =
                        store.ensure_output_slot(state, WriterSlot::Output(id), &node.shape);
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
                let FileBuffers {
                    store,
                    scratch: state,
                } = &mut *self.frame;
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
                let _slot = store.ensure_output_slot(state, WriterSlot::Output(id), &node.shape);
                Ok(RecipeHandle(bound))
            },
        )
    }
    fn output_rows(&self, output: &Publication<S::Table>) -> RowCount {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::output_rows)).into(),
            || match &output.0 {
                NodeTable::Materialized(value) => self.frame.store.read(value.as_ref()).rows(),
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
                } = &mut *self.frame;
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
