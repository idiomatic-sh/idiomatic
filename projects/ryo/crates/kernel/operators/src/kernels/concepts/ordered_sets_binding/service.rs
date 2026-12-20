//! Execute ordered-pair and set-algebra kernels over already-opened input readers.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::as_of_kernel::interface::AsOfKernelServicePort as _;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::difference_kernel::interface::DifferenceKernelServicePort as _;
use crate::kernels::concepts::intersection_kernel::interface::IntersectionKernelServicePort as _;
use crate::kernels::concepts::ordered_match_kernel::interface::OrderedMatchKernelServicePort as _;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets::types::RightAccess;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::FileDomain;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinContext;
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::collections::operators::ordered_match::types::FileScope;
use crate::operator_catalog::collections::operators::union::types::{UnionColumns, UnionSource};
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::output_binding::interface::RowsOutputServicePort;
use crate::operator_catalog::concepts::output_binding::interface::UnionOutputServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndices;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::AsOfArguments;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::OrderedMatchArguments;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::WriterSessionServicePort as _;
use crate::run::concepts::writers::interface::WritersServicePort;
use crate::run::types::RunPhase;
use instrumentation::Instruments;
use ryo_table::table::types::Count;
use ryo_table::table::types::KeyReach;
use ryo_table::table::types::RowHit;
use ryo_table::{
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

use super::interface::{
    OrderedAlignedSetsServicePort, OrderedAntiOwnedServicePort, OrderedPairSetsServicePort,
    OrderedSetsBindingServicePort, OrderedUnionServicePort,
};
use crate::run::concepts::worker_output::types::WrittenTable;

/// Share one observer between set membership, projection and publication.
#[derive(Clone)]
pub(super) struct OrderedSetPolicies<I, B, W, O> {
    /// Instrument the complete operation.
    kit: I,
    /// Select columns for this factory's reader pairs.
    paired: B,
    /// Caller-selected output policy.
    writers: W,
    /// Composition-root choice of base, literal and union operations.
    outputs: O,
}
/// Own the worker policies between runs and borrow them together during evaluation.
#[derive(Clone)]
pub(super) struct OrderedSetsBindingService<Policy, Frame = ()> {
    /// All collaborators chosen before opening the inputs.
    policy: Policy,
    /// A session borrows an exclusive frame for the duration of publication.
    frame: Frame,
}
impl<
    I: Instruments,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    O: OutputBindingServicePort,
> OrderedSetsBindingService<OrderedSetPolicies<I, B, W, O>>
{
    /// Keep the caller's set observer and paired-column operations.
    pub(super) const fn new(kit: I, paired: B, writers: W, outputs: O) -> Self {
        Self {
            policy: OrderedSetPolicies {
                kit,
                paired,
                writers,
                outputs,
            },
            frame: (),
        }
    }
}
impl<I: Instruments, B, W, O> ObservationServicePort
    for OrderedSetsBindingService<OrderedSetPolicies<I, B, W, O>>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.policy.kit
    }
}
impl<
    I: Instruments,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    O: OutputBindingServicePort,
> OrderedSetsBindingServicePort for OrderedSetsBindingService<OrderedSetPolicies<I, B, W, O>>
{
    type Outputs = O;
    fn outputs(&self) -> &O {
        &self.policy.outputs
    }
    type Policy = OrderedSetPolicies<I, B, W, O>;
    fn set_policy(&self) -> &Self::Policy {
        &self.policy
    }
    type Session<'scan, 'frame, D, S, P, R>
        = OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        &'scan mut Evaluation<'frame, D, S, P, R>,
    >
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type PairSession<'scan, 'frame, 'l, 'r, D, S, P, R>
        = OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'l>,
            &'scan S::Reader<'r>,
        ),
    >
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        'r: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AlignedSession<'scan, 'frame, 'a, D, S, P, R>
        = OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'a>,
            &'scan S::Reader<'a>,
        ),
    >
    where
        Self: 'scan,
        'frame: 'scan,
        'a: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type AntiOwnedSession<'scan, 'frame, 'l, D, S, P, R>
        = OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'l>,
        ),
    >
    where
        Self: 'scan,
        'frame: 'scan,
        'l: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'l,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
    type UnionSession<'scan, 'frame, 'table, D, S, P, R>
        = OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan [UnionSource<S::Reader<'table>>],
        ),
    >
    where
        Self: 'scan,
        'table: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame + 'table,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

