//! Run single-input operations with the worker’s bound instrumentation.
use super::types::{UnaryContext, UnaryScratch};
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::interface::CaptureKernelServicePort as _;
use crate::operator_catalog::collections::operators::interface::ProjectKernelServicePort as _;
use crate::operator_catalog::collections::operators::interface::{
    ClosureKernelServicePort as _, CyclesKernelServicePort as _,
    FitsRenderedKernelServicePort as _, FollowKernelServicePort as _,
    GroupCountKernelServicePort as _, GroupDigestKernelServicePort as _,
    GroupMaxKernelServicePort as _, GroupMinKernelServicePort as _,
    GroupOrdinalKernelServicePort as _, PrefixesKernelServicePort as _, RankKernelServicePort as _,
    SourceMatchesKernelServicePort as _, WordsKernelServicePort as _,
};
use crate::operator_catalog::collections::operators::interface::{
    ExtendKernelServicePort as _, OrderKernelServicePort as _, ReplaceKernelServicePort as _,
    SpanBetweenKernelServicePort as _, SpanBoundsKernelServicePort as _,
};
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::types::RunPhase;
use instrumentation::Instruments as _;
use operators::interface::RenderSyntaxKernelServicePort as _;
use ryo_table::{
    table_write::interface::TableWriteServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Writer allocation mode for a single-input unary operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UnaryWriterMode {
    /// Copies source prefix columns and appends computed column vectors directly to an eager store writer.
    EagerColumnar,
    /// Emits rows or gathered batches through a lazily opened writer that skips allocation on zero output rows.
    LazyRows,
}

/// Choose whether `operation` writes columnar buffers directly to an eager store writer or lazily by rows.
pub(crate) const fn writer_mode(operation: &Call) -> UnaryWriterMode {
    match operation {
        Call::Extend(_)
        | Call::Order(_)
        | Call::Replace(_)
        | Call::SpanBetween(_)
        | Call::SpanBounds(_) => UnaryWriterMode::EagerColumnar,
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
pub(crate) fn lazy_room(
    operation: &Call,
    source_rows: ryo_table::table::types::RowCount,
) -> ryo_table::table::types::RowCount {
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

/// Reserve only the columns actually filled through the row writer.
pub(crate) fn open<S>(
    buffers: &mut crate::run::types::FileBuffers<S>,
    node: crate::steps::types::PlanNodeId,
    operation: &Call,
    source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
) -> Result<S::Writer, OperatorFault>
where
    S: Tables,
{
    let state = &mut buffers.scratch;
    if matches!(
        operation,
        Call::Extend(_) | Call::Replace(_) | Call::SpanBetween(_) | Call::SpanBounds(_)
    ) {
        let &slot = state.prepared.get(&node).ok_or(OperatorFault::NotRun)?;
        let Some(prepared) = state.prepared_shapes.get(slot.0) else {
            return Err(OperatorFault::NotRun);
        };
        let mut out = buffers
            .store
            .write_prefix(prepared, source.width(), source.rows());
        RowWriteServicePort::append(&mut out, source);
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

/// Report the effective file-domain guarantee for `run` in its active phase.
pub(crate) fn effective_file_domain<D, S, P, R>(
    run: &crate::kernels::types::Evaluation<'_, D, S, P, R>,
) -> crate::operands::types::FileDomain
where
    S: Tables,
    P: PlanInputs<S>,
{
    if matches!(run.inputs.phase(), RunPhase::File(_))
        && crate::run::concepts::evaluate::service::bound_node(run.program, run.node).is_ok_and(
            |bound| {
                bound.profile.file_domain == crate::operands::types::FileDomain::SingleFileClean
            },
        )
    {
        crate::operands::types::FileDomain::SingleFileClean
    } else {
        crate::operands::types::FileDomain::General
    }
}

/// A cross-file digest uses the original all-ones file identity.
fn digest_file(phase: &RunPhase<'_>) -> ryo_table::table::types::CellWord {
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

impl<
    Owner: ObservationServicePort
        + crate::compare::concepts::select_binding::interface::SelectBindingServicePort,
> UnaryServicePort for Owner
{
    /// Run `RenderSyntax` over an already-opened source reader and publish its finished table.
    fn run_render<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &crate::prepare::types::BoundNode,
        args: &crate::operator_catalog::types::RenderSyntaxArguments,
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
            self.render_syntax(args, source, shape, run.resources, &mut out)?;
            out.finish()
        };
        crate::run::service::publish(run, result);
        Ok(())
    }

    /// Write a whole column for each selected unary transform.
    fn execute_eager_unary<R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        operation: &Call,
        step: &StepRecipe,
        source: &impl ryo_table::table_read::interface::TableReadServicePort,
        shape: &ryo_table::table::schema::Shape,
        out: &mut impl ryo_table::table_write::interface::TableWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        R: Resources,
    {
        let resources = &mut *ctx.resources;
        match operation {
            Call::Extend(arguments) => {
                self.extend(arguments, source.rows(), resources.symbols(), out)
            }
            Call::Order(arguments) => self.order(arguments, source, shape, resources, out),
            Call::SpanBetween(arguments) => self.span_between(
                arguments,
                source,
                shape,
                <&[u8]>::from(resources.source()).len().into(),
                out,
            ),
            Call::SpanBounds(arguments) => self.span_bounds(arguments, source, shape, out),
            Call::Replace(arguments) => {
                let pattern = pattern(&step.data)?;
                self.replace(arguments, pattern, source, shape, resources.symbols(), out)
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
            | Call::Worklist(_) => Err(OperatorFault::WrongOperation),
        }
    }
    /// Evaluate a row-emitting unary operator against its borrowed input.
    fn execute_unary<S, R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        scratch: &mut UnaryScratch<'_>,
        operation: &Call,
        step: &StepRecipe,
        source: &S::Reader<'_>,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        R: Resources,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::execute_unary)).into(),
            || {
                let shape = ctx.shape;
                match operation {
                    Call::Project(_) => self.project_bound(source, step, scratch, out),
                    Call::Closure(arguments) => {
                        self.closure(arguments, scratch.graph, source, shape, out)
                    }
                    Call::Follow(arguments) => {
                        self.follow(arguments, scratch.graph, source, shape, out)
                    }
                    Call::Cycles(arguments) => {
                        self.cycles(arguments, scratch.graph, source, shape, out)
                    }
                    Call::GroupCount(arguments) => {
                        self.group_count(source, shape, arguments, ctx.file_domain, out)
                    }
                    Call::GroupMin(arguments) => {
                        self.group_min(source, shape, arguments, ctx.file_domain, out)
                    }
                    Call::GroupMax(arguments) => {
                        self.group_max(source, shape, arguments, ctx.file_domain, out)
                    }
                    Call::GroupOrdinal(arguments) => {
                        self.group_ordinal(source, shape, arguments, out)
                    }
                    Call::GroupDigest(arguments) => self.group_digest(
                        source,
                        shape,
                        arguments,
                        ctx.resources,
                        digest_file(&ctx.phase),
                        out,
                    ),
                    Call::Capture(_)
                    | Call::SourceMatches(_)
                    | Call::Words(_)
                    | Call::Prefixes(_)
                    | Call::Rank(_)
                    | Call::FitsRendered(_) => {
                        self.transform(ctx, operation, step, source, shape, out)
                    }
                    Call::Antijoin(_)
                    | Call::AsOf(_)
                    | Call::Axis(_)
                    | Call::Base(_)
                    | Call::Difference(_)
                    | Call::Extend(_)
                    | Call::Intersection(_)
                    | Call::Order(_)
                    | Call::OrderedDfs(_)
                    | Call::OrderedMatch(_)
                    | Call::RenderSyntax(_)
                    | Call::Replace(_)
                    | Call::Rows(_)
                    | Call::Select(_)
                    | Call::SpanBetween(_)
                    | Call::SpanBounds(_)
                    | Call::SubtreeClass(_)
                    | Call::Union(_)
                    | Call::Worklist(_) => Err(OperatorFault::WrongOperation),
                }
            },
        )
    }
    /// Use the worker’s project scratch for the bound source columns.
    fn project_bound(
        &self,
        source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        step: &StepRecipe,
        scratch: &mut UnaryScratch<'_>,
        writer: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault> {
        let BoundOperation::Columns(columns) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        self.project(source, columns, writer, scratch.projected, scratch.numbers)
    }
    /// Evaluate row-emitting unary field and spelling transforms against their borrowed input.
    fn transform<R>(
        &self,
        ctx: &mut UnaryContext<'_, R>,
        operation: &Call,
        step: &StepRecipe,
        source: &impl ryo_table::table_read::interface::TableReadServicePort,
        shape: &ryo_table::table::schema::Shape,
        out: &mut impl RowWriteServicePort,
    ) -> Result<(), OperatorFault>
    where
        R: Resources,
    {
        let phase = &ctx.phase;
        let resources = &mut *ctx.resources;
        match operation {
            Call::Capture(arguments) => {
                self.capture(arguments, source, shape, phase, resources, out)
            }
            Call::SourceMatches(arguments) => {
                let pattern = pattern(&step.data)?;
                self.source_matches(arguments, pattern, source, shape, resources, out)
            }
            Call::Words(arguments) => self.words(arguments, source, shape, resources, out),
            Call::Prefixes(arguments) => {
                self.prefixes(arguments, source, shape, resources.symbols(), out)
            }
            Call::Rank(arguments) => {
                let BoundOperation::Ranks(ranks) = &step.data else {
                    return Err(OperatorFault::Unbound);
                };
                self.rank(arguments, ranks, source, shape, resources, out)
            }
            Call::FitsRendered(arguments) => self.fits_rendered(
                arguments,
                source,
                shape,
                resources.words(),
                resources.source(),
                out,
            ),
            Call::Antijoin(_)
            | Call::AsOf(_)
            | Call::Axis(_)
            | Call::Base(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Difference(_)
            | Call::Extend(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Intersection(_)
            | Call::Order(_)
            | Call::OrderedDfs(_)
            | Call::OrderedMatch(_)
            | Call::Project(_)
            | Call::RenderSyntax(_)
            | Call::Replace(_)
            | Call::Rows(_)
            | Call::Select(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::SubtreeClass(_)
            | Call::Union(_)
            | Call::Worklist(_) => Err(OperatorFault::WrongOperation),
        }
    }
}
