//! Execute a prepared kernel and suspend for any missing input.
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::execute::interface::{
    ExecuteServicePort, ExecuteSessionServicePort as _,
};
use crate::kernels::concepts::execute::schema::{KernelProgress, KernelState, PrimaryCount};
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort as _;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort as _;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::concepts::inputs::schema::ProducerLoan;
use crate::run::concepts::inputs::schema::StorageTable;
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;

use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_plan::interface::AxisPlanServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::concepts::paired_columns::schema::WrittenStep;

use crate::kernels::concepts::keyed::schema::PendingAntiStack;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::{BoundNode, Producer};
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

mod descent;
mod dispatch;
mod inputs;
mod probe;
mod projection;

/// Probe policy selected by the worker's composition root.
type Keyed<O> = <<O as WorkerPoliciesServicePort>::Scans as ScanBindingsServicePort>::Keyed;

/// The same policy checks a candidate and gathers its boundary rows.
type Partitions<O> =
    <<O as WorkerPoliciesServicePort>::Scans as ScanBindingsServicePort>::Partitions;

/// Reader chosen by the unary worker, including when a join drives closure.
type GraphReads<O> = <<<O as WorkerPoliciesServicePort>::Scans as ScanBindingsServicePort>::Unary as UnaryBindingServicePort>::Graph;

/// Standard step executor associated with `O::Policies`.
type Std<O> = <<O as WorkerPoliciesServicePort>::Policies as StepPoliciesServicePort>::Standard;

/// Seeded closure projection executor associated with `O::Policies`.
type Seeded<O> = <<O as WorkerPoliciesServicePort>::Policies as StepPoliciesServicePort>::Seeded;

/// Restricted antijoin/union executor associated with `O::Policies`.
type Restr<O> = <<O as WorkerPoliciesServicePort>::Policies as StepPoliciesServicePort>::Restricted;

/// Active per-step execution binding worker policies to one mutable evaluation frame.
pub(super) struct ExecutionRun<'scope, I, O, Eval, Resolver, Native, Order, Run> {
    /// Observer chosen by the composition root.
    kit: &'scope I,
    /// Worker that owns the invocation.
    owner: &'scope O,
    /// Publish results into the selected worker scope.
    evaluator: &'scope Eval,
    /// Resolve the current input against the active worker.
    resolver: &'scope Resolver,
    /// Probe native indexes before materializing a partner.
    native: &'scope Native,
    /// Determine driving and probe sides from the live relation set.
    order: &'scope Order,
    /// The exact frame entered by the driver.
    run: &'scope mut Run,
}

/// Active projection policy and mutable evaluation frame borrowed before binding source readers.
pub(super) struct ProjectionPolicy<'a, I, O, Eval, Run> {
    /// Observer chosen by the composition root.
    kit: &'a I,
    /// Worker that owns the invocation.
    owner: &'a O,
    /// Publish results into the selected worker scope.
    evaluator: &'a Eval,
    /// The exact frame entered by the driver.
    run: &'a mut Run,
}

/// Active projection session binding opened source readers to the current worker and frame.
pub(super) struct ProjectionRun<'a, I, O, Eval, Run, Readers> {
    /// Observer chosen by the composition root.
    kit: &'a I,
    /// Worker that owns the invocation.
    owner: &'a O,
    /// Publish results into the selected worker scope.
    evaluator: &'a Eval,
    /// The exact frame entered by the driver.
    run: &'a mut Run,
    /// Opened source readers bound for this projection.
    readers: Readers,
}

/// An idle binding owns only its recorder. Each invocation wraps its active execution or projection state.
#[derive(Clone)]
pub(super) struct KernelExecutionService<State>(State);
impl<I: Instruments, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'_, D, Store, P, R>>,
    >
