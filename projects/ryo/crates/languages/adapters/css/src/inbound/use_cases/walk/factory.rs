//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{CssScratch, ParserScratch};
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxOutboundPort, WalkProviderServicePort,
};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, R, F>(
    instruments: I,
    syntax: S,
    language: L,
    views: F,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = CssScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    L: LanguageServicePort + Send + Sync + 'static,
    R: FillsServicePort<I>,
    F: FileViewServicePort<Instruments = I>,
{
    WalkProviderService::new(WalkPorts {
        language,
        syntax,
        instruments,
        views,
        fills,
    })
}
