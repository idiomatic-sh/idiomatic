//! Compose the HTML parser and its lexical projection.
use super::interface::SyntaxOutboundPort;
use crate::domain::bases::interface::Bases;
use crate::domain::syntax::interface::{Attributes, Properties};
use ryo_language::Instruments;

/// Bind the lexical writer to the provider's grammar, document base and source reader.
#[must_use = "constructs the syntax adapter with the selected readers and kit"]
pub(crate) fn build_parser<I>(
    instruments: I,
    grammar: impl Attributes + Properties + Send + Sync,
    bases: impl Bases + Send + Sync,
    source: impl ryo_language::Trees + Send + Sync,
) -> impl SyntaxOutboundPort
where
    I: Instruments,
{
    let writer = super::adapters::swc_html_parser::writer::service::LexicalWriterService::new(
        instruments.clone(),
    );
    super::factory::swc_html_parser(instruments, writer, grammar, bases, source)
}
