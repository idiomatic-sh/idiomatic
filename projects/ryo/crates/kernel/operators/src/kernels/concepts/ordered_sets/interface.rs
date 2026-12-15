//! Ordered-pair and set operations over materialized inputs.

use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::prepare::types::BoundNode;
use crate::run::concepts::resources::interface::Resources;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Run set operators against the current row store.
pub(crate) trait OrderedSetsServicePort {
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
    /// Test left rows for whole-row membership on the right.
    fn membership<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        step: &StepRecipe,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: ryo_table::table::types::RowHit,
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    fn run_paired<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources;
    /// Pair rows at their nearest eligible positions.
    fn as_of<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
    /// Publish consumed pairs of ordered input rows.
    fn ordered_match<'a, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources;
    /// Write the rows encoded in the shared literal recipe.
    fn rows<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
}
