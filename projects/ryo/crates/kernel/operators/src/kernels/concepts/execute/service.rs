//! Pure kernel readiness checks, pull planning, and standard operator execution over opened readers.
use super::interface::{ExecuteServicePort, ExecuteSessionServicePort};
use super::schema::PullRequest;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::axis_kernel::interface::AxisKernelServicePort as _;
use crate::kernels::concepts::execute_binding::interface::ExecuteBindingServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::traversal::interface::{
    TraversalServicePort, TraversalSessionServicePort as _,
};
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort as _;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::types::Evaluation;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::WrittenStep;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{
    AxisArguments, OperatorCall as Call, OperatorName, RenderSyntaxArguments, WorklistArguments,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::interface::WriterSessionServicePort as _;
use crate::run::concepts::writers::interface::WritersServicePort as Writers;
use crate::run::types::RunPhase;
use crate::steps::schema::NodeAddress;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowHit;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Scan types supplied when the worker is bound.
type Scans<W> = <W as PhysicalBindingsServicePort>::Scans;
/// Hierarchy policy supplied by those scans.
type Hierarchy<W> = <Scans<W> as ScanBindingsServicePort>::Axis;
/// The worker selects the dispatch type before a table is opened.
type UnaryDispatch<'a, Worker, Source, File, Writer> =
    <<Scans<Worker> as ScanBindingsServicePort>::Unary as UnaryBindingServicePort>::Dispatch<
        'a,
        Source,
        File,
        Writer,
    >;

/// Writer allocation mode for a single-input unary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnaryWriterMode {
    /// Fills all output columns directly, without retaining the original source order.
    Reordered,
    /// Copies source prefix columns and appends computed column vectors directly to an eager store writer.
    EagerColumnar,
    /// Emits rows or gathered batches through a lazily opened writer that skips allocation on zero output rows.
    LazyRows,
}

