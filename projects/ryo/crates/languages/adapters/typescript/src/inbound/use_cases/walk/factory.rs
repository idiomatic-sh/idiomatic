//! Bind TypeScript's selected worker ports.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{EmbeddedReadersServicePort, WalkPorts, WalkProviderService};
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::ScriptParserServicePort;
use crate::outbound::embedded::interface::EmbeddedOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Construct the worker with its caller's ports and bound readers.
pub(crate) fn new<S, E, H, N, I, L, F, R, K, T, M>(
    ports: WalkPorts<S, E, H, N, I, L, F, R, K, T, M>,
) -> impl WalkProviderServicePort<
    Instruments = I,
    Scratch = super::use_case::TypeScriptScratch<S::Projection>,
> + EmbeddedReadersServicePort
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: ScriptParserServicePort<I>,
    E: EmbeddedOutboundPort + 'static,
    H: EmbeddedOutboundPort + 'static,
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
