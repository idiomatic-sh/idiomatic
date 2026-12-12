//! Run single-input operations that do not require kernel instrumentation.
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::kernels::concepts::traversal::service as graph;
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::concepts::arguments::types::EdgeKeys;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall as Call, SortDirection};
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::types::RunPhase;
use ryo_table::{TableWrite as _, Tables};

/// Reserve only the columns actually filled through the row writer.
pub(crate) fn open<S>(
    buffers: &mut crate::run::types::FileBuffers<S>,
    node: crate::prepare::concepts::steps::types::PlanNodeId,
    operation: &Call,
    source: &impl ryo_table::TableColumns,
) -> Result<S::Writer, OperatorFault>
where
    S: Tables,
{
    let state = buffers.as_mut();
    if matches!(
        operation,
        Call::Extend(_) | Call::Replace(_) | Call::SpanBetween(_) | Call::SpanBounds(_)
    ) {
        let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
        let Some(prepared) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let mut out = state.store.write_prefix(prepared, source);
        out.append(source);
        return Ok(out);
    }
    let room = if matches!(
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
        source.rows()
    };
    writer(buffers, node, room)
}

/// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
pub(crate) fn run_render<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    node: &crate::prepare::types::BoundNode,
    args: &operators::render_syntax::item::RenderSyntaxArguments,
    source: &S::Reader<'_>,
) -> Result<(), OperatorFault>
where
    S: Tables,
    R: Resources,
{
    let Some(shape) = node.source_shapes.first() else {
        return Err(OperatorFault::MissingInput);
    };
    let result = {
        let mut out = open(run.buffers, run.node, &node.call, source)?;
        operators::render_syntax::item::run(args, source, shape, run.resources, &mut out)?;
        out.finish()
    };
    crate::run::service::publish(run, result);
    Ok(())
}

/// Report the effective file-domain guarantee for `run` in its active phase.
fn effective_file_domain<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
) -> crate::operator_catalog::concepts::arguments::types::FileDomain
where
    S: Tables,
    P: PlanInputs<S>,
{
    if matches!(run.inputs.phase(), RunPhase::File(_))
        && crate::run::concepts::evaluate::service::bound_node(run.program, run.node).is_ok_and(
            |bound| bound.profile.file_domain == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean,
        )
    {
        crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
    } else {
        crate::operator_catalog::concepts::arguments::types::FileDomain::General
    }
}

