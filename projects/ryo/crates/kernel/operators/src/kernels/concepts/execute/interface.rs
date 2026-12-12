//! Methods that dispatch a prepared step to its physical kernels.

use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use ryo_table::Tables;
/// Execute a standard prepared row-kernel step.
pub(crate) trait StandardKernels {
    /// Run a unary operator over its already-opened primary `source` reader and publish its result.
    fn run_unary<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        primary: Option<&S::Reader<'_>>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: PlanInputs<S>,
        R: Resources;
    /// Execute a standard operator over its already-opened `primary` and stack-held `extras` readers.
    fn run_standard<'r, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        primary: Option<&S::Reader<'_>>,
        extras: [Option<S::Reader<'r>>; 3],
    ) -> Result<(), OperatorFault>
    where
        S: Tables + 'r,
        P: PlanInputs<S>,
        R: Resources;
}
