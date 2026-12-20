//! Retain the caller's symbols and instruments across active table loans.
use super::interface::UnaryBindingServicePort;
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::render_syntax_kernel::interface::RenderSyntaxKernelServicePort as _;
use crate::kernels::concepts::unary::interface::UnaryServicePort as _;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::kernels::concepts::unary_loan::interface::{
    UnaryInputs, UnaryInputsServicePort, UnaryLoanServicePort,
};
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;

/// Immutable inputs reused by all unary calls.
#[derive(Clone)]
pub(super) struct Policies<I, W, G, Graph, D, O> {
    /// Record operations on the caller's observer.
    instruments: I,
    /// Resolve and intern literals through the selected vocabulary.
    words: W,
    /// Worker grouping strategy.
    groups: G,
    /// Graph loans selected by the caller.
    graph: Graph,
    /// File-local capture strategy.
    dictionary: D,
    /// Source range matching strategy.
    occurrences: O,
}

/// Exclusive inputs held until a dispatch mode is chosen.
type Scan<'a, Source, File, Writer> = (&'a Source, &'a mut File, &'a mut Writer, UnaryScratch<'a>);

/// Retain the configured policies across scans, then borrow the worker for one dispatch.
#[derive(Clone)]
pub(super) struct UnaryBindingService<Owner, Scan = ()> {
    /// Policies at construction, or the selected worker during execution.
    owner: Owner,
    /// One exclusive set of live inputs, present only for an active dispatch.
    scan: Scan,
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph, D, O>
    UnaryBindingService<Policies<I, W, G, Graph, D, O>>
{
    /// Keep the observer and dictionary selected by this worker.
    pub(super) const fn new(
        instruments: I,
        words: W,
        groups: G,
        graph: Graph,
        dictionary: D,
        occurrences: O,
    ) -> Self {
        Self {
            owner: Policies {
                instruments,
                words,
                groups,
                graph,
                dictionary,
                occurrences,
            },
            scan: (),
        }
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph, D, O>
    ObservationServicePort for UnaryBindingService<Policies<I, W, G, Graph, D, O>>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.owner.instruments
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph, D, O>
    BindingWordsServicePort for UnaryBindingService<Policies<I, W, G, Graph, D, O>>
{
    type Words = W;
    fn literals(&self) -> &W {
        &self.owner.words
    }
}

impl<
    I: Instruments,
    W: InternServicePort,
    G: RowGroupsServicePort + ProjectionBinding,
    Graph: GraphIndexBindingServicePort,
    D: CaptureDictionary,
    O: OccurrenceSink,
> UnaryBindingServicePort for UnaryBindingService<Policies<I, W, G, Graph, D, O>>
{
    type Dictionary = D;
    type Occurrences = O;
    fn capture_dictionary(&self) -> &Self::Dictionary {
        &self.owner.dictionary
    }
    fn occurrence_sink(&self) -> &O {
        &self.owner.occurrences
    }
    type Graph = Graph;
    fn graph_reads(&self) -> &Self::Graph {
        &self.owner.graph
    }

    type Dispatch<'scan, Source, File, Writer>
        = UnaryBindingService<&'scan Self, Scan<'scan, Source, File, Writer>>
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

impl<I: Instruments, W, G: RowGroupsServicePort, Graph, D, O> GroupWorkerServicePort
    for UnaryBindingService<Policies<I, W, G, Graph, D, O>>
{
    type Groups = G;
    fn row_groups(&self) -> &Self::Groups {
        self.owner.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::row_groups)).into(),
            || &self.owner.groups,
        )
    }
}

impl<'a, Worker, Source, File, Writer>
    From<(
        &'a Worker,
        &'a Source,
        &'a mut File,
        &'a mut Writer,
        UnaryScratch<'a>,
    )> for UnaryBindingService<&'a Worker, Scan<'a, Source, File, Writer>>
{
    fn from(
        (owner, source, file, writer, scratch): (
            &'a Worker,
            &'a Source,
            &'a mut File,
            &'a mut Writer,
            UnaryScratch<'a>,
        ),
    ) -> Self {
        Self {
            owner,
            scan: (source, file, writer, scratch),
        }
    }
}

impl<'a, Worker, Source, File, Writer> UnaryInputsServicePort<'a>
    for UnaryBindingService<&'a Worker, Scan<'a, Source, File, Writer>>
where
    Worker: UnaryBindingServicePort,
    Source: TableReadServicePort,
    File: FileResourcesServicePort,
    Writer: RowWriteServicePort,
{
    type Worker = Worker;
    type Source = Source;
    type File = File;
    type Writer = Writer;

    fn into_inputs(self) -> UnaryInputs<'a, Worker, Source, File, Writer> {
        let (source, file, writer, scratch) = self.scan;
        UnaryInputs {
            owner: self.owner,
            source,
            file,
            writer,
            scratch,
        }
    }
}

/// Each mode consumes the same worker-selected loan.
impl<'a, Worker, Source, File, Writer> UnaryDispatchServicePort
    for UnaryBindingService<&'a Worker, Scan<'a, Source, File, Writer>>
where
    Self: UnaryLoanServicePort<'a, Writer = Writer>,
    Writer: RowWriteServicePort,
{
    type Writer = Writer;
    fn render(self, args: &RenderSyntaxArguments, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort,
    {
        self.open().render_syntax(args, shape)
    }
    fn columns(self, step: UnaryStep<'_>, shape: &Shape) -> Result<(), OperatorFault>
    where
        Self::Writer: TableWriteServicePort,
    {
        self.open()
            .execute_eager_unary(step.operation, step.recipe, shape)
    }
    fn rows(self, step: UnaryStep<'_>, context: &UnaryContext<'_>) -> Result<(), OperatorFault> {
        self.open()
            .execute_unary(context, step.operation, step.recipe)
    }
}