/// Choose whether `operation` writes columnar buffers directly to an eager store writer or lazily by rows.
const fn writer_mode(operation: &Call) -> UnaryWriterMode {
    match operation {
        Call::Order(_) => UnaryWriterMode::Reordered,
        Call::Extend(_) | Call::Replace(_) | Call::SpanBetween(_) | Call::SpanBounds(_) => {
            UnaryWriterMode::EagerColumnar
        }
        Call::Antijoin(_)
        | Call::AsOf(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Capture(_)
        | Call::Closure(_)
        | Call::Cycles(_)
        | Call::Difference(_)
        | Call::FitsRendered(_)
        | Call::Follow(_)
        | Call::GroupCount(_)
        | Call::GroupDigest(_)
        | Call::GroupMax(_)
        | Call::GroupMin(_)
        | Call::GroupOrdinal(_)
        | Call::Intersection(_)
        | Call::OrderedDfs(_)
        | Call::OrderedMatch(_)
        | Call::Prefixes(_)
        | Call::Project(_)
        | Call::Rank(_)
        | Call::RenderSyntax(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::SourceMatches(_)
        | Call::SubtreeClass(_)
        | Call::Union(_)
        | Call::Words(_)
        | Call::Worklist(_) => UnaryWriterMode::LazyRows,
    }
}

/// Initial row capacity hint for a lazily opened unary writer.
fn lazy_room(operation: &Call, source_rows: RowCount) -> RowCount {
    if matches!(
        operation,
        Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMin(_)
            | Call::GroupMax(_)
            | Call::Project(_)
            | Call::Capture(_)
            | Call::SourceMatches(_)
            | Call::Words(_)
            | Call::Prefixes(_)
    ) {
        0.into()
    } else {
        source_rows
    }
}

/// Count populated extra readers in the stack array.
fn extra_count<R>(extras: &[Option<R>; 3]) -> SourceOrdinal {
    match extras {
        [None, _, _] => 0.into(),
        [Some(_), None, _] => 1.into(),
        [Some(_), Some(_), None] => 2.into(),
        [Some(_), Some(_), Some(_)] => 3.into(),
    }
}

/// Choose the next worklist source in its authored order.
fn next_worklist_pull(
    args: &WorklistArguments,
    count: SourceOrdinal,
) -> Result<PullRequest, OperatorFault> {
    match usize::from(count) {
        0 => Ok(PullRequest::Standard(
            WrittenStep::try_from((&args.written_inputs, args.edges))?.ordinal,
        )),
        1 => Ok(PullRequest::Standard(
            WrittenStep::try_from((&args.written_inputs, args.lattice))?.ordinal,
        )),
        2 => Ok(PullRequest::Standard(
            WrittenStep::try_from((&args.written_inputs, args.from))?.ordinal,
        )),
        _ => Ok(PullRequest::Ready),
    }
}

/// Ordered operations selected for this worker.
type Sets<T> = <Scans<T> as ScanBindingsServicePort>::Sets;

/// A worker holds its policies between steps. Each session borrows those policies and a single frame.
#[derive(Clone)]
pub(super) struct ExecuteService<I, V, T = (), F = (), Primary = (), Extras = ()> {
    /// Supplied instrument kit.
    kit: I,
    /// Traversal selected by the caller before the first step.
    traversal: V,
    /// Physical scans and writers selected by this worker.
    worker: T,
    /// Exclusive evaluation state for one invocation.
    frame: F,
    /// Primary reader opened by the pull loop.
    primary: Primary,
    /// Further physical readers in pull order.
    extras: Extras,
}
impl<I: Instruments, V: TraversalServicePort> ExecuteService<I, V> {
    /// Retain both independently selected policies.
    pub(super) const fn new(kit: I, traversal: V) -> Self {
        Self {
            kit,
            traversal,
            worker: (),
            frame: (),
            primary: (),
            extras: (),
        }
    }
}
impl<I: Instruments, V: TraversalServicePort> ExecuteServicePort for ExecuteService<I, V> {
    type Policy<'a>
        = (&'a I, &'a V)
    where
        Self: 'a;
    fn step_policy(&self) -> Self::Policy<'_> {
        (&self.kit, &self.traversal)
    }
    type Session<'a, 'p, 'r, 'frame, T, D, S, P, R>
        = ExecuteService<
        &'a I,
        &'a V,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        Option<&'a S::Reader<'p>>,
        [Option<S::Reader<'r>>; 3],
    >
    where
        Self: 'a,
        'frame: 'a,
        T: PhysicalBindingsServicePort + 'a,
        D: 'frame,
        S: Tables + 'frame + 'p + 'r,
        'p: 'a,
        'r: 'a,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}

impl<'a, 'p, 'r, 'frame, I: Instruments, V: TraversalServicePort, T, D, S, P, R>
    From<(
        (&'a I, &'a V),
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        Option<&'a S::Reader<'p>>,
        [Option<S::Reader<'r>>; 3],
    )>
    for ExecuteService<
        &'a I,
        &'a V,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        Option<&'a S::Reader<'p>>,
        [Option<S::Reader<'r>>; 3],
    >
where
    'frame: 'a,
    T: PhysicalBindingsServicePort + 'a,
    D: 'frame,
    S: Tables + 'frame + 'p + 'r,
    'p: 'a,
    'r: 'a,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    fn from(
        ((kit, traversal), worker, frame, primary, extras): (
            (&'a I, &'a V),
            &'a T,
            &'a mut Evaluation<'frame, D, S, P, R>,
            Option<&'a S::Reader<'p>>,
            [Option<S::Reader<'r>>; 3],
        ),
    ) -> Self {
        Self {
            kit,
            traversal,
            worker,
            frame,
            primary,
            extras,
        }
    }
}
impl<'a, 'p, 'r, 'frame, I: Instruments, V: TraversalServicePort, T, D, S, P, R>
    ExecuteSessionServicePort<'frame>
    for ExecuteService<
        &'a I,
        &'a V,
        &'a T,
        &'a mut Evaluation<'frame, D, S, P, R>,
        Option<&'a S::Reader<'p>>,
        [Option<S::Reader<'r>>; 3],
    >
where
    'frame: 'a,
    T: PhysicalBindingsServicePort + 'a,
    D: 'frame,
    S: Tables + 'frame + 'p + 'r,
    'p: 'a,
    'r: 'a,
    P: PlanInputsServicePort<S> + 'frame,
    R: FileResourcesServicePort + 'frame,
{
    /// Verify that `step` matches the node's operation and that the worker has prepared its output shape.
    fn check_step_ready(
        &mut self,
        step: &PreparedStep,
    ) -> Result<&'frame BoundNode, OperatorFault> {
        let frame = &mut *self.frame;
        let node_id = frame.node;
        let program = frame.program;
        let buffers = &frame.buffers;
        let node = <&BoundNode>::try_from((program, NodeAddress::from(node_id)))
            .map_err(|_err| OperatorFault::NotRun)?;
        if step.as_ref().name != OperatorName::from(&node.call) {
            return Err(OperatorFault::WrongOperation);
        }
        if !buffers.scratch.prepared.contains_key(&node_id) {
            return Err(OperatorFault::NotRun);
        }
        Ok(node)
    }

    /// Decide the next input pull needed for a standard operator given `primary` and `extras`.
    fn next_pull(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
    ) -> Result<PullRequest, OperatorFault> {
        let primary = self.primary;
        let extras = &self.extras;
        let primary_nonempty = primary.is_some_and(|reader| usize::from(reader.rows()) > 0);
        let count = usize::from(extra_count(extras));
        match &node.call {
            Call::AsOf(_) | Call::OrderedMatch(_) | Call::OrderedDfs(_) => {
                Ok(if primary.is_none() {
                    PullRequest::Primary(0.into())
                } else if count == 0 {
                    PullRequest::Standard(1.into())
                } else {
                    PullRequest::Ready
                })
            }
            Call::Intersection(args) | Call::Difference(args) => {
                if primary.is_none() {
                    Ok(PullRequest::Primary(
                        WrittenStep::try_from((&args.written_inputs, args.left))?.ordinal,
                    ))
                } else if count == 0 {
                    Ok(PullRequest::Standard(
                        WrittenStep::try_from((&args.written_inputs, args.right))?.ordinal,
                    ))
                } else {
                    Ok(PullRequest::Ready)
                }
            }
            Call::SubtreeClass(_) => Ok(if primary.is_none() {
                PullRequest::Primary(0.into())
            } else if primary_nonempty && count < 3 {
                PullRequest::Standard((count + 1).into())
            } else {
                PullRequest::Ready
            }),
            Call::Worklist(args) => next_worklist_pull(args, count.into()),
            Call::Axis(_) if primary.is_none() => Ok(PullRequest::Primary(0.into())),
            Call::Axis(_)
                if primary_nonempty
                    && count == 0
                    && matches!(
                        axis_plan,
                        AxisPlan::Filled
                            | AxisPlan::Own(TreeDomainCoverage::Filtered)
                            | AxisPlan::Whole(TreeDomainCoverage::Filtered)
                    ) =>
            {
                Ok(PullRequest::Standard(2.into()))
            }
            Call::Axis(_)
                if primary_nonempty
                    && count == 1
                    && axis_plan == AxisPlan::Filled
                    && extras[0]
                        .as_ref()
                        .is_some_and(|reader| usize::from(reader.rows()) > 0) =>
            {
                Ok(PullRequest::Standard(1.into()))
            }
            Call::Base(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::Union(_)
            | Call::Axis(_) => Ok(PullRequest::Ready),
            Call::Capture(_)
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
            | Call::Words(_) => Ok(if primary.is_none() {
                PullRequest::Primary(0.into())
            } else {
                PullRequest::Ready
            }),
        }
    }

    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    fn run_render(
        &mut self,
        node: &BoundNode,
        args: &RenderSyntaxArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = &mut *self.frame;
        let source = self.primary.ok_or(OperatorFault::MissingInput)?;
        let Some(shape) = node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let result = {
            let mut out = <T::Writers as Writers>::Session::from((
                worker.writers(),
                FrameLoan(&mut *run.buffers),
            ))
            .writer(run.node, source.rows())?;
            UnaryDispatch::<T, _, _, _>::from((
                worker.scans().single_source(),
                source,
                run.resources,
                &mut out,
                UnaryScratch::from(&mut run.buffers.scratch),
            ))
            .render(args, shape)?;
            out.finish()
        };
        run.output = run.buffers.store.publish_output(Some(result));
        Ok(())
    }

    /// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
    fn publish_axis(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = &mut *self.frame;
        let source = self.primary.ok_or(OperatorFault::MissingInput)?;
        let [domain, edge_rows, _] = self.extras;
        let result = {
            let slot = <T::Writers as Writers>::Session::from((
                worker.writers(),
                FrameLoan(&mut *run.buffers),
            ))
            .prepared_shape(run.node)?;
            let prepared = run
                .buffers
                .scratch
                .prepared_shapes
                .get(slot.0)
                .ok_or(OperatorFault::NotRun)?;
            let store = &mut run.buffers.store;
            let mut out = <T::Writers as Writers>::Writer::from((
                worker.writers(),
                store,
                prepared,
                0.into(),
            ));
            let outcome =
                <Hierarchy<T> as AxisBindingServicePort>::Walk::<'_, '_, '_, S, _, _>::from((
                    worker.scans().hierarchy(),
                    source,
                    domain.as_ref().into(),
                    edge_rows.into(),
                    &*run.inputs,
                    &mut out,
                ))
                .run_axis(axis_plan, node, args);
            out.finish_lazy(outcome)?.into()
        };
        run.output = run.buffers.store.publish_output(result);
        Ok(())
    }

    /// Run a unary operator over its already-opened primary `source` reader and publish its result.
    fn run_unary(&mut self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault> {
        let worker = self.worker;
        let run = &mut *self.frame;
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::run_unary)).into(),
            || {
                let Some(source) = self.primary else {
                    return Err(OperatorFault::MissingInput);
                };
                let Some(shape) = node.source_shapes.first() else {
                    return Err(OperatorFault::MissingInput);
                };
                let phase = run.inputs.phase();
                let file_domain = if matches!(phase, RunPhase::File(_))
                    && node.profile.file_domain == FileDomain::SingleFileClean
                {
                    FileDomain::SingleFileClean
                } else {
                    FileDomain::General
                };
                let mode = writer_mode(&node.call);
                if mode != UnaryWriterMode::LazyRows {
                    let mut out = if mode == UnaryWriterMode::EagerColumnar {
                        let state = &mut run.buffers.scratch;
                        let prepared = state
                            .prepared
                            .get(&run.node)
                            .and_then(|slot| state.prepared_shapes.get(slot.0))
                            .ok_or(OperatorFault::NotRun)?;
                        let mut writer =
                            run.buffers
                                .store
                                .write_prefix(prepared, source.width(), source.rows());

                        RowWriteServicePort::append(&mut writer, source.batches(), source.rows());
                        writer
                    } else {
                        <T::Writers as Writers>::Session::from((
                            worker.writers(),
                            FrameLoan(&mut *run.buffers),
                        ))
                        .writer(run.node, source.rows())?
                    };
                    UnaryDispatch::<T, _, _, _>::from((
                        worker.scans().single_source(),
                        source,
                        run.resources,
                        &mut out,
                        UnaryScratch::from(&mut run.buffers.scratch),
                    ))
                    .columns(
                        UnaryStep {
                            operation: &node.call,
                            recipe: step,
                        },
                        shape,
                    )?;
                    let result = TableWriteServicePort::finish(out);
                    run.output = run.buffers.store.publish_output(Some(result));
                    return Ok(());
                }
                let state = &mut run.buffers.scratch;
                let result = {
                    let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
                    let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                        return Err(OperatorFault::NotRun);
                    };
                    let mut out = <T::Writers as Writers>::Writer::from((
                        worker.writers(),
                        &mut run.buffers.store,
                        prepared,
                        lazy_room(&node.call, source.rows()),
                    ));
                    let ctx = UnaryContext {
                        shape,
                        phase,
                        file_domain,
                    };
                    let scratch = UnaryScratch {
                        graph: &mut state.graph,
                        projected: &mut state.projected,
                        numbers: &mut state.numbers,
                    };
                    let outcome = UnaryDispatch::<T, _, _, _>::from((
                        worker.scans().single_source(),
                        source,
                        run.resources,
                        &mut out,
                        scratch,
                    ))
                    .rows(
                        UnaryStep {
                            operation: &node.call,
                            recipe: step,
                        },
                        &ctx,
                    );
                    out.finish_lazy(outcome)?.into()
                };
                run.output = run.buffers.store.publish_output(result);
                Ok(())
            },
        )
    }
    /// Execute a standard operator over its already-opened `primary` and stack-held `extras` readers.
    fn run_standard(
        &mut self,
        axis_plan: AxisPlan,
        node: &BoundNode,
        step: &PreparedStep,
    ) -> Result<(), OperatorFault> {
        match &node.call {
            Call::Rows(_) => <Sets<T> as OrderedSetsBindingServicePort>::Session::from((
                self.worker.scans().sets().set_policy(),
                &mut *self.frame,
            ))
            .rows(step),
            Call::Intersection(_) | Call::Difference(_) => {
                let hit = if matches!(node.call, Call::Intersection(_)) {
                    RowHit::Hit
                } else {
                    RowHit::Miss
                };
                let (Some(left), [Some(right), None, None]) = (self.primary, &self.extras) else {
                    return Err(OperatorFault::MissingInput);
                };
                <Sets<T> as OrderedSetsBindingServicePort>::Session::from((
                    self.worker.scans().sets().set_policy(),
                    &mut *self.frame,
                ))
                .membership(step, left, right, hit)
            }
            Call::SubtreeClass(_) | Call::OrderedDfs(_) | Call::Worklist(_) => V::Session::from((
                self.traversal.walk_policy(),
                self.worker,
                &mut *self.frame,
                self.primary,
                self.extras,
            ))
            .traverse(node),
            Call::Axis(args) => self.publish_axis(axis_plan, node, args),
            Call::Base(_)
            | Call::AsOf(_)
            | Call::OrderedMatch(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::RenderSyntax(_)
            | Call::Union(_) => Err(OperatorFault::WrongOperation),
            Call::Capture(_)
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
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => self.run_unary(node, step),
        }
    }
}

/// Selection available for the invocation's full lifetime.
type Standard<W> =
    <<W as WorkerPoliciesServicePort>::Policies as ExecutionPoliciesServicePort>::Standard;
impl<'scope, 'frame, T> ExecuteBindingServicePort<'scope, 'frame> for T
where
    T: KernelExecutionServicePort<'scope, 'frame>,
{
    fn standard<'a, 'p, 'r>(
        &'a mut self,
        primary: Option<&'a <Self::Store as Tables>::Reader<'p>>,
        extras: [Option<<Self::Store as Tables>::Reader<'r>>; 3],
    ) -> impl ExecuteSessionServicePort<'frame> + 'a
    where
        'scope: 'a,
        'p: 'a,
        'r: 'a,
        Self::Store: 'p + 'r,
        'frame: 'a,
    {
        let worker = self.worker().policies();
        <Standard<T::Worker> as ExecuteServicePort>::Session::from((
            worker.standard_dispatch().step_policy(),
            worker,
            self.frame(),
            primary,
            extras,
        ))
    }
}
