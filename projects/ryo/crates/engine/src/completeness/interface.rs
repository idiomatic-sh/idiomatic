//! Propagate uncertain answers over the worker's selected graph.
use super::types::IncompleteRead;
use super::types::NamedPartial;
use super::types::RulePartials;
use crate::scan::types::PartialRead;
use ryo_operators::completeness::interface::CompletenessServicePort as Classifier;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::file_run::interface::FileSessionServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort as Run;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Project coverage and restricted execution share the worker's absence policy.
pub trait CompletenessServicePort: Classifier {
    /// A single restriction borrowing all dependencies before any node is demanded.
    type Restriction<'a, S, R, Op, Input, Context>: RestrictionServicePort<S>
        + From<(&'a Self, &'a mut R, &'a Op, &'a mut Input, &'a mut Context)>
    where
        Self: 'a,
        S: Tables,
        R: Run<S> + 'a,
        Op: OperatorCatalog + 'a,
        Input: PlanInputs<S> + 'a,
        Context: Resources + 'a;
    /// Collects project-layout and declared named partial reads relevant to one enabled binding.
    ///
    /// Catalog relation partials from `FileFactCache` are NOT pre-attached here; they are attributed
    /// dynamically per binding in `RuleEvalService` only for catalog relations that this binding
    /// actually demands during evaluation, so enabling an unrelated rule cannot alter outcomes.
    fn collect_rule_partials<'a>(
        &self,
        bound: &BoundPrograms,
        binding_num: BindingNumber,
        layout_partials: &[PartialRead],
        named: impl Iterator<Item = NamedPartial<'a>>,
    ) -> RulePartials;
}

/// Restrict a worker only for the lifetime of one prepared evaluation.
pub trait RestrictionServicePort<S: Tables>: SessionServicePort<S> {
    /// Seed absence-sensitive nodes before evaluating a potentially uncertain root.
    ///
    /// # Errors
    /// Propagates the first failed operator demand.
    /// Bound results belong to this program. End the worker request before changing programs.
    fn restrict_uncertain(
        &mut self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
    ) -> Result<(), OperatorFault>;
}

/// Open one measured demand on the current frame.
pub trait SessionServicePort<S: Tables> {
    /// Bind the two file ports to the same selected worker.
    fn session<'a>(&'a mut self) -> impl FileSessionServicePort<Table = S::Table> + 'a
    where
        S: 'a;
}
