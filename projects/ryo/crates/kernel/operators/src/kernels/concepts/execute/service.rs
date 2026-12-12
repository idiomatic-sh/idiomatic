//! Pure kernel readiness checks, pull planning, and standard operator execution over opened readers.
use super::schema::{KernelDispatch, PullKind, PullRequest};
use crate::kernels::concepts::axis::service as axis_kernel;
use crate::kernels::concepts::execute::interface::StandardKernels;
use crate::kernels::concepts::ordered_sets::interface::SetKernels as _;
use crate::kernels::concepts::ordered_sets::service as sets;
use crate::kernels::concepts::recipe::types::{PreparedStep, StepRecipe};
use crate::kernels::concepts::traversal::schema::SubtreeTables;
use crate::kernels::concepts::traversal::service as traversal;
use crate::kernels::concepts::unary::interface::UnaryKernels as _;
use crate::kernels::concepts::unary::service as unary;
use crate::operator_catalog::concepts::columns::service::position;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service::identity;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::types::{BoundNode, PlanNodeId, PreparedProgram, Producer};
use crate::run::concepts::inputs::service::{lent_relation, stored};
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::{finish_lazy, lazy_writer, lazy_writer_from};
use crate::run::interface::PlanInputs;
use crate::run::service::{publish, publish_optional};
use crate::run::types::{FileBuffers, NativeExtent, NodeTable};
use ryo_table::{RowHit, StoredRead as _, Tables};

/// Verify that `step` matches the node's operation and that the worker has prepared its output shape.
pub(crate) fn check_step_ready<'a, S>(
    program: &'a PreparedProgram,
    buffers: &FileBuffers<S>,
    node_id: PlanNodeId,
    step: &PreparedStep,
) -> Result<&'a BoundNode, OperatorFault>
where
    S: Tables,
{
    let index = crate::prepare::concepts::demands::service::plan_index(node_id).0;
    let Some(node) = program.as_ref().nodes.get(index) else {
        return Err(OperatorFault::NotRun);
    };
    if step.as_ref().name != identity(&node.call) {
        return Err(OperatorFault::WrongOperation);
    }
    if !buffers.as_ref().prepared.contains_key(&node_id) {
        return Err(OperatorFault::NotRun);
    }
    Ok(node)
}

/// Return the upstream `PlanNodeId` that must be evaluated before pulling `(owner, ordinal)`,
/// or `None` if that input is already ready (or is a non-node / lent-relation input).
pub(crate) fn missing_node<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    owner: PlanNodeId,
    ordinal: SourceOrdinal,
) -> Result<Option<PlanNodeId>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let Some(bound) = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(owner).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    let Some(&source) = bound.producers.get(usize::from(ordinal)) else {
        return Err(OperatorFault::MissingInput);
    };
    if let Producer::Node(id) = source
        && lent_relation(run.program, id, run.buffers, &run.inputs.phase()).is_none()
        && matches!(stored(run.buffers, id), NodeTable::Absent)
    {
        Ok(Some(id))
    } else {
        Ok(None)
    }
}

/// Primary input ordinal for a standard operator that uses `run.primary_reader`, if any.
pub(crate) fn primary_ordinal(call: &Call) -> Result<Option<SourceOrdinal>, OperatorFault> {
    match call {
        Call::Base(_)
        | Call::Rows(_)
        | Call::Worklist(_)
        | Call::Select(_)
        | Call::Antijoin(_)
        | Call::Union(_) => Ok(None),
        Call::Intersection(args) | Call::Difference(args) => {
            Ok(Some(position(&args.written_inputs, args.left)?))
        }
        Call::AsOf(_)
        | Call::OrderedMatch(_)
        | Call::OrderedDfs(_)
        | Call::SubtreeClass(_)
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
        | Call::Words(_) => Ok(Some(0.into())),
    }
}

