//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::toml_parser::adapter::SyntaxTomlParserAdapter;
use super::adapters::toml_parser::types::TomlPasses;
use super::interface::SyntaxPort;

/// The `toml_parser` syntax adapter: the parser of the `toml` crate.
#[must_use = "constructs the toml_parser syntax adapter"]
pub(crate) fn toml_parser<I>(
    instruments: I,
    recorder: impl crate::domain::file_view::interface::RecordDecoded + Send + Sync + 'static,
    source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    SyntaxTomlParserAdapter {
        recorder,
        passes: TomlPasses {
            source,
            instruments,
        },
    }
}
