//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::toml_parser::adapter::SyntaxTomlParserAdapter;
use super::adapters::toml_parser::writer::service::ParseEvents;
use super::interface::SyntaxOutboundPort;

/// The TOML parser with its event pass selected by the provider.
#[must_use = "constructs the toml_parser syntax adapter"]
pub(crate) fn toml_parser<I>(
    instruments: I,
    writer: impl ParseEvents<I> + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxTomlParserAdapter::new(instruments, writer)
}
