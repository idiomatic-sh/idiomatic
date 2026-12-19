//! Temporarily borrow the executing frame for set operations.
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::operator_catalog::collections::operators::union::types::UnionSource;
use crate::operator_catalog::types::{AntijoinArguments, AsOfArguments, OrderedMatchArguments};
use ryo_table::table::types::RowHit;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
/// Bind a single live frame to the worker's selected ordered and set kernels.
pub trait OrderedSetsBindingServicePort {
    /// Base, literal and union publication selected with the set policy.
    type Outputs: OutputBindingServicePort;
    /// Use the same output implementation for ordinary and restricted runs.
    fn outputs(&self) -> &Self::Outputs;
    /// Policy retained before any frame is opened.
    type Policy;
    /// Keep the same caller choice when the operation resumes.
    fn set_policy(&self) -> &Self::Policy;
    /// Borrow exactly one evaluation when the session is constructed.
    type Session<'scan, 'frame, D, S, P, R>: OrderedSetsServicePort<'scan, 'frame, S>
        + From<(
            &'scan Self::Policy,
            &'scan mut Evaluation<'frame, D, S, P, R>,
        )> + 'scan
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    /// Borrow one evaluation and two input readers for set membership and antijoin publication.
    type PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>: OrderedPairSetsServicePort<S>
        + From<(
            &'scan Self::Policy,
            (
                &'scan mut Evaluation<'frame, D, S, P, R>,
                &'scan S::Reader<'l>,
                &'scan S::Reader<'r>,
            ),
        )> + 'scan
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        'r: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    /// Borrow one evaluation and two readers sharing a lifetime for ordered pairing operators.
    type AlignedSession<'scan, 'frame, 'a, D, S, P, R>: OrderedAlignedSetsServicePort<S>
        + From<(
            &'scan Self::Policy,
            (
                &'scan mut Evaluation<'frame, D, S, P, R>,
                &'scan S::Reader<'a>,
                &'scan S::Reader<'a>,
            ),
        )> + 'scan
    where
        Self: 'scan,
        'frame: 'scan,
        'a: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    /// Borrow one evaluation and its left reader for completing an owned restricted antijoin.
    type AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>: OrderedAntiOwnedServicePort<S>
        + From<(
            &'scan Self::Policy,
            (
                &'scan mut Evaluation<'frame, D, S, P, R>,
                &'scan S::Reader<'l>,
            ),
        )> + 'scan
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    /// Lend the selected set policy to a union while its ordered readers are live.
    type UnionSession<'scan, 'frame, 'table, D, S, P, R>: OrderedUnionServicePort
        + From<(
            &'scan Self::Policy,
            (
                &'scan mut Evaluation<'frame, D, S, P, R>,
                &'scan [UnionSource<S::Reader<'table>>],
            ),
        )> + 'scan
    where
        Self: 'scan,
        'table: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'table,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

/// A union retains the authored ordinals and readers chosen by the executing worker.
pub trait OrderedUnionServicePort {
    /// Publish the first occurrence of each aligned row in input order.
    ///
    /// # Errors
    /// Returns a fault if the recipe or prepared output does not match the union.
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault>;
}

/// Run two-reader set operators over left and right readers bound at session construction.
pub trait OrderedPairSetsServicePort<S: Tables> {
    /// Finish an antijoin once both left and right readers are bound.
    ///
    /// # Errors
    /// Returns a fault if the input keys or schemas are incompatible.
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault>;
    /// Test left rows for whole-row membership on the right.
    ///
    /// # Errors
    /// Returns a fault if the projected columns do not match the two input layouts.
    fn membership(&mut self, step: &PreparedStep, expected: RowHit) -> Result<(), OperatorFault>;
}

/// Run ordered-pair operators over two readers sharing a single lifetime bound at session construction.
pub trait OrderedAlignedSetsServicePort<S: Tables> {
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers bound at construction.
    ///
    /// # Errors
    /// Returns a fault if the operator or ordered inputs cannot be paired.
    fn run_paired(&mut self, node: &BoundNode) -> Result<(), OperatorFault>;
    /// Pair rows at their nearest eligible positions.
    ///
    /// # Errors
    /// Returns a fault if the ordered keys or input layouts disagree.
    fn as_of(&mut self, node: &BoundNode, arguments: &AsOfArguments) -> Result<(), OperatorFault>;
    /// Publish consumed pairs of ordered input rows.
    ///
    /// # Errors
    /// Returns a fault if the ordering is ambiguous or the input layouts disagree.
    fn ordered_match(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
    ) -> Result<(), OperatorFault>;
}

/// Finish an antijoin against a bound left reader and an owned restricted right table.
pub trait OrderedAntiOwnedServicePort<S: Tables> {
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    ///
    /// # Errors
    /// Returns a fault if the restricted keys or schemas are incompatible.
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        owned: S::Table,
    ) -> Result<(), OperatorFault>;
}
