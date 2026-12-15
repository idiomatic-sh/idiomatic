//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownScratch;
use crate::domain::file_view::types::ParserScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, F, R>(
    instruments: I,
    syntax: S,
    language: L,
    views: F,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = MarkdownScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    F: FileViewServicePort<Instruments = I>,
    R: FillsServicePort<I>,
{
    WalkProviderService::new(WalkPorts {
        language,
        syntax,
        instruments,
        views,
        fills,
    })
}