/// Both session kinds retain the same policy and account for a single frame binding.
impl<'scan, I: Instruments, B, W, O, Frame> From<(&'scan OrderedSetPolicies<I, B, W, O>, Frame)>
    for OrderedSetsBindingService<&'scan OrderedSetPolicies<I, B, W, O>, Frame>
{
    fn from((policy, frame): (&'scan OrderedSetPolicies<I, B, W, O>, Frame)) -> Self {
        policy.kit.measure_leaf(
            concat!(module_path!(), stringify!(::bind_sets)).into(),
            || Self { policy, frame },
        )
    }
}
impl<'scan, 'frame, I: Instruments, O, B, W, D, S, P, R> OrderedSetsServicePort<'scan, 'frame, S>
    for OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        &'scan mut Evaluation<'frame, D, S, P, R>,
    >
where
    O: OutputBindingServicePort,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    S: Tables + 'frame,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Write the rows encoded in the shared literal recipe.
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        let worker = &self.policy.outputs;
        let run = &mut *self.frame;
        let result = {
            let BoundOperation::Rows(rows) = &step.0.data else {
                return Err(OperatorFault::Unbound);
            };
            let mut out = W::Session::from((&self.policy.writers, FrameLoan(&mut *run.buffers)))
                .writer(run.node, rows.len().into())?;
            <O::Rows as RowsOutputServicePort<_>>::Writer::from((worker.output_policy(), &mut out))
                .write_rows(rows);
            out.finish()
        };
        run.output = run
            .buffers
            .store
            .publish_output(WrittenTable::Materialized(result));
        Ok(())
    }
}

impl<'scan, 'frame, 'a, I: Instruments, O, B, W, D, S, P, R> OrderedAlignedSetsServicePort<S>
    for OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'a>,
            &'scan S::Reader<'a>,
        ),
    >
