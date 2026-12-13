//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::toml_parser::adapter::SyntaxTomlParserAdapter;
use super::adapters::toml_parser::walk::service::{Walk, WalkService};
use super::adapters::toml_parser::writer::service::{ParseEvents, TomlWriterService};
use super::interface::SyntaxPort;
use crate::domain::file_view::interface::FileView;
use crate::domain::syntax::interface::Syntax;

/// The TOML parser with its event pass selected by the provider.
#[must_use = "constructs the toml_parser syntax adapter"]
pub(crate) fn toml_parser<I>(
    instruments: I,
    writer: impl ParseEvents<I> + Send + Sync + 'static,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxTomlParserAdapter::new(instruments, writer)
}

/// Bind the numbered tree sink without exposing the parser library to the provider.
pub(crate) fn numbered_walk<I>(
    instruments: I,
    recorder: impl FileView + Send + Sync + 'static,
    grammar: impl Syntax + Send + Sync + 'static,
) -> impl Walk<I> + Send + Sync
where
    I: ryo_language::Instruments,
{
    WalkService::new(instruments, recorder, grammar)
}

/// Bind the event pass to the provider's selected tree sink.
pub(crate) fn toml_writer<I>(
    instruments: I,
    source: impl ryo_language::Trees + Send + Sync + 'static,
    walk: impl Walk<I> + Send + Sync + 'static,
) -> impl ParseEvents<I> + Send + Sync
where
    I: ryo_language::Instruments,
{
    TomlWriterService::new(instruments, source, walk)
}
