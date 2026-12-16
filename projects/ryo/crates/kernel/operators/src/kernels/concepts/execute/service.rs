//! Pure kernel readiness checks, pull planning, and standard operator execution over opened readers.
use super::schema::{PullKind, PullRequest};
use crate::kernels::concepts::axis::schema::TreeDomainCoverage;
use crate::kernels::concepts::axis::service as axis_kernel;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort as _;
use crate::kernels::concepts::axis_kernel::interface::AxisKernelServicePort as _;
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::traversal::interface::TraversalServicePort as _;
use crate::kernels::concepts::traversal::schema::SubtreeTables;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort as _;
use crate::kernels::types::PreparedStep;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::columns::schema::WrittenStep;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service as catalog;
use crate::operator_catalog::types::{
    AxisArguments, OperatorCall as Call, RenderSyntaxArguments, WorklistArguments,
};
use crate::plan_inputs::interface::PlanInputsServicePort as _;
use crate::prepare::types::BoundNode;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::concepts::writers::factory as writers;
use crate::run::concepts::writers::interface::WritersServicePort as _;
use crate::run::service as execution;
use crate::run::types::NativeExtent;
use crate::run::types::RunPhase;
use crate::steps::types::NodeAddress;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowHit;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The worker selects the dispatch type before a table is opened.
type UnaryDispatch<'a, Worker, Source, File, Writer> =
    <<Worker as ExecutionBindingServicePort>::Unary as UnaryBindingServicePort>::Dispatch<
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

/// Build one pull request.
fn pull_request(ordinal: SourceOrdinal, kind: PullKind) -> PullRequest {
    PullRequest { ordinal, kind }
}

/// Choose the next worklist source in its authored order.
fn next_worklist_pull(
    args: &WorklistArguments,
    count: SourceOrdinal,
) -> Result<Option<PullRequest>, OperatorFault> {
    match usize::from(count) {
        0 => Ok(Some(pull_request(
            WrittenStep::try_from((&args.written_inputs, args.edges))?.ordinal,
            PullKind::Standard,
        ))),
        1 => Ok(Some(pull_request(
            WrittenStep::try_from((&args.written_inputs, args.lattice))?.ordinal,
            PullKind::Standard,
        ))),
        2 => Ok(Some(pull_request(
            WrittenStep::try_from((&args.written_inputs, args.from))?.ordinal,
            PullKind::Standard,
        ))),
        _ => Ok(None),
    }
}