/// Find the first unmaterialized upstream node among `ordinals` for `owner`.
pub(crate) fn first_missing_node<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    owner: PlanNodeId,
    ordinals: impl IntoIterator<Item = SourceOrdinal>,
) -> Result<Option<PlanNodeId>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    for ordinal in ordinals {
        if let Some(id) = missing_node(run, owner, ordinal)? {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Check if any extra input of a standard operator requires an upstream node run before opening readers.
pub(crate) fn missing_standard_node<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    primary: Option<&S::Reader<'_>>,
) -> Result<Option<PlanNodeId>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let primary_nonempty = primary.is_some_and(|reader| usize::from(reader.rows()) > 0);
    let owner = run.node;
    match &node.call {
        Call::Intersection(args) | Call::Difference(args) => {
            missing_node(run, owner, position(&args.written_inputs, args.right)?)
        }
        Call::AsOf(_) | Call::OrderedMatch(_) | Call::OrderedDfs(_) => {
            missing_node(run, owner, 1.into())
        }
        Call::SubtreeClass(_) if primary_nonempty => {
            first_missing_node(run, owner, [1.into(), 2.into(), 3.into()])
        }
        Call::Worklist(args) => first_missing_node(
            run,
            owner,
            [
                position(&args.written_inputs, args.edges)?,
                position(&args.written_inputs, args.lattice)?,
                position(&args.written_inputs, args.from)?,
            ],
        ),
        Call::Axis(args) if primary_nonempty => {
            let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
            if axis_kernel::is_universal_tree_domain(run.program, node, args, run.inputs, extent)
                == axis_kernel::TreeDomainCoverage::Universal
            {
                Ok(None)
            } else {
                missing_node(run, owner, 2.into())
            }
        }
        Call::Base(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::Antijoin(_)
        | Call::Union(_)
        | Call::SubtreeClass(_)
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
        | Call::Words(_) => Ok(None),
    }
}

/// Route one bound operator call to its execution path without wildcard matching.
pub(crate) fn classify(call: &Call) -> KernelDispatch<'_> {
    match call {
        Call::Base(_) => KernelDispatch::Base,
        Call::AsOf(_) | Call::OrderedMatch(_) => KernelDispatch::Paired,
        Call::Select(args) => KernelDispatch::Select(args),
        Call::Antijoin(args) => KernelDispatch::Antijoin(args),
        Call::RenderSyntax(args) => KernelDispatch::RenderSyntax(args),
        Call::Union(_) => KernelDispatch::Union,
        Call::Rows(_)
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
        | Call::Replace(_)
        | Call::SourceMatches(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_)
        | Call::Words(_) => KernelDispatch::Standard,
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

/// Borrow the next unused handle slot corresponding to `extras`.
pub(crate) fn next_extra_slot<'a, T, R>(
    slots: &'a [T; 3],
    extras: &[Option<R>; 3],
) -> Result<&'a T, OperatorFault> {
    let Some(slot) = slots.get(usize::from(extra_count(extras))) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(slot)
}

/// Append one opened extra reader into the next empty stack slot of `extras`.
pub(crate) fn push_extra<R>(extras: &mut [Option<R>; 3], reader: R) -> Result<(), OperatorFault> {
    let idx = usize::from(extra_count(extras));
    let Some(slot) = extras.get_mut(idx) else {
        return Err(OperatorFault::MissingInput);
    };
    *slot = Some(reader);
    Ok(())
}

/// Take the pre-opened primary reader from `run` or fail with `MissingInput`.
pub(crate) fn take_primary<'r, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'r, D, S, P, R>,
) -> Result<S::Reader<'r>, OperatorFault>
where
    S: Tables,
{
    let Some(reader) = std::mem::take(&mut run.primary_reader) else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(reader)
}

/// Build the single `ROWS_OUT` instrumentation count payload for a relation fill result.
pub(crate) fn fill_rows_count<R>(
    filled: &Result<R, OperatorFault>,
) -> [instrumentation::MeasurementCount; 1]
where
    R: ryo_table::StoredRead,
{
    let rows = filled
        .as_ref()
        .map_or(0, |reader| usize::from(reader.rows()));
    [instrumentation::MeasurementCount {
        name: crate::run::constants::ROWS_OUT.into(),
        value: u64::try_from(rows).unwrap_or(u64::MAX).into(),
    }]
}

/// Build one pull request.
fn pull_request(ordinal: SourceOrdinal, kind: PullKind) -> PullRequest {
    PullRequest { ordinal, kind }
}

