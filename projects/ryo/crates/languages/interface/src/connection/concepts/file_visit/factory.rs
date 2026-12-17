//! Bind one provider's vocabulary and recorder to the reader's buffers and consumer.
use super::interface::FileVisitServicePort;
use super::service::FileVisitService;
use super::types::NumberedVisitState;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::connection::concepts::facts::interface::FactsServicePort;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::vocabulary::types::FieldNames;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Construct the visitor for a single invocation of the provider.
pub fn new<'a, 'buffers, W, I, C>(
    provider: impl FactsServicePort<Worker = W> + 'a,
    fields: &'a FieldNames,
    state: &'a mut NumberedVisitState<'buffers>,
    consume: &'a mut C,
    lookup: &'a impl TreeLookupServicePort,
    tokens: &'a impl TokenWordsServicePort,
    instruments: &'a I,
) -> impl FileVisitServicePort<W> + 'a
where
    'buffers: 'a,
    W: Fillers<Instruments = I>,
    C: NumberedConsumer,
    I: Instruments,
{
    FileVisitService::new(
        provider,
        fields,
        state,
        consume,
        lookup,
        tokens,
        instruments,
    )
}
