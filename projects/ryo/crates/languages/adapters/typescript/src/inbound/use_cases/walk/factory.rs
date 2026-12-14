//! Bind TypeScript's selected worker ports.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{EmbeddedReadersServicePort, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::FieldsServicePort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Construct the worker with its caller's ports and bound readers.
pub(crate) fn new<S, E, N, I, L, F, R, K, T, M>(
    ports: WalkPorts<S, E, N, I, L, F, R, K, T, M>,
) -> impl WalkProviderServicePort<Instruments = I>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    E: EmbeddedReadersServicePort,
    R: FillsServicePort<I>,
    T: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    M: crate::domain::model::interface::ModelServicePort<Instruments = I>,
    K: FieldsServicePort + Send + Sync + 'static,
    N: NotesOutboundPort + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    WalkProviderService::new(ports)
}