/// Evaluate any single-input operation other than `RenderSyntax` into `out`.
pub(crate) fn execute_unary<D, S, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
    operation: &Call,
    step: &StepRecipe,
    source: &S::Reader<'_>,
    shape: &ryo_table::Shape,
    out: &mut S::Writer,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
    R: Resources,
{
    match operation {
        Call::Project(_) => project(source, step, run.buffers, out),
        Call::Closure(arguments) | Call::Follow(arguments) => {
            let partitions = match &arguments.keys {
                EdgeKeys::Written(names) => names.as_slice(),
                EdgeKeys::Unwritten => &[],
            };
            let destinations = if matches!(operation, Call::Closure(_)) {
                Destinations::Reachable
            } else {
                Destinations::Fixed
            };
            graph::traverse(
                &mut run.buffers.as_mut().graph,
                Endpoints {
                    start: &arguments.source,
                    end: &arguments.destination,
                },
                partitions,
                source,
                shape,
                out,
                destinations,
            )
            .map_err(graph::graph_fault)
        }
        Call::Cycles(arguments) => graph::cycles(
            &mut run.buffers.as_mut().graph,
            Endpoints {
                start: &arguments.source,
                end: &arguments.destination,
            },
            source,
            shape,
            out,
        )
        .map_err(graph::graph_fault),
        Call::GroupCount(arguments) => operators::group_count::item::run(
            source,
            shape,
            arguments,
            effective_file_domain(run),
            out,
        ),
        Call::GroupMin(arguments) | Call::GroupMax(arguments) => operators::group_min::item::run(
            source,
            shape,
            arguments,
            if matches!(operation, Call::GroupMax(_)) {
                SortDirection::Descending
            } else {
                SortDirection::Ascending
            },
            effective_file_domain(run),
            out,
        ),
        Call::GroupOrdinal(arguments) => {
            operators::group_ordinal::item::run(source, shape, arguments, out)
        }
        Call::GroupDigest(arguments) => operators::group_digest::item::run(
            source,
            shape,
            arguments,
            run.resources,
            digest_file(&run.inputs.phase()),
            out,
        ),
        Call::Capture(_)
        | Call::SourceMatches(_)
        | Call::Extend(_)
        | Call::Words(_)
        | Call::Prefixes(_)
        | Call::Order(_)
        | Call::Rank(_)
        | Call::FitsRendered(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_)
        | Call::Replace(_) => transform(run, operation, step, source, shape, out),
        Call::Antijoin(_)
        | Call::AsOf(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Difference(_)
        | Call::Intersection(_)
        | Call::OrderedDfs(_)
        | Call::OrderedMatch(_)
        | Call::RenderSyntax(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::SubtreeClass(_)
        | Call::Union(_)
        | Call::Worklist(_) => Err(OperatorFault::WrongOperation),
    }
}

/// Use the worker’s project scratch for the bound source columns.
fn project<S>(
    source: &impl ryo_table::TableColumns,
    step: &StepRecipe,
    worker: &mut crate::run::types::FileBuffers<S>,
    writer: &mut impl ryo_table::TableWrite,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    let BoundOperation::Columns(columns) = &step.data else {
        return Err(OperatorFault::Unbound);
    };
    let state = worker.as_mut();
    operators::project::item::project(
        source,
        columns,
        writer,
        &mut state.projected,
        &mut state.numbers,
    )
}

/// A cross-file digest uses the original all-ones file identity.
fn digest_file(phase: &RunPhase<'_>) -> ryo_table::CellWord {
    match phase {
        RunPhase::File(file) => *file,
        RunPhase::AfterLastFile(_) => u64::MAX.into(),
    }
}

/// The pattern compiled once by this worker's prepared step.
fn pattern(
    data: &BoundOperation,
) -> Result<&Result<regex::bytes::Regex, OperatorFault>, OperatorFault> {
    let BoundOperation::Pattern(pattern) = data else {
        return Err(OperatorFault::Unbound);
    };
    Ok(pattern)
}

/// Evaluate unary field and spelling transforms against their borrowed input.
fn transform<D, S>(
    run: &mut crate::kernels::types::Evaluation<'_, D, S, impl PlanInputs<S>, impl Resources>,
    operation: &Call,
    step: &StepRecipe,
    source: &impl ryo_table::TableRead,
    shape: &ryo_table::Shape,
    out: &mut S::Writer,
) -> Result<(), OperatorFault>
where
    S: Tables,
{
    let phase = run.inputs.phase();
    let resources = &mut *run.resources;
    match operation {
        Call::Capture(arguments) => {
            operators::capture::item::run(arguments, source, shape, &phase, resources, out)
        }
        Call::SourceMatches(arguments) => {
            let pattern = pattern(&step.data)?;
            operators::source_matches::item::run(arguments, pattern, source, shape, resources, out)
        }
        Call::Extend(arguments) => {
            operators::extend::item::run(arguments, source.rows(), resources.symbols(), out)
        }
        Call::Words(arguments) => {
            operators::words::item::run(arguments, source, shape, resources, out)
        }
        Call::Prefixes(arguments) => {
            operators::prefixes::item::run(arguments, source, shape, resources, out)
        }
        Call::Order(arguments) => {
            operators::order::item::run(arguments, source, shape, resources, out)
        }
        Call::Rank(arguments) => {
            let BoundOperation::Ranks(ranks) = &step.data else {
                return Err(OperatorFault::Unbound);
            };
            operators::rank::item::run(arguments, ranks, source, shape, resources, out)
        }
        Call::FitsRendered(arguments) => {
            operators::fits_rendered::item::run(arguments, source, shape, resources, out)
        }
        Call::SpanBetween(arguments) => operators::span_between::item::run(
            arguments,
            source,
            shape,
            <&[u8]>::from(resources.source()).len().into(),
            out,
        ),
        Call::SpanBounds(arguments) => {
            operators::span_bounds::item::run(arguments, source, shape, out)
        }
        Call::Replace(arguments) => {
            let pattern = pattern(&step.data)?;
            operators::replace::item::run(arguments, pattern, source, shape, resources, out)
        }
        Call::Antijoin(_)
        | Call::AsOf(_)
        | Call::Axis(_)
        | Call::Base(_)
        | Call::Closure(_)
        | Call::Cycles(_)
        | Call::Difference(_)
        | Call::Follow(_)
        | Call::GroupCount(_)
        | Call::GroupDigest(_)
        | Call::GroupMax(_)
        | Call::GroupMin(_)
        | Call::GroupOrdinal(_)
        | Call::Intersection(_)
        | Call::OrderedDfs(_)
        | Call::OrderedMatch(_)
        | Call::Project(_)
        | Call::RenderSyntax(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::SubtreeClass(_)
        | Call::Union(_)
        | Call::Worklist(_) => Err(OperatorFault::WrongOperation),
    }
}
