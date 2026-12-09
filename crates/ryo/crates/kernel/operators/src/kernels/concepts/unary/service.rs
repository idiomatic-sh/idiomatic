//! Run a single-input operation against its prepared schema.

use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::kernels::interface::Kernels;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::SortDirection;
use crate::prepare::types::BoundNode;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::schema::publish;
use crate::run::service::RunService;
use crate::run::types::RunPhase;
use crate::stops::interface::Stops;

use instrumentation::Instruments;
use ryo_table::TableWrite as _;
use ryo_table::Tables;

/// Open a single input reader and publish the result of the prepared operation.
pub(crate) fn run<S, P>(
    instruments: &impl Instruments,
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    step: &StepRecipe,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let operation = &node.call;
    let result = {
        let source = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let shape = node
            .source_shapes
            .first()
            .ok_or(OperatorFault::MissingInput)?;
        let mut out = open(run.buffers, run.node, operation, &source)?;
        match operation {
            Call::Project(_) => {
                project(&source, step, run.buffers, &mut out)?;
            }
            Call::Closure(arguments) => operators::closure::item::run(
                arguments,
                &source,
                shape,
                &mut out,
                &mut run.buffers.as_mut().graph,
            )?,
            Call::Follow(arguments) => operators::follow::item::run(
                arguments,
                &source,
                shape,
                &mut out,
                &mut run.buffers.as_mut().graph,
            )?,
            Call::Cycles(arguments) => operators::cycles::item::run(
                arguments,
                &source,
                shape,
                &mut out,
                &mut run.buffers.as_mut().graph,
            )?,
            Call::GroupCount(arguments) => {
                operators::group_count::item::run(&source, shape, arguments, &mut out)?;
            }
            Call::GroupMin(arguments) | Call::GroupMax(arguments) => {
                operators::group_min::item::run(
                    &source,
                    shape,
                    arguments,
                    if matches!(operation, Call::GroupMax(_)) {
                        SortDirection::Descending
                    } else {
                        SortDirection::Ascending
                    },
                    &mut out,
                )?;
            }
            Call::GroupOrdinal(arguments) => {
                operators::group_ordinal::item::run(&source, shape, arguments, &mut out)?;
            }
            Call::GroupDigest(arguments) => {
                operators::group_digest::item::run(
                    &source,
                    shape,
                    arguments,
                    run.resources,
                    digest_file(&run.inputs.phase()),
                    &mut out,
                )?;
            }
            Call::Capture(_)
            | Call::SourceMatches(_)
            | Call::Extend(_)
            | Call::Words(_)
            | Call::Prefixes(_)
            | Call::Order(_)
            | Call::Rank(_)
            | Call::FitsRendered(_)
            | Call::RenderSyntax(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Replace(_) => {
                transform(instruments, run, operation, step, &source, shape, &mut out)?;
            }
            Call::Antijoin(_)
            | Call::AsOf(_)
            | Call::Axis(_)
            | Call::Base(_)
            | Call::Difference(_)
            | Call::Intersection(_)
            | Call::OrderedDfs(_)
            | Call::OrderedMatch(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::SubtreeClass(_)
            | Call::Union(_)
            | Call::Worklist(_) => return Err(OperatorFault::WrongOperation),
        }
        out.finish()
    };
    publish(run, result);
    Ok(())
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

/// Reserve only the columns actually filled through the row writer.
fn open<S>(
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
        let prepared = state
            .prepared
            .get(crate::prepare::schema::plan_index(node).0)
            .and_then(Option::as_ref)
            .ok_or(OperatorFault::NotRun)?;
        let mut out = state.store.write_prefix(prepared, source);
        out.append(source);
        return Ok(out);
    }
    let room = if matches!(operation, Call::GroupCount(_) | Call::GroupDigest(_)) {
        0.into()
    } else {
        source.rows()
    };
    writer(buffers, node, room)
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
    instruments: &impl Instruments,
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
            operators::capture::item::run(arguments, source, shape, &phase, resources, out)?;
        }
        Call::SourceMatches(arguments) => {
            let pattern = pattern(&step.data)?;
            operators::source_matches::item::run(
                arguments, pattern, source, shape, resources, out,
            )?;
        }
        Call::Extend(arguments) => {
            operators::extend::item::run(arguments, source.rows(), resources.symbols(), out)?;
        }
        Call::Words(arguments) => {
            operators::words::item::run(arguments, source, shape, resources, out)?;
        }
        Call::Prefixes(arguments) => {
            operators::prefixes::item::run(arguments, source, shape, resources, out)?;
        }
        Call::Order(arguments) => {
            operators::order::item::run(arguments, source, shape, resources, out)?;
        }
        Call::Rank(arguments) => {
            let BoundOperation::Ranks(ranks) = &step.data else {
                return Err(OperatorFault::Unbound);
            };
            operators::rank::item::run(arguments, ranks, source, shape, resources, out)?;
        }
        Call::FitsRendered(arguments) => {
            operators::fits_rendered::item::run(arguments, source, shape, resources, out)?;
        }
        Call::RenderSyntax(arguments) => {
            let start = instruments.enter(crate::kernels::constants::RENDER);
            let rendered =
                operators::render_syntax::item::run(arguments, source, shape, resources, out);
            instruments.leave(start, &[]);
            rendered?;
        }
        Call::SpanBetween(arguments) => operators::span_between::item::run(
            arguments,
            source,
            shape,
            <&[u8]>::from(resources.source()).len().into(),
            out,
        )?,
        Call::SpanBounds(arguments) => {
            operators::span_bounds::item::run(arguments, source, shape, out)?;
        }
        Call::Replace(arguments) => {
            let pattern = pattern(&step.data)?;
            operators::replace::item::run(arguments, pattern, source, shape, resources, out)?;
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
        | Call::GroupMin(_)
        | Call::GroupMax(_)
        | Call::GroupOrdinal(_)
        | Call::Intersection(_)
        | Call::OrderedDfs(_)
        | Call::OrderedMatch(_)
        | Call::Project(_)
        | Call::Rows(_)
        | Call::Select(_)
        | Call::SubtreeClass(_)
        | Call::Union(_)
        | Call::Worklist(_) => return Err(OperatorFault::WrongOperation),
    }
    Ok(())
}
