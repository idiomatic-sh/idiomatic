//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, R, F>(
    instruments: I,
    syntax: S,
    language: L,
    views: F,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ()>,
    L: LanguageServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<I> + Send + Sync + 'static,
{
    WalkProviderService::new(WalkPorts {
        language,
        syntax,
        instruments,
        views,
        fills,
    })
}
