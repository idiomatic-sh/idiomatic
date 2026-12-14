//! Bind the provider-selected collaborators to the walk worker.

use super::readers::fills::interface::FillsServicePort;
use super::use_case::{WalkPorts, WalkProviderService};
use crate::domain::file_view::types::{FileViews, JsonScratch};
use crate::domain::model::interface::Model;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::walk::interface::{LanguageServicePort, WalkProviderServicePort};

/// Each reader keeps a single worker across all of its files.
pub(crate) fn new<I, S, L, M, R>(
    instruments: I,
    syntax: S,
    language: L,
    views: FileViews<I>,
    model: M,
    fills: R,
) -> impl WalkProviderServicePort<Instruments = I, Scratch = JsonScratch>
where
    I: ryo_language::Instruments,
    S: SyntaxOutboundPort<I> + 'static,
    L: LanguageServicePort + Send + Sync + 'static,
    M: Model + Send + Sync + 'static,
    R: FillsServicePort<I>,
{
    WalkProviderService::new(WalkPorts {
        language,
        model,
        syntax,
        instruments,
        views,
        fills,
    })
}