where
    Store: Tables,
{
    /// Resolve the backing `Store::Table` for the primary input of a two-source `Select`, if owned or materialized.
    fn primary_table(&self, node: &BoundNode, kept_ord: SourceOrdinal) -> Option<&Store::Table> {
        if let Some(table) = self.0.run.frame_slots[0].get() {
            return Some(table);
        }
        if let Some(Producer::Node(id)) = node.producers.get(usize::from(kept_ord))
            && let NodeTable::Materialized(table) =
                StorageTable::from((&self.0.run.buffers.scratch, *id)).0
        {
            return Some(table.as_ref());
        }
        None
    }

    /// Return the upstream `PlanNodeId` that must be evaluated before pulling `(owner, ordinal)`,
    /// or `None` if that input is already ready (or is a non-node / lent-relation input).
    fn missing_node(
        &self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
    {
        let Some(bound) = self
            .0
            .run
            .program
            .as_ref()
            .nodes
            .get(NodeAddress::from(owner).0)
        else {
            return Err(OperatorFault::NotRun);
        };
        let Some(&source) = bound.producers.get(usize::from(ordinal)) else {
            return Err(OperatorFault::MissingInput);
        };
        if let Producer::Node(id) = source
            && matches!(
                ProducerLoan::from((
                    self.0.run.program,
                    id,
                    &self.0.run.buffers.scratch,
                    &self.0.run.inputs.phase(),
                )),
                ProducerLoan::Node
            )
            && matches!(
                StorageTable::from((&self.0.run.buffers.scratch, id)).0,
                NodeTable::Absent
            )
        {
            Ok(Some(id))
        } else {
            Ok(None)
        }
    }

    /// Find the first unmaterialized upstream node among `ordinals` for `owner`.
    fn first_missing_node(
        &self,
        owner: PlanNodeId,
        ordinals: impl IntoIterator<Item = SourceOrdinal>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
    {
        for ordinal in ordinals {
            if let Some(id) = self.missing_node(owner, ordinal)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// Check if any extra input of a standard operator requires an upstream node run before opening readers.
    fn missing_standard_node(
        &self,
        node: &BoundNode,
        axis_plan: &mut Option<AxisPlan>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>
    where
        P: PlanInputsServicePort<Store>,
        O: WorkerPoliciesServicePort,
    {
        let primary_nonempty = self
            .0
            .run
            .primary_reader
            .as_ref()
            .is_some_and(|reader| usize::from(reader.rows()) > 0);
        let owner = self.0.run.node;
        match &node.call {
            OperatorCall::Intersection(args) | OperatorCall::Difference(args) => self.missing_node(
                owner,
                WrittenStep::try_from((&args.written_inputs, args.right))?.ordinal,
            ),
            OperatorCall::AsOf(_) | OperatorCall::OrderedMatch(_) | OperatorCall::OrderedDfs(_) => {
                self.missing_node(owner, 1.into())
            }
            OperatorCall::SubtreeClass(_) if primary_nonempty => {
                self.first_missing_node(owner, [1.into(), 2.into(), 3.into()])
            }
            OperatorCall::Worklist(args) => self.first_missing_node(
                owner,
                [
                    WrittenStep::try_from((&args.written_inputs, args.edges))?.ordinal,
                    WrittenStep::try_from((&args.written_inputs, args.lattice))?.ordinal,
                    WrittenStep::try_from((&args.written_inputs, args.from))?.ordinal,
                ],
            ),
            OperatorCall::Axis(_) if !primary_nonempty => {
                *axis_plan = Some(AxisPlan::Empty);
                Ok(None)
            }
            OperatorCall::Axis(args) => {
                if axis_plan.is_none() {
                    let plan = <<O::Scans as ScanBindingsServicePort>::Axis as AxisBindingServicePort>::Plan::<'_, Store, P>::from(
                        (self.0.owner.policies().scans().hierarchy(), &*self.0.run.inputs),
                    );
                    let extent = plan.extent(self.0.run.program, node)?;
                    *axis_plan = Some(match extent {
                        NativeExtent::Own => {
                            AxisPlan::Own(plan.coverage(self.0.run.program, node, args, extent))
                        }
                        NativeExtent::Whole => {
                            AxisPlan::Whole(plan.coverage(self.0.run.program, node, args, extent))
                        }
                        NativeExtent::Filled => AxisPlan::Filled,
                    });
                }
                if matches!(
                    axis_plan,
                    Some(
                        AxisPlan::Own(TreeDomainCoverage::Universal)
                            | AxisPlan::Whole(TreeDomainCoverage::Universal)
                    )
                ) {
                    Ok(None)
                } else {
                    self.missing_node(owner, 2.into())
                }
            }
            OperatorCall::Base(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::Antijoin(_)
            | OperatorCall::Union(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Order(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => Ok(None),
        }
    }

    /// Resolve piece-routing `KeyReach` for the columns probed by `candidates` on cross-file tables.
    fn select_candidate_reaches(
        &self,
        candidates: &Candidates,
        tables: &[Option<&Store::Table>; 2],
    ) -> [KeyReach; 2] {
        match candidates {
            Candidates::Literal { column, .. } | Candidates::Member { column, .. } => [
                tables[0].map_or(KeyReach::EveryPiece, |tbl| {
                    self.0.run.buffers.store.reach(tbl, *column)
                }),
                KeyReach::EveryPiece,
            ],
            Candidates::Pair { left, right } => [
                tables[0].map_or(KeyReach::EveryPiece, |tbl| {
                    self.0.run.buffers.store.reach(tbl, *left)
                }),
                tables[1].map_or(KeyReach::EveryPiece, |tbl| {
                    self.0.run.buffers.store.reach(tbl, *right)
                }),
            ],
            Candidates::All => [KeyReach::EveryPiece; 2],
        }
    }
}
impl<'scope, 'r, I, O, D, Store, P, R, Eval, Resolver, Native, Order>
    KernelExecutionServicePort<'scope, 'r>
    for KernelExecutionService<
        ExecutionRun<'scope, I, O, Eval, Resolver, Native, Order, Evaluation<'r, D, Store, P, R>>,
    >
where
    Eval: NodePublicationServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort
        + KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + SelectionWorkerServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    type Worker = O;
    type Store = Store;
    type Inputs = P;
    type File = R;
    type Driver = D;
    fn worker(&self) -> &'scope O {
        self.0.owner
    }
    fn frame(&mut self) -> &mut Evaluation<'r, D, Store, P, R> {
        self.0.run
    }
    fn execute(mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.0.kit.measure_result(
            concat!(module_path!(), stringify!(::execute)).into(),
            || {
                let policies = KernelExecutionServicePort::worker(&self).policies();
                let node =
                    <<O::Policies as StepPoliciesServicePort>::Standard as ExecuteServicePort>::Session::from(
                        (
                            policies.standard_dispatch().step_policy(),
                            policies,
                            KernelExecutionServicePort::frame(&mut self),
                            None,
                            [None; 3],
                        ),
                    )
                    .check_step_ready(step)?;
                let mut state = KernelState {
                    axis_plan: None,
                    pair_ordinal: None,
                    primary_counted: PrimaryCount::Pending,
                    primary_bucket: None,
                    probe_span: None,
                    anti_phase: None,
                    union_next: 0,
                    anti_stack: PendingAntiStack(Vec::new()),
                    pair_probe: None,
                };
                loop {
                    match self.step_kernel(node, step, &mut state) {
                        Ok(KernelProgress::Done) => return Ok(()),
                        Ok(KernelProgress::NeedNode(producer)) => {
                            let result = D::Demand::from((
                                self.0.run.driver,
                                FrameLoan(&mut *self.0.run.buffers),
                                &mut *self.0.run.inputs,
                                &mut *self.0.run.resources,
                            ))
                            .run(self.0.run.program, producer);
                            if let Err(fault) = result {
                                self.abort_kernel(state);
                                return Err(fault);
                            }
                        }
                        Err(fault) => {
                            self.abort_kernel(state);
                            return Err(fault);
                        }
                    }
                }
            },
        )
    }
}

/// An axis can resume only after its traversal has been planned.
fn standard_axis_plan(node: &BoundNode, plan: Option<AxisPlan>) -> Result<AxisPlan, OperatorFault> {
    if matches!(node.call, OperatorCall::Axis(_)) {
        plan.ok_or(OperatorFault::WrongBinding)
    } else {
        Ok(AxisPlan::Empty)
    }
}

impl<I: Instruments, O, D, S: Tables, P, R, Eval, Resolver, Native, Order> FrameAccessServicePort
    for KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'_, D, S, P, R>>,
    >
{
    type Store = S;
    fn frame_state(&mut self) -> &mut FileBuffers<S> {
        self.0.run.buffers
    }
}

impl<I: Instruments> KernelExecutionService<I> {
    /// Keep the composition root's selected observer.
    pub(super) const fn new(kit: I) -> Self {
        Self(kit)
    }
}
impl<I: Instruments> ExecutionBindingServicePort for KernelExecutionService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.0
    }
    type Session<'a, 'frame, O, D, S, P, R>
        = KernelExecutionService<
        ExecutionRun<
            'a,
            I,
            O,
            <O::Policies as StepPoliciesServicePort>::Evaluator,
            <O::Policies as StepPoliciesServicePort>::Resolver,
            <O::Policies as StepPoliciesServicePort>::Native,
            <O::Policies as StepPoliciesServicePort>::Order,
            Evaluation<'frame, D, S, P, R>,
        >,
    >
    where
        Self: 'a,
        'frame: 'a,
        O: KernelPrepareServicePort
            + WorkerPoliciesServicePort
            + OrderedSetsBindingServicePort
            + SelectionWorkerServicePort
            + 'a,
        D: RunDriverServicePort<S> + 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}
impl<'a, 'frame, O, D, S, P, R, B: ExecutionBindingServicePort>
    From<(&'a B, &'a O, &'a mut Evaluation<'frame, D, S, P, R>)>
    for KernelExecutionService<
        ExecutionRun<
            'a,
            B::Kit,
            O,
            <O::Policies as StepPoliciesServicePort>::Evaluator,
            <O::Policies as StepPoliciesServicePort>::Resolver,
            <O::Policies as StepPoliciesServicePort>::Native,
            <O::Policies as StepPoliciesServicePort>::Order,
            Evaluation<'frame, D, S, P, R>,
        >,
    >
where
    'frame: 'a,
    O: KernelPrepareServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + SelectionWorkerServicePort
        + 'a,
    D: RunDriverServicePort<S> + 'frame,
    S: Tables + 'frame,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    fn from(
        (binding, owner, frame): (&'a B, &'a O, &'a mut Evaluation<'frame, D, S, P, R>),
    ) -> Self {
        let policies = owner.policies();
        Self(ExecutionRun {
            kit: binding.observer(),
            owner,
            evaluator: policies.evaluator(),
            resolver: policies.resolver(),
            native: policies.native(),
            order: policies.order(),
            run: frame,
        })
    }
}

