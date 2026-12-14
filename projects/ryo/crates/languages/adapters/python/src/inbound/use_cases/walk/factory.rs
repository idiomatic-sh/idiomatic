//! Bind the selected ports to the Python worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::WalkProviderServicePort;

/// Keep every selected dependency for the worker's lifetime.
pub(crate) fn new<S, N, I, B, F, L, A, E, H, R>(
    ports: WalkPorts<S, N, I, B, F, L, A, E, H, R>,
) -> impl WalkProviderServicePort<Instruments = I>
where
    E: crate::domain::fact_notes::interface::FactNotesServicePort,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I> + 'static,
    N: NotesPort + 'static,
    I: ryo_language::Instruments,
    B: BraceFormatPort,
    F: FormatSyntaxPort,
    L: LiteralExpressionPort,
    H: crate::domain::string_annotations::interface::StringAnnotationsServicePort
        + Send
        + Sync
        + 'static,
    R: FillsServicePort<I>,
{
    WalkProviderService::new(ports)
}
