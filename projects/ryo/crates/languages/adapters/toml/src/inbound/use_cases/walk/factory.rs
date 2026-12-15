//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::types::{ParserScratch, TomlScratch};
use crate::domain::model::interface::Model;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, M, R, F>(
    instruments: I,
    syntax: S,
    language: L,
    views: F,
    model: M,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = TomlScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch>,
    L: LanguageServicePort + Send + Sync + 'static,
    M: Model + Send + Sync + 'static,
    F: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    R: FillsServicePort<I>,
{
    WalkProviderService::new(WalkPorts {
        language,
        syntax,
        instruments,
        views,
        model,
        fills,
    })
}
