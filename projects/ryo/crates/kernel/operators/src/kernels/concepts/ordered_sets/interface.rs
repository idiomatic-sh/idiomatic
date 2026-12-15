//! Ordered-pair and set operations over materialized inputs.
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::prepare::types::BoundNode;
use ryo_table::table::types::RowHit;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Run set operators against the current row store.
pub(crate) trait OrderedSetsServicePort<'scope, 'frame, S: Tables> {
    /// Combine two or more non-empty inputs with aligned column names in a single deduplicating pass.
    fn union_many(
        &mut self,
        node: &BoundNode,
        step: &StepRecipe,
        sources: &[UnionSource<S::Reader<'_>>],
    ) -> Result<(), OperatorFault>;
    /// Finish an antijoin once both left and right readers are available.
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &impl TableRead,
        right: &impl TableRead,
        right_table: Option<&S::Table>,
    ) -> Result<(), OperatorFault>;
    /// Test left rows for whole-row membership on the right.
    fn membership(
        &mut self,
        step: &StepRecipe,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: RowHit,
    ) -> Result<(), OperatorFault>;
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    fn run_paired<'a>(
        &mut self,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Pair rows at their nearest eligible positions.
    fn as_of<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Publish consumed pairs of ordered input rows.
    fn ordered_match<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Write the rows encoded in the shared literal recipe.
    fn rows(&mut self, step: &StepRecipe) -> Result<(), OperatorFault>;
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault>;
}
