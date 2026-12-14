//! Bind TypeScript's selected worker ports.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{EmbeddedReaders, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::OrderedFieldNames;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Construct the worker with its caller's ports and bound readers.
pub(crate) fn new<S, E, N, I, L, F, R, K>(
    ports: WalkPorts<S, E, N, I, L, F, R, K>,
) -> impl WalkProviderServicePort<Instruments = I>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    E: EmbeddedReaders,
    R: FillsServicePort<I>,
    K: OrderedFieldNames + Send + Sync + 'static,
    N: NotesPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    WalkProviderService::new(ports)
}
