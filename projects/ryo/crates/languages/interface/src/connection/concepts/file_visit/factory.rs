//! Bind one provider's vocabulary and recorder to the reader's buffers and consumer.
use super::interface::ParsedVisitServicePort;
use super::service::NumberedVisitService;
use super::types::NumberedVisitState;
use crate::author::concepts::symbol_table::interface::TokenWordsServicePort;
use crate::connection::concepts::typed_reader::interface::NumberedConsumer;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::interface::Fillers;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// Construct the visitor for a single invocation of the provider.
pub(crate) fn new<'a, 'buffers, W, I, C>(
    provider: &'a W,
    fields: &'a FieldNames,
    state: &'a mut NumberedVisitState<'buffers>,
    consume: &'a mut C,
    lookup: &'a impl TreeLookupServicePort,
    tokens: &'a impl TokenWordsServicePort,
    instruments: &'a I,
) -> impl ParsedVisitServicePort<W> + 'a
where
    'buffers: 'a,
    W: Fillers<Instruments = I>,
    C: NumberedConsumer,
    I: Instruments,
{
    NumberedVisitService::new(
        provider,
        fields,
        state,
        consume,
        lookup,
        tokens,
        instruments,
    )
}
