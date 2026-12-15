//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::types::{JsonScratch, ParserScratch};
use crate::domain::model::interface::ModelServicePort;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::SyntaxServicePort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, M, R, F, G>(
    instruments: I,
    syntax: S,
    language: L,
    grammar: G,
    views: F,
    model: M,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = JsonScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I, Scratch = ParserScratch> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    M: ModelServicePort,
    G: SyntaxServicePort + Send + Sync + 'static,
    F: crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    R: FillsServicePort<I>,
{
    WalkProviderService::new(WalkPorts {
        language,
        grammar,
        model,
        syntax,
        instruments,
        views,
        fills,
    })
}
