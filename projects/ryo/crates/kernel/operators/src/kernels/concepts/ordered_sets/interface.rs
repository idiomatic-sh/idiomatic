//! Ordered-pair and set operations over materialized inputs.
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::prepare::types::BoundNode;
use ryo_table::table::types::RowHit;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Run set operators against the current row store.
pub trait OrderedSetsServicePort<'scope, 'frame, S: Tables> {
    /// Bind the already-opened readers to this session until the union is published.
    type Union<'inputs, 'table>: OrderedUnionServicePort
        + From<(&'inputs mut Self, &'inputs [UnionSource<S::Reader<'table>>])>
    where
        Self: 'inputs,
        'table: 'inputs,
        S: 'table;
    /// Finish an antijoin once both left and right readers are available.
    ///
    /// # Errors
    /// Returns a fault if the input keys or schemas are incompatible.
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault>;
    /// Test left rows for whole-row membership on the right.
    ///
    /// # Errors
    /// Returns a fault if the projected columns do not match the two input layouts.
    fn membership(
        &mut self,
        step: &PreparedStep,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: RowHit,
    ) -> Result<(), OperatorFault>;
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    ///
    /// # Errors
    /// Returns a fault if the operator or ordered inputs cannot be paired.
    fn run_paired<'a>(
        &mut self,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Pair rows at their nearest eligible positions.
    ///
    /// # Errors
    /// Returns a fault if the ordered keys or input layouts disagree.
    fn as_of<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Publish consumed pairs of ordered input rows.
    ///
    /// # Errors
    /// Returns a fault if the ordering is ambiguous or the input layouts disagree.
    fn ordered_match<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault>;
    /// Write the rows encoded in the shared literal recipe.
    ///
    /// # Errors
    /// Returns a fault if the recipe contains no literal rows or the output slot is unavailable.
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault>;
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    ///
    /// # Errors
    /// Returns a fault if the restricted keys or schemas are incompatible.
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault>;
}

/// A union retains the authored ordinals and readers chosen by the executing worker.
pub trait OrderedUnionServicePort {
    /// Publish the first occurrence of each aligned row in input order.
    ///
    /// # Errors
    /// Returns a fault if the recipe or prepared output does not match the union.
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault>;
}