impl<'r, Eval, Resolver, Native, Order, I, O, D, Store, P, R> KernelProjectionServicePort<Store>
    for KernelExecutionService<
        ExecutionRun<'_, I, O, Eval, Resolver, Native, Order, Evaluation<'r, D, Store, P, R>>,
    >
where
    Eval: NodePublicationServicePort,
    Resolver: InputsServicePort,
    Native: NativeKeyedServicePort,
    Order: SelectOrderServicePort,
    I: Instruments,
    O: ObservationServicePort
        + KernelPrepareServicePort
        + SelectionWorkerServicePort
        + WorkerPoliciesServicePort,
    Store: Tables + 'r,
    D: RunDriverServicePort<Store>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    type Policy<'a>
        = ProjectionPolicy<'a, I, O, Eval, Evaluation<'r, D, Store, P, R>>
    where
        Self: 'a;
    fn projection_policy(&mut self) -> Self::Policy<'_> {
        ProjectionPolicy {
            kit: self.0.kit,
            owner: self.0.owner,
            evaluator: self.0.evaluator,
            run: &mut *self.0.run,
        }
    }
    type Session<'a, 't>
        = KernelExecutionService<
        ProjectionRun<'a, I, O, Eval, Evaluation<'r, D, Store, P, R>, &'a [Store::Reader<'t>]>,
    >
    where
        Self: 'a,
        Store: 't,
        't: 'a;
}

impl<'a, 'r, 't, Eval, I, O, D, Store, P, R>
    From<(
        ProjectionPolicy<'a, I, O, Eval, Evaluation<'r, D, Store, P, R>>,
        &'a [Store::Reader<'t>],
    )>
    for KernelExecutionService<
        ProjectionRun<'a, I, O, Eval, Evaluation<'r, D, Store, P, R>, &'a [Store::Reader<'t>]>,
    >
where
    Store: Tables + 'r + 't,
    't: 'a,
{
    fn from(
        (policy, readers): (
            ProjectionPolicy<'a, I, O, Eval, Evaluation<'r, D, Store, P, R>>,
            &'a [Store::Reader<'t>],
        ),
    ) -> Self {
        Self(ProjectionRun {
            kit: policy.kit,
            owner: policy.owner,
            evaluator: policy.evaluator,
            run: policy.run,
            readers,
        })
    }
}
