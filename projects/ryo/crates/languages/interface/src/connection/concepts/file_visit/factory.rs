//! Bind the reader's recorder and downstream consumer before parsing.

use super::interface::{FileVisit, ParsedVisitServicePort};
use crate::connection::interface::Fillers;
use crate::connection::service::ParsedVisitService;
use instrumentation::Instruments;

/// Lend a provider's model to this consumer for lazy reads on the registered recorder.
#[must_use = "pass this visitor to the scoped walk"]
pub fn new<'a, W, I, V>(
    instruments: &'a I,
    consumer: &'a mut V,
) -> impl ParsedVisitServicePort<W> + 'a
where
    W: Fillers<Instruments = I>,
    I: Instruments,
    V: FileVisit<Instruments = I>,
{
    ParsedVisitService::new(instruments, consumer)
}
