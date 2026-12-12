//! Ordered-pair and set operations over materialized inputs.

use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use ryo_table::TableRead;
use ryo_table::Tables;
/// Run set operators against the current row store.
pub(crate) trait SetKernels {
    /// Combine two or more non-empty inputs with aligned column names in a single deduplicating pass.
    fn union_many<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        step: &StepRecipe,
        sources: &[operators::union::types::UnionSource<S::Reader<'_>>],
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
    /// Finish an antijoin once both left and right readers are available.
    fn finish_antijoin<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &impl TableRead,
        right: &impl TableRead,
        right_table: Option<&S::Table>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: crate::run::interface::PlanInputs<S>;
}