/// Decide the next pull for `Call::Axis` given `primary` and `extras`.
fn next_axis_pull<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    args: &crate::operator_catalog::collections::operators::axis::item::AxisArguments,
    primary: Option<&S::Reader<'_>>,
    extras: &[Option<S::Reader<'_>>; 3],
) -> Result<Option<PullRequest>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let primary_nonempty = primary.is_some_and(|reader| usize::from(reader.rows()) > 0);
    let extra_nonempty = extras[0]
        .as_ref()
        .is_some_and(|reader| usize::from(reader.rows()) > 0);
    let count = usize::from(extra_count(extras));
    if primary_nonempty && count == 0 {
        let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
        if axis_kernel::is_universal_tree_domain(run.program, node, args, run.inputs, extent)
            == axis_kernel::TreeDomainCoverage::Universal
        {
            return Ok(None);
        }
        Ok(Some(pull_request(2.into(), PullKind::Standard)))
    } else if primary_nonempty
        && extra_nonempty
        && count == 1
        && matches!(
            axis_kernel::axis_extent(run.program, node, run.inputs)?,
            NativeExtent::Filled
        )
    {
        Ok(Some(pull_request(1.into(), PullKind::Standard)))
    } else {
        Ok(None)
    }
}

/// Decide the next pull for `Call::Worklist` given already-pulled `extras`.
fn next_worklist_pull<S>(
    args: &crate::operator_catalog::collections::operators::worklist::item::WorklistArguments,
    extras: &[Option<S::Reader<'_>>; 3],
) -> Result<Option<PullRequest>, OperatorFault>
where
    S: Tables,
{
    match usize::from(extra_count(extras)) {
        0 => Ok(Some(pull_request(
            position(&args.written_inputs, args.edges)?,
            PullKind::Standard,
        ))),
        1 => Ok(Some(pull_request(
            position(&args.written_inputs, args.lattice)?,
            PullKind::Standard,
        ))),
        2 => Ok(Some(pull_request(
            position(&args.written_inputs, args.from)?,
            PullKind::Standard,
        ))),
        _ => Ok(None),
    }
}

/// Decide the next input pull needed for a standard operator given `primary` and `extras`.
pub(crate) fn next_pull<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    primary: Option<&S::Reader<'_>>,
    extras: &[Option<S::Reader<'_>>; 3],
) -> Result<Option<PullRequest>, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let primary_nonempty = primary.is_some_and(|reader| usize::from(reader.rows()) > 0);
    let count = usize::from(extra_count(extras));
    match &node.call {
        Call::Base(_) | Call::Rows(_) | Call::Select(_) | Call::Antijoin(_) | Call::Union(_) => {
            Ok(None)
        }
        Call::AsOf(_) | Call::OrderedMatch(_) | Call::OrderedDfs(_) => Ok(if primary.is_none() {
            Some(pull_request(0.into(), PullKind::Primary))
        } else if count == 0 {
            Some(pull_request(1.into(), PullKind::Standard))
        } else {
            None
        }),
        Call::Intersection(args) | Call::Difference(args) => {
            if primary.is_none() {
                Ok(Some(pull_request(
                    position(&args.written_inputs, args.left)?,
                    PullKind::Primary,
                )))
            } else if count == 0 {
                Ok(Some(pull_request(
                    position(&args.written_inputs, args.right)?,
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
        Call::Worklist(args) => next_worklist_pull::<S>(args, extras),
        Call::Axis(args) => {
            if primary.is_none() {
                Ok(Some(pull_request(0.into(), PullKind::Primary)))
            } else {
                next_axis_pull(run, node, args, primary, extras)
            }
        }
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

/// Execute `AsOf` or `OrderedMatch` over paired frame-slot readers sharing lifetime `'a`.
pub(crate) fn run_paired<'a, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    left: &S::Reader<'a>,
    right: &S::Reader<'a>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    R: Resources,
{
    match &node.call {
        Call::AsOf(args) => sets::as_of(run, node, args, left, right),
        Call::OrderedMatch(args) => sets::ordered_match(run, node, args, left, right),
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

/// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
fn run_axis<'r, D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &BoundNode,
    args: &crate::operator_catalog::collections::operators::axis::item::AxisArguments,
    source: &S::Reader<'_>,
    domain: Option<S::Reader<'r>>,
    edge_rows: Option<S::Reader<'r>>,
) -> Result<(), OperatorFault>
where
    S: Tables + 'r,
    P: PlanInputs<S>,
{
    let result = {
        let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
        let outcome = (|| -> Result<(), OperatorFault> {
            if usize::from(source.rows()) > 0 {
                if let Some(domain) = domain {
                    if usize::from(domain.rows()) > 0 {
                        let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
                        if let NativeExtent::Filled = extent {
                            let Some(edge_rows) = edge_rows else {
                                return Err(OperatorFault::MissingInput);
                            };
                            axis_kernel::run_filled::<S, P>(
                                args,
                                &node.source_shapes,
                                source,
                                &domain,
                                edge_rows,
                                &mut out,
                            )?;
                        } else {
                            axis_kernel::run_tree::<S, P>(
                                args,
                                &node.source_shapes,
                                source,
                                &domain,
                                run.inputs,
                                extent,
                                &mut out,
                            )?;
                        }
                    }
                } else {
                    let extent = axis_kernel::axis_extent(run.program, node, run.inputs)?;
                    if axis_kernel::is_universal_tree_domain(
                        run.program,
                        node,
                        args,
                        run.inputs,
                        extent,
                    ) == axis_kernel::TreeDomainCoverage::Universal
                    {
                        axis_kernel::run_tree_universal::<S, P>(
                            args,
                            &node.source_shapes,
                            source,
                            run.inputs,
                            extent,
                            &mut out,
                        )?;
                    }
                }
            }
            Ok(())
        })();
        finish_lazy(out, outcome)?
    };
    publish_optional(run, result);
    Ok(())
}

impl<Owner: OperationInstruments> StandardKernels for Owner {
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
        R: Resources,
    {
        let Some(source) = primary else {
            return Err(OperatorFault::MissingInput);
        };
        let Some(shape) = node.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let file_domain = unary::effective_file_domain(run);
        let phase = run.inputs.phase();
        if unary::writer_mode(&node.call) == unary::UnaryWriterMode::EagerColumnar {
            let mut out = unary::open(run.buffers, run.node, &node.call, source)?;
            let mut ctx = crate::kernels::concepts::unary::types::UnaryContext {
                shape,
                phase,
                file_domain,
                resources: run.resources,
            };
            self.execute_eager_unary::<R>(&mut ctx, &node.call, step, source, shape, &mut out)?;
            let result = ryo_table::TableWrite::finish(out);
            publish(run, result);
            return Ok(());
        }
        let result = {
            let state = run.buffers.as_mut();
            let &slot = state.prepared.get(&run.node).ok_or(OperatorFault::NotRun)?;
            let Some(prepared) = state.prepared_shapes.get(slot.0) else {
                return Err(OperatorFault::NotRun);
            };
            let mut out = lazy_writer_from(
                &mut state.store,
                prepared,
                unary::lazy_room(&node.call, source.rows()),
            );
            let mut ctx = crate::kernels::concepts::unary::types::UnaryContext {
                shape,
                phase,
                file_domain,
                resources: run.resources,
            };
            let mut scratch = crate::kernels::concepts::unary::types::UnaryScratch {
                graph: &mut state.graph,
                projected: &mut state.projected,
                numbers: &mut state.numbers,
            };
            let outcome = self.execute_unary::<S, R>(
                &mut ctx,
                &mut scratch,
                &node.call,
                step,
                source,
                &mut out,
            );
            finish_lazy(out, outcome)?
        };
        publish_optional(run, result);
        Ok(())
    }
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
        R: Resources,
    {
        match &node.call {
            Call::Rows(_) => sets::rows(run, step),
            Call::Intersection(_) | Call::Difference(_) => {
                let hit = if matches!(node.call, Call::Intersection(_)) {
                    RowHit::Hit
                } else {
                    RowHit::Miss
                };
                let (Some(left), [Some(right), None, None]) = (primary, &extras) else {
                    return Err(OperatorFault::MissingInput);
                };
                self.membership(run, step, left, right, hit)
            }
            Call::SubtreeClass(args) => {
                let Some(input) = primary else {
                    return Err(OperatorFault::MissingInput);
                };
                match &extras {
                    [None, None, None] => traversal::subtree_class(run, node, args, input, None),
                    [Some(edges), Some(nodes), Some(leaves)] => traversal::subtree_class(
                        run,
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
                traversal::ordered_dfs(run, node, args, roots, edges)
            }
            Call::Worklist(args) => {
                let roots_pos = position(&args.written_inputs, args.from)?;
                let edges_pos = position(&args.written_inputs, args.edges)?;
                let lattice_pos = position(&args.written_inputs, args.lattice)?;
                let [Some(edges), Some(lattice), Some(roots)] = &extras else {
                    return Err(OperatorFault::MissingInput);
                };
                traversal::worklist(
                    run,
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
                run_axis(run, node, args, source, domain, edge_rows)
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
            | Call::Words(_) => self.run_unary(run, node, step, primary),
        }
    }
}
