//! Retain the caller's symbols and instruments across active table loans.
use super::interface::UnaryBindingServicePort;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary::service::UnaryService;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionBindingServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;

/// Immutable inputs reused by all unary calls.
#[derive(Clone)]
pub(super) struct UnaryBindingService<I, W, G, Graph> {
    /// Record operations on the caller's observer.
    instruments: I,
    /// Resolve and intern literals through the selected vocabulary.
    words: W,
    /// Worker grouping strategy.
    groups: G,
    /// Graph loans selected by the caller.
    graph: Graph,
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph>
    UnaryBindingService<I, W, G, Graph>
{
    /// Keep the observer and dictionary selected by this worker.
    pub(super) const fn new(instruments: I, words: W, groups: G, graph: Graph) -> Self {
        Self {
            instruments,
            words,
            groups,
            graph,
        }
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph> ObservationServicePort
    for UnaryBindingService<I, W, G, Graph>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph> BindingWordsServicePort
    for UnaryBindingService<I, W, G, Graph>
{
    type Words = W;
    fn literals(&self) -> &W {
        &self.words
    }
}

impl<
    I: Instruments,
    W: InternServicePort,
    G: RowGroupsServicePort,
    Graph: GraphIndexBindingServicePort,
> UnaryBindingServicePort for UnaryBindingService<I, W, G, Graph>
{
    type Graph = Graph;
    fn graph_reads(&self) -> &Self::Graph {
        &self.graph
    }

    type Dispatch<'scan, Source, File, Writer>
        = UnaryService<'scan, I, Self, Source, File, Writer>
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

impl<I: Instruments, W, G: RowGroupsServicePort, Graph> GroupWorkerServicePort
    for UnaryBindingService<I, W, G, Graph>
{
    type Groups = G;
    fn row_groups(&self) -> &Self::Groups {
        self.instruments.measure_leaf(
            concat!(module_path!(), stringify!(::row_groups)).into(),
            || &self.groups,
        )
    }
}

impl<I: Instruments, W: InternServicePort, G: RowGroupsServicePort, Graph>
    ProjectionBindingServicePort for UnaryBindingService<I, W, G, Graph>
{
    type Policy = Self;
    fn projection_policy(&self) -> &Self {
        self
    }
    type Projection<'a, Source, Writer>
        = ProjectWriter<'a, Self, Source, Writer>
    where
        Self: 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}
