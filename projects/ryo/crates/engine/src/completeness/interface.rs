//! Propagate uncertain answers over the worker's selected graph.
use super::types::IncompleteRead;
use crate::scan::concepts::file_visit::types::{GroupKey, PreparedGroup};
use crate::scan::concepts::outcomes::types::PartialRead;
use crate::scan::concepts::rule_dispatch::types::RuleLoopContext;
use crate::scan::types::BindingLayout;
use ryo_operators::completeness::interface::CompletenessServicePort as Classifier;
use ryo_operators::file_resources::interface::FileResourcesServicePort as Resources;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort as PlanInputs;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort as Run;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::lower::types::BindingNumber;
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
    fn collect_rule_partials<S, P, O>(
        &self,
        key: GroupKey,
        layout: BindingLayout,
        group: &PreparedGroup,
        binding_num: BindingNumber,
        loop_ctx: &RuleLoopContext<'_, S, P, O>,
    ) -> Vec<PartialRead>
    where
        S: Tables;
}

/// Restrict a worker only for the lifetime of one prepared evaluation.
pub trait RestrictionServicePort<S: Tables> {
    /// Seed absence-sensitive nodes before evaluating a potentially uncertain root.
    ///
    /// # Errors
    /// Propagates the first failed operator demand.
    fn restrict_uncertain(
        self,
        plan: &PreparedProgram,
        root: PlanNodeId,
        incomplete: &[IncompleteRead],
    ) -> Result<(), OperatorFault>;
}
