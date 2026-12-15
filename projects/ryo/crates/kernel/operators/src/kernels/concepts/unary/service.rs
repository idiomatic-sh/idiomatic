//! Run single-input operations with the worker’s bound instrumentation.
use super::types::{UnaryContext, UnaryScratch};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::capture_kernel::interface::CaptureKernelServicePort as _;
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort as _;
use crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort as _;
use crate::kernels::concepts::extend_kernel::interface::ExtendKernelServicePort as _;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort as _;
use crate::kernels::concepts::follow_kernel::interface::FollowKernelServicePort as _;
use crate::kernels::concepts::group_count_kernel::interface::GroupCountKernelServicePort as _;
use crate::kernels::concepts::group_digest_kernel::interface::GroupDigestKernelServicePort as _;
use crate::kernels::concepts::group_max_kernel::interface::GroupMaxKernelServicePort as _;
use crate::kernels::concepts::group_min_kernel::interface::GroupMinKernelServicePort as _;
use crate::kernels::concepts::group_ordinal_kernel::interface::GroupOrdinalKernelServicePort as _;
use crate::kernels::concepts::order_kernel::interface::OrderKernelServicePort as _;
use crate::kernels::concepts::prefixes_kernel::interface::PrefixesKernelServicePort as _;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort as _;
use crate::kernels::concepts::rank_kernel::interface::RankKernelServicePort as _;
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::kernels::concepts::replace_kernel::interface::ReplaceKernelServicePort as _;
use crate::kernels::concepts::source_matches_kernel::interface::SourceMatchesKernelServicePort as _;
use crate::kernels::concepts::span_between_kernel::interface::SpanBetweenKernelServicePort as _;
use crate::kernels::concepts::span_bounds_kernel::interface::SpanBoundsKernelServicePort as _;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::kernels::concepts::words_kernel::interface::WordsKernelServicePort as _;
use crate::kernels::types::Evaluation;
use crate::operands::types::FileDomain;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::writers::interface::WriterStoreServicePort as _;
use crate::run::types::{FileBuffers, RunPhase};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use regex::bytes::Regex;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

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
pub(crate) fn lazy_room(operation: &Call, source_rows: RowCount) -> RowCount {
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
    buffers: &mut FileBuffers<S>,
    node: PlanNodeId,
    operation: &Call,
    source: &impl TableColumnsServicePort,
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
    buffers.store.writer(&mut buffers.scratch, node, room)
}

/// Report the effective file-domain guarantee for `run` in its active phase.
pub(crate) fn effective_file_domain<D, S, P, R>(run: &Evaluation<'_, D, S, P, R>) -> FileDomain
where
    S: Tables,
    P: PlanInputsServicePort<S>,
{
    if matches!(run.inputs.phase(), RunPhase::File(_))
        && crate::run::concepts::evaluate::service::bound_node(run.program, run.node)
            .is_ok_and(|bound| bound.profile.file_domain == FileDomain::SingleFileClean)
    {
        FileDomain::SingleFileClean
    } else {
        FileDomain::General
    }
}

/// A cross-file digest uses the original all-ones file identity.
fn digest_file(phase: &RunPhase<'_>) -> CellWord {
    match phase {
        RunPhase::File(file) => *file,
        RunPhase::AfterLastFile(_) => u64::MAX.into(),
    }
}

/// The pattern compiled once by this worker's prepared step.
fn pattern(data: &BoundOperation) -> Result<&Result<Regex, OperatorFault>, OperatorFault> {
    let BoundOperation::Pattern(pattern) = data else {
        return Err(OperatorFault::Unbound);
    };
    Ok(pattern)
}

/// A single execution over an already-opened source and output.
pub(super) struct UnaryService<'a, I, Worker, Source, File, Writer> {
    /// Observer selected for unary dispatch.
    kit: &'a I,
    /// Configured graph, projection and word operations.
    owner: &'a Worker,
    /// The selected source.
    source: &'a Source,
    /// Active file dictionary and rendering capabilities.
    file: &'a mut File,
    /// Writer tied to this result.
    writer: &'a mut Writer,
}
impl<'a, I: Instruments, Worker, Source, File, Writer>
    UnaryService<'a, I, Worker, Source, File, Writer>
{
    /// Retain the worker's inputs without allocating or extending their lifetime.
    pub(super) const fn new(
        kit: &'a I,
        owner: &'a Worker,
        source: &'a Source,
        file: &'a mut File,
        writer: &'a mut Writer,
    ) -> Self {
        Self {
            kit,
            owner,
            source,
            file,
            writer,
        }
    }
}

