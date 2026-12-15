//! Bind the worker to the ports selected at the provider edge.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{GoScratch, WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::roles::interface::RolesServicePort;
use crate::outbound::notes::interface::NotesOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Keep the selected ports for the lifetime of this worker.
pub(crate) fn new<S, N, I, L, F, R, K, B>(
    ports: WalkPorts<S, N, I, L, F, R, K, B>,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = GoScratch<S::Scratch>>
where
    L: LanguageServicePort + Send + Sync + 'static,
    S: SyntaxOutboundPort<I, Scratch: ryo_language::WalkScratch>,
    N: NotesOutboundPort + 'static,
    R: FillsServicePort<I>,
    B: FileViewServicePort<I> + Send + Sync + 'static,
    K: RolesServicePort + Send + Sync + 'static,
    F: crate::domain::fact_notes::interface::FactNotesServicePort,
    I: Instruments,
{
    WalkProviderService::new(ports)
}