impl<'scope, 'frame, S: Tables + 'frame, T: KernelExecutionServicePort<'scope, 'frame, Store = S>>
    ExecuteServicePort<'scope, 'frame, S> for T
{
    /// Verify that `step` matches the node's operation and that the worker has prepared its output shape.
    fn check_step_ready(
        &mut self,
        step: &PreparedStep,
    ) -> Result<&'frame BoundNode, OperatorFault> {
        let frame = self.frame();
        let node_id = frame.node;
        let program = frame.program;
        let buffers = &frame.buffers;
        let index = NodeAddress::from(node_id).0;
        let Some(node) = program.as_ref().nodes.get(index) else {
            return Err(OperatorFault::NotRun);
        };
        if step.as_ref().name != catalog::identity(&node.call) {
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
        node: &BoundNode,
        primary: Option<&S::Reader<'_>>,
        extras: &[Option<S::Reader<'_>>; 3],
    ) -> Result<Option<PullRequest>, OperatorFault> {
        let primary_nonempty = primary.is_some_and(|reader| usize::from(reader.rows()) > 0);
        let count = usize::from(extra_count(extras));
        match &node.call {
            Call::AsOf(_) | Call::OrderedMatch(_) | Call::OrderedDfs(_) => {
                Ok(if primary.is_none() {
                    Some(pull_request(0.into(), PullKind::Primary))
                } else if count == 0 {
                    Some(pull_request(1.into(), PullKind::Standard))
                } else {
                    None
                })
            }
            Call::Intersection(args) | Call::Difference(args) => {
                if primary.is_none() {
                    Ok(Some(pull_request(
                        WrittenStep::try_from((&args.written_inputs, args.left))?.ordinal,
                        PullKind::Primary,
                    )))
                } else if count == 0 {
                    Ok(Some(pull_request(
                        WrittenStep::try_from((&args.written_inputs, args.right))?.ordinal,
                        PullKind::Standard,
                    )))
                } else {
                    Ok(None)
                }
            }
            Call::SubtreeClass(_) => Ok(if primary.is_none() {
                Some(pull_request(0.into(), PullKind::Primary))
            } else if primary_nonempty && count < 3 {
                Some(pull_request((count + 1).into(), PullKind::Standard))
            } else {
                None
            }),
            Call::Worklist(args) => next_worklist_pull(args, count.into()),
            Call::Axis(_) if primary.is_none() => {
                Ok(Some(pull_request(0.into(), PullKind::Primary)))
            }
            Call::Axis(args) if primary_nonempty && count == 0 => {
                let run = self.frame();
                let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
                let coverage = axis_kernel::is_universal_tree_domain(
                    run.program,
                    node,
                    args,
                    run.inputs,
                    extent,
                );
                Ok((coverage != TreeDomainCoverage::Universal)
                    .then(|| pull_request(2.into(), PullKind::Standard)))
            }
            Call::Axis(_)
                if primary_nonempty
                    && count == 1
                    && extras[0]
                        .as_ref()
                        .is_some_and(|reader| usize::from(reader.rows()) > 0) =>
            {
                let run = self.frame();
                let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
                Ok(matches!(extent, NativeExtent::Filled)
                    .then(|| pull_request(1.into(), PullKind::Standard)))
            }
            Call::Base(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::Antijoin(_)
            | Call::Union(_)
            | Call::Axis(_) => Ok(None),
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
            | Call::Words(_) => Ok(primary
                .is_none()
                .then(|| pull_request(0.into(), PullKind::Primary))),
        }
    }

    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    fn run_render(
        &mut self,
        node: &BoundNode,
        args: &RenderSyntaxArguments,
        source: &S::Reader<'_>,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker();
        let run = self.frame();
        let Some(shape) = node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let result = {
            let mut out =
                run.buffers
                    .store
                    .writer(&mut run.buffers.scratch, run.node, source.rows())?;
            UnaryDispatch::<T::Worker, _, _, _>::from((
                worker.unary(),
                source,
                run.resources,
                &mut out,
                UnaryScratch::from(&mut run.buffers.scratch),
            ))
            .render(args, shape)?;
            out.finish()
        };
        execution::publish(run, result);
        Ok(())
    }

    /// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
    fn publish_axis<'r>(
        &mut self,
        node: &BoundNode,
        args: &AxisArguments,
        source: &S::Reader<'_>,
        domain: Option<S::Reader<'r>>,
        edge_rows: Option<S::Reader<'r>>,
    ) -> Result<(), OperatorFault>
    where
        S: 'r,
    {
        let worker = self.worker();
        let run = self.frame();
        let result = {
            let prepared = run
                .buffers
                .store
                .prepared_shape(&run.buffers.scratch, run.node)?;
            let mut out = writers::new(
                worker.operation_observer(),
                &mut run.buffers.store,
                prepared,
                0.into(),
            );
            let outcome = worker
                .axis::<S, _, _>(
                    source,
                    domain.as_ref().into(),
                    edge_rows.into(),
                    run.inputs,
                    &mut out,
                )
                .run_axis(run.program, node, args);
            out.finish_lazy(outcome)?
        };
        execution::publish_optional(run, result);
        Ok(())
    }

    /// Run a unary operator over its already-opened primary `source` reader and publish its result.
    fn run_unary(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        primary: Option<&S::Reader<'_>>,
    ) -> Result<(), OperatorFault> {
        let worker = self.worker();
        let run = self.frame();
        worker.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::run_unary)).into(),
            || {
                let Some(source) = primary else {
                    return Err(OperatorFault::MissingInput);
                };
                let Some(shape) = node.source_shapes.first() else {
                    return Err(OperatorFault::MissingInput);
                };
                let phase = run.inputs.phase();
                let file_domain = if matches!(phase, RunPhase::File(_))
                    && crate::run::concepts::evaluate::service::bound_node(run.program, run.node)
                        .is_ok_and(|bound| bound.profile.file_domain == FileDomain::SingleFileClean)
                {
                    FileDomain::SingleFileClean
                } else {
                    FileDomain::General
                };
                let state = &mut run.buffers.scratch;
                let mode = writer_mode(&node.call);
                if mode != UnaryWriterMode::LazyRows {
                    let mut out = if mode == UnaryWriterMode::EagerColumnar {
                        let prepared = state
                            .prepared
                            .get(&run.node)
                            .and_then(|slot| state.prepared_shapes.get(slot.0))
                            .ok_or(OperatorFault::NotRun)?;
                        let mut writer =
                            run.buffers
                                .store
                                .write_prefix(prepared, source.width(), source.rows());
                        RowWriteServicePort::append(&mut writer, source);
                        writer
                    } else {
                        run.buffers.store.writer(state, run.node, source.rows())?
                    };
                    UnaryDispatch::<T::Worker, _, _, _>::from((
                        worker.unary(),
                        source,
                        run.resources,
                        &mut out,
                        UnaryScratch::from(state),
                    ))
                    .columns(
                        UnaryStep {
                            operation: &node.call,
                            recipe: step,
                        },
                        shape,
                    )?;
                    let result = TableWriteServicePort::finish(out);
                    execution::publish(run, result);
                    return Ok(());
                }
                let result = {
                    let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
                    let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                        return Err(OperatorFault::NotRun);
                    };
                    let mut out = writers::new(
                        worker.operation_observer(),
                        &mut run.buffers.store,
                        prepared,
                        lazy_room(&node.call, source.rows()),
                    );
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
                    let outcome = UnaryDispatch::<T::Worker, _, _, _>::from((
                        worker.unary(),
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
                    out.finish_lazy(outcome)?
                };
                execution::publish_optional(run, result);
                Ok(())
            },
        )
    }
    /// Execute a standard operator over its already-opened `primary` and stack-held `extras` readers.
    fn run_standard<'r>(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        primary: Option<&S::Reader<'_>>,
        extras: [Option<S::Reader<'r>>; 3],
    ) -> Result<(), OperatorFault>
    where
        S: 'r,
    {
        match &node.call {
            Call::Rows(_) => self.ordered_sets().rows(step),
            Call::Intersection(_) | Call::Difference(_) => {
                let hit = if matches!(node.call, Call::Intersection(_)) {
                    RowHit::Hit
                } else {
                    RowHit::Miss
                };
                let (Some(left), [Some(right), None, None]) = (primary, &extras) else {
                    return Err(OperatorFault::MissingInput);
                };
                self.ordered_sets().membership(step, left, right, hit)
            }
            Call::SubtreeClass(args) => {
                let Some(input) = primary else {
                    return Err(OperatorFault::MissingInput);
                };
                match &extras {
                    [None, None, None] => self.subtree_class(node, args, input, None),
                    [Some(edges), Some(nodes), Some(leaves)] => self.subtree_class(
                        node,
                        args,
                        input,
                        Some(SubtreeTables {
                            edges,
                            nodes,
                            leaves,
                        }),
                    ),
                    _ => Err(OperatorFault::MissingInput),
                }
            }
            Call::OrderedDfs(args) => {
                let (Some(roots), [Some(edges), None, None]) = (primary, &extras) else {
                    return Err(OperatorFault::MissingInput);
                };
                self.ordered_dfs(node, args, roots, edges)
            }
            Call::Worklist(args) => {
                let roots_pos = WrittenStep::try_from((&args.written_inputs, args.from))?.ordinal;
                let edges_pos = WrittenStep::try_from((&args.written_inputs, args.edges))?.ordinal;
                let lattice_pos =
                    WrittenStep::try_from((&args.written_inputs, args.lattice))?.ordinal;
                let [Some(edges), Some(lattice), Some(roots)] = &extras else {
                    return Err(OperatorFault::MissingInput);
                };
                self.worklist(
                    node,
                    args,
                    [roots_pos, edges_pos, lattice_pos],
                    [roots, edges, lattice],
                )
            }
            Call::Axis(args) => {
                let Some(source) = primary else {
                    return Err(OperatorFault::MissingInput);
                };
                let [domain, edge_rows, _] = extras;
                self.publish_axis(node, args, source, domain, edge_rows)
            }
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
            | Call::Words(_) => self.run_unary(node, step, primary),
        }
    }
}
