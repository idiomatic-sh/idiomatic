//! Bind the selected inputs to the `jsonc_parser` syntax adapter.
use super::adapter::SyntaxJsoncParserAdapter;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::ParserScratch;
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Instruments, Trees};

/// Build the parser behind the syntax port.
#[must_use = "returns the jsonc_parser syntax adapter"]
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    source: impl Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    SyntaxJsoncParserAdapter::new(instruments, source, view)
}
