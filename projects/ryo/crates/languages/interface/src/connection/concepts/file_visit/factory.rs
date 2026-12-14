//! Bind one provider's vocabulary and recorder to the reader's buffers and consumer.

use super::interface::ParsedVisitServicePort;
use super::service::NumberedVisitService;
use super::types::NumberedVisitState;
use crate::connection::concepts::typed_reader::interface::NumberedConsumer;
use crate::connection::concepts::vocabulary::types::FieldNames;
use crate::connection::interface::Fillers;
use crate::connection::types::{NoteRequest, WordRequest};
use instrumentation::Instruments;

/// Construct the visitor for a single invocation of the provider.
pub(crate) fn new<'a, 'buffers, W, I, C>(
    provider: &'a W,
    fields: &'a FieldNames,
    notes_request: NoteRequest,
    words_request: WordRequest,
    state: &'a mut NumberedVisitState<'buffers, I>,
    consume: &'a mut C,
    instruments: &'a I,
) -> impl ParsedVisitServicePort<W> + 'a
where
    'buffers: 'a,
    W: Fillers<Instruments = I>,
    C: NumberedConsumer<Instruments = I>,
    I: Instruments,
{
    NumberedVisitService::new(
        provider,
        fields,
        notes_request,
        words_request,
        state,
        consume,
        instruments,
    )
}