impl<'scan, I: Instruments, Worker, Source, File, Writer> UnaryServicePort<'scan>
    for UnaryService<'scan, I, Worker, Source, File, Writer>
where
    Worker: ObservationServicePort + BindingWordsServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    type Worker = Worker;
    type Source = Source;
    type File = File;
    type Writer = Writer;
    fn worker(&self) -> &'scan Worker {
        self.owner
    }
    fn active_io(&mut self) -> UnaryIo<'_, Source, File, Writer> {
        UnaryIo {
            source: self.source,
            resources: self.file,
            writer: self.writer,
        }
    }
    /// Write a whole column for each selected unary transform.
    fn execute_eager_unary(
        &mut self,
        operation: &Call,
        step: &StepRecipe,
        shape: &Shape,
    ) -> Result<(), OperatorFault>
    where
        Writer: TableWriteServicePort,
    {
        match operation {
            Call::Extend(arguments) => self.extend(arguments),
            Call::Order(arguments) => self.order(arguments, shape),
            Call::SpanBetween(arguments) => self.span_between(arguments, shape),
            Call::SpanBounds(arguments) => self.span_bounds(arguments, shape),
            Call::Replace(arguments) => {
                let pattern = pattern(&step.data)?;
                self.replace(arguments, pattern, shape)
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
    fn execute_unary(
        &mut self,
        ctx: &UnaryContext<'_>,
        scratch: &mut UnaryScratch<'_>,
        operation: &Call,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::execute_unary)).into(),
            || {
                let shape = ctx.shape;
                match operation {
                    Call::Project(_) => self.project_bound(step, scratch),
                    Call::Closure(arguments) => self.closure(arguments, scratch.graph, shape),
                    Call::Follow(arguments) => self.follow(arguments, scratch.graph, shape),
                    Call::Cycles(arguments) => self.cycles(arguments, scratch.graph, shape),
                    Call::GroupCount(arguments) => {
                        self.group_count(shape, arguments, ctx.file_domain)
                    }
                    Call::GroupMin(arguments) => self.group_min(shape, arguments, ctx.file_domain),
                    Call::GroupMax(arguments) => self.group_max(shape, arguments, ctx.file_domain),
                    Call::GroupOrdinal(arguments) => self.group_ordinal(shape, arguments),
                    Call::GroupDigest(arguments) => {
                        self.group_digest(shape, arguments, digest_file(&ctx.phase))
                    }
                    Call::Capture(_)
                    | Call::SourceMatches(_)
                    | Call::Words(_)
                    | Call::Prefixes(_)
                    | Call::Rank(_)
                    | Call::FitsRendered(_) => self.transform(ctx, operation, step),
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
        &mut self,
        step: &StepRecipe,
        scratch: &mut UnaryScratch<'_>,
    ) -> Result<(), OperatorFault> {
        let BoundOperation::Columns(columns) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        self.owner.project(
            self.source,
            columns,
            self.writer,
            scratch.projected,
            scratch.numbers,
        )
    }
    /// Evaluate row-emitting unary field and spelling transforms against their borrowed input.
    fn transform(
        &mut self,
        ctx: &UnaryContext<'_>,
        operation: &Call,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault> {
        let shape = ctx.shape;
        let phase = &ctx.phase;
        match operation {
            Call::Capture(arguments) => self.capture(arguments, shape, phase),
            Call::SourceMatches(arguments) => {
                let pattern = pattern(&step.data)?;
                self.source_matches(arguments, pattern, shape)
            }
            Call::Words(arguments) => self.words(arguments, shape),
            Call::Prefixes(arguments) => self.prefixes(arguments, shape),
            Call::Rank(arguments) => {
                let BoundOperation::Ranks(ranks) = &step.data else {
                    return Err(OperatorFault::Unbound);
                };
                self.rank(arguments, ranks, shape)
            }
            Call::FitsRendered(arguments) => self.fits_rendered(arguments, shape),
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
