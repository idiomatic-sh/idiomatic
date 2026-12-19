//! Install the worker's unary dependencies before any file is opened.
use super::interface::UnaryBindingServicePort;
use super::service::UnaryBindingService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryServicePort as CaptureDictionary;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort as OccurrenceSink;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use instrumentation::Instruments;
use ryo_symbols::intern::interface::InternServicePort;

/// Configure single-source operations for the worker.
pub fn new<I, W, D, O, Groups, Graph>(
    kit: I,
    words: W,
    groups: Groups,
    graph: Graph,
    dictionary: D,
    occurrences: O,
) -> impl UnaryBindingServicePort<
    Dictionary = D,
    Occurrences = O,
    Kit = I,
    Groups = Groups,
    Graph = Graph,
> + BindingWordsServicePort<Words = W>
+ Clone
+ Send
+ Sync
where
    I: Instruments,
    W: InternServicePort,
    Groups: RowGroupsServicePort + ProjectionBinding + Clone + Send + Sync,
    Graph: GraphIndexBindingServicePort + Clone + Send + Sync,
    D: CaptureDictionary + Clone + Send + Sync,
    O: OccurrenceSink + Clone + Send + Sync,
{
    UnaryBindingService::new(kit, words, groups, graph, dictionary, occurrences)
}
