//! Run single-input operations with the worker’s bound instrumentation.
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::capture_kernel::interface::CaptureKernelServicePort as _;
use crate::kernels::concepts::closure_kernel::interface::ClosureKernelServicePort as _;
use crate::kernels::concepts::cycles_kernel::interface::CyclesKernelServicePort as _;
use crate::kernels::concepts::extend_kernel::interface::ExtendKernelServicePort as _;
use crate::kernels::concepts::fits_rendered_kernel::interface::FitsRenderedKernelServicePort as _;
use crate::kernels::concepts::follow_kernel::interface::FollowKernelServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphPublishServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_traversal::interface::GraphTraversalServicePort;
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
use crate::kernels::concepts::render_syntax_kernel::interface::RenderSyntaxKernelServicePort as _;
use crate::kernels::concepts::replace_kernel::interface::ReplaceKernelServicePort as _;
use crate::kernels::concepts::source_matches_kernel::interface::SourceMatchesKernelServicePort as _;
use crate::kernels::concepts::span_between_kernel::interface::SpanBetweenKernelServicePort as _;
use crate::kernels::concepts::span_bounds_kernel::interface::SpanBoundsKernelServicePort as _;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::concepts::unary_binding::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::kernels::concepts::words_kernel::interface::WordsKernelServicePort as _;
use crate::kernels::schema::{Destinations, Endpoints};
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryService;

use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkService;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::run::types::RunPhase;
use instrumentation::Instruments;
use regex::bytes::Regex;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnName;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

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
pub(crate) struct UnaryService<'a, I, Worker, Source, File, Writer> {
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
    /// Exclusive worker buffers for projection and traversal.
    scratch: UnaryScratch<'a>,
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
        scratch: UnaryScratch<'a>,
    ) -> Self {
        Self {
            kit,
            owner,
            source,
            file,
            writer,
            scratch,
        }
    }
}

impl<'scan, I: Instruments, Worker, Source, File, Writer> UnaryServicePort<'scan>
    for UnaryService<'scan, I, Worker, Source, File, Writer>
where
    Worker: UnaryBindingServicePort + BindingWordsServicePort,
    Worker::Groups: ProjectionBindingServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    type Worker = Worker;
    type Source = Source;
    type File = File;
    type Captures<'a>
        = CaptureDictionaryService<'a, File>
    where
        File: 'a;
    type Matches<'a, Emit>
        = OccurrenceSinkService<'a, File, Emit>
    where
        File: 'a,
        Emit: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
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
        operation: &Call,
        step: &StepRecipe,
    ) -> Result<(), OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::execute_unary)).into(),
            || {
                let shape = ctx.shape;
                match operation {
                    Call::Project(_) => self.project_bound(step),
                    Call::Closure(arguments) => self.closure(arguments, shape),
                    Call::Follow(arguments) => self.follow(arguments, shape),
                    Call::Cycles(arguments) => self.cycles(arguments, shape),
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
    fn project_bound(&mut self, step: &StepRecipe) -> Result<(), OperatorFault> {
        let BoundOperation::Columns(columns) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        <Worker::Groups as ProjectionBindingServicePort>::Projection::from((
            self.owner,
            self.source,
            &mut *self.writer,
        ))
        .project(columns, self.scratch.projected, self.scratch.numbers)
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

impl<'scan, I: Instruments, Worker, Source, File, Writer> GraphTraversalServicePort<'scan>
    for UnaryService<'scan, I, Worker, Source, File, Writer>
where
    Worker: UnaryBindingServicePort,
    Source: TableReadServicePort,
    Writer: RowWriteServicePort,
{
    type Kit = I;
    fn graph_observer(&self) -> &'scan I {
        self.kit
    }
    fn reach(
        &mut self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        destinations: Destinations,
    ) -> Result<(), OperatorFault> {
        let scratch = &mut *self.scratch.graph;
        let graph = self.owner.graph_reads();
        let columns = <Worker::Graph as GraphIndexBindingServicePort>::Index::from((
            graph,
            self.source,
            &mut *scratch,
        ))
        .index_graph(endpoints, partitions, shape, destinations)?;
        <Worker::Graph as GraphIndexBindingServicePort>::Publish::from((
            graph,
            &columns,
            scratch,
            &mut *self.writer,
        ))
        .write_graph(destinations)
        .map_err(OperatorFault::from)
    }
    fn cyclic_vertices(
        &mut self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let scratch = &mut *self.scratch.graph;
        let edges = <Worker::Graph as GraphIndexBindingServicePort>::Edges::from((
            self.owner.graph_reads(),
            self.source,
        ))
        .component_edges(endpoints, shape)?;
        self.writer
            .emit_components(&mut scratch.components, edges)
            .map_err(OperatorFault::from)
    }
}

impl<I: Instruments, Worker, Source, File, Writer> UnaryDispatchServicePort
    for UnaryService<'_, I, Worker, Source, File, Writer>
where
    Worker: UnaryBindingServicePort + BindingWordsServicePort,
    Worker::Groups: ProjectionBindingServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    type Writer = Writer;
    fn render(mut self, args: &RenderSyntaxArguments, shape: &Shape) -> Result<(), OperatorFault>
    where
        Writer: TableWriteServicePort,
    {
        self.render_syntax(args, shape)
    }
    fn columns(mut self, step: UnaryStep<'_>, shape: &Shape) -> Result<(), OperatorFault>
    where
        Writer: TableWriteServicePort,
    {
        self.execute_eager_unary(step.operation, step.recipe.as_ref(), shape)
    }
    fn rows(
        mut self,
        step: UnaryStep<'_>,
        context: &UnaryContext<'_>,
    ) -> Result<(), OperatorFault> {
        self.execute_unary(context, step.operation, step.recipe.as_ref())
    }
}