where
    O: OutputBindingServicePort,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    S: Tables + 'frame + 'a,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
    fn run_paired(&mut self, node: &BoundNode) -> Result<(), OperatorFault> {
        match &node.call {
            Call::AsOf(args) => self.as_of(node, args),
            Call::OrderedMatch(args) => self.ordered_match(node, args),
            Call::Base(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::Union(_)
            | Call::Intersection(_)
            | Call::Difference(_)
            | Call::SubtreeClass(_)
            | Call::OrderedDfs(_)
            | Call::Worklist(_)
            | Call::Axis(_)
            | Call::Capture(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Extend(_)
            | Call::FitsRendered(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Order(_)
            | Call::Prefixes(_)
            | Call::Project(_)
            | Call::Rank(_)
            | Call::RenderSyntax(_)
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => Err(OperatorFault::WrongOperation),
        }
    }

    /// Pair rows at their nearest eligible positions.
    fn as_of(&mut self, node: &BoundNode, arguments: &AsOfArguments) -> Result<(), OperatorFault> {
        let (run, left, right) = (&mut *self.frame.0, self.frame.1, self.frame.2);
        self.policy
            .kit
            .measure_result(concat!(module_path!(), stringify!(::as_of)).into(), || {
                let [left_shape, right_shape] = node.source_shapes.as_slice() else {
                    return Err(OperatorFault::ShapeMismatch);
                };
                let result = {
                    let slot =
                        W::Session::from((&self.policy.writers, FrameLoan(&mut *run.buffers)))
                            .prepared_shape(run.node)?;
                    let prepared = run
                        .buffers
                        .scratch
                        .prepared_shapes
                        .get(slot.0)
                        .ok_or(OperatorFault::NotRun)?;
                    let store = &mut run.buffers.store;
                    let mut out =
                        W::Writer::from((&self.policy.writers, store, prepared, 0.into()));
                    let outcome = B::Pair::from((
                        self.policy.paired.pair_policy(),
                        left,
                        right,
                        [],
                        &mut out,
                    ))
                    .write_as_of(
                        arguments,
                        left_shape,
                        right_shape,
                        run.excluded.map_or(FileScope::All, FileScope::Excluding),
                    );
                    out.finish_lazy(outcome)?
                };
                run.output = run.buffers.store.publish_output(result);
                Ok(())
            })
    }

    /// Publish consumed pairs of ordered input rows.
    fn ordered_match(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
    ) -> Result<(), OperatorFault> {
        let (run, left, right) = (&mut *self.frame.0, self.frame.1, self.frame.2);
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let result = {
            let slot = W::Session::from((&self.policy.writers, FrameLoan(&mut *run.buffers)))
                .prepared_shape(run.node)?;
            let prepared = run
                .buffers
                .scratch
                .prepared_shapes
                .get(slot.0)
                .ok_or(OperatorFault::NotRun)?;
            let store = &mut run.buffers.store;
            let mut out = W::Writer::from((&self.policy.writers, store, prepared, 0.into()));
            let outcome =
                B::Pair::from((self.policy.paired.pair_policy(), left, right, [], &mut out))
                    .write_ordered_match(
                        arguments,
                        left_shape,
                        right_shape,
                        run.resources.symbols(),
                    );
            out.finish_lazy(outcome)?
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }
}

impl<'scan, 'frame, 'l, 'r, I: Instruments, O, B, W, D, S, P, R> OrderedPairSetsServicePort<S>
    for OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'l>,
            &'scan S::Reader<'r>,
        ),
    >
where
    O: OutputBindingServicePort,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    S: Tables + 'frame + 'l + 'r,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Test left rows for whole-row membership on the right.
    fn membership(&mut self, step: &PreparedStep, expected: RowHit) -> Result<(), OperatorFault> {
        let (run, left, right) = (&mut *self.frame.0, self.frame.1, self.frame.2);
        let BoundOperation::Columns(order) = &step.0.data else {
            return Err(OperatorFault::Unbound);
        };
        let result = {
            let slot = W::Session::from((&self.policy.writers, FrameLoan(&mut *run.buffers)))
                .prepared_shape(run.node)?;
            let prepared = run
                .buffers
                .scratch
                .prepared_shapes
                .get(slot.0)
                .ok_or(OperatorFault::NotRun)?;
            let store = &mut run.buffers.store;
            let mut out = W::Writer::from((&self.policy.writers, store, prepared, 0.into()));
            let outcome = {
                let mut pair =
                    B::Pair::from((self.policy.paired.pair_policy(), left, right, [], &mut out));
                match expected {
                    RowHit::Miss => pair.difference(order),
                    RowHit::Hit => pair.intersection(order),
                }
            };
            out.finish_lazy(outcome)?
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }

    /// Finish an antijoin once both left and right readers are bound.
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault> {
        let (run, left, right) = (&mut *self.frame.0, self.frame.1, self.frame.2);
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let (file_domain, phase) = match run.inputs.phase() {
            RunPhase::File(_) => {
                if node.profile.file_domain == FileDomain::SingleFileClean {
                    (FileDomain::SingleFileClean, PairPhase::SingleFileClean)
                } else {
                    (FileDomain::General, PairPhase::SingleFile)
                }
            }
            RunPhase::AfterLastFile(_) => (FileDomain::General, PairPhase::CrossFile),
        };
        if arguments.left_on.len() != arguments.right_on.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        let right_reaches: Vec<KeyReach> = if phase == PairPhase::CrossFile
            && let RightAccess::Table(tbl) = access
            && let Ok(ords) =
                DeclaredFieldIndices::try_from((right_shape, arguments.right_on.as_slice()))
                    .map(Vec::from)
        {
            let store = &run.buffers.store;
            ords.into_iter().map(|col| store.reach(tbl, col)).collect()
        } else {
            Vec::new()
        };
        let slot = W::Session::from((&self.policy.writers, FrameLoan(&mut *run.buffers)))
            .prepared_shape(run.node)?;
        let prepared = run
            .buffers
            .scratch
            .prepared_shapes
            .get(slot.0)
            .ok_or(OperatorFault::NotRun)?;
        let store = &mut run.buffers.store;
        let mut out = W::Writer::from((&self.policy.writers, store, prepared, 0.into()));
        let answer = B::Pair::from((self.policy.paired.pair_policy(), left, right, [], &mut out))
            .antijoin(
                arguments,
                AntijoinShapes {
                    left: left_shape,
                    right: right_shape,
                },
                AntijoinContext {
                    file_domain,
                    phase,
                    right_reaches: &right_reaches,
                },
            );
        let result = out.finish_lazy(answer)?;
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }
}

impl<'scan, 'frame, 'l, I: Instruments, O, B, W, D, S, P, R> OrderedAntiOwnedServicePort<S>
    for OrderedSetsBindingService<
        &'scan OrderedSetPolicies<I, B, W, O>,
        (
            &'scan mut Evaluation<'frame, D, S, P, R>,
            &'scan S::Reader<'l>,
        ),
    >
where
    O: OutputBindingServicePort,
    B: PairedBindingServicePort,
    W: WritersServicePort,
    S: Tables + 'frame + 'l,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        owned: S::Table,
    ) -> Result<(), OperatorFault> {
        let outcome = {
            let right = self.frame.0.buffers.store.read(&owned);
            let mut pair = OrderedSetsBindingService {
                policy: self.policy,
                frame: (&mut *self.frame.0, self.frame.1, &right),
            };
            pair.finish_antijoin(node, args, RightAccess::Table(&owned))
        };
        self.frame.0.buffers.store.release(owned);
        outcome
    }
}

impl<I, B, W, O: OutputBindingServicePort, D, S: Tables, P, R> OrderedUnionServicePort
    for OrderedSetsBindingService<
        &OrderedSetPolicies<I, B, W, O>,
        (
            &mut Evaluation<'_, D, S, P, R>,
            &[UnionSource<S::Reader<'_>>],
        ),
    >
{
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault> {
        let worker = &self.policy.outputs;
        let (run, sources) = self.frame;
        let BoundOperation::Columns(columns) = &step.0.data else {
            return Err(OperatorFault::Unbound);
        };
        let width = Count::from(node.shape.as_ref().len());
        let state = &mut run.buffers.scratch;
        let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
        let Some(prepared) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let result = <O::Union as UnionOutputServicePort<_>>::Writer::from((
            worker.output_policy(),
            &mut run.buffers.store,
            sources,
        ))
        .union(
            prepared,
            UnionColumns::Authored { width, columns },
            &mut state.numbers,
        )?;
        run.output = run
            .buffers
            .store
            .publish_output(WrittenTable::Materialized(result));
        Ok(())
    }
}
