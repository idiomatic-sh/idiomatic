//! Compose the HTML parser and its lexical projection.
use super::interface::SyntaxPort;
use crate::domain::bases::service::BasesService;
use crate::domain::syntax::interface::{Attributes, Properties};
use ryo_language::Instruments;
use ryo_language::author::concepts::targets::service::TargetResolutionService;

/// Select the parser's source reader and document URL resolution.
#[must_use = "constructs the syntax adapter with the selected readers and kit"]
pub(crate) fn build_syntax<I>(
    instruments: I,
    grammar: impl Attributes + Properties + Send + Sync,
) -> impl SyntaxPort
where
    I: Instruments,
{
    let writer = super::adapters::swc_html_parser::writer::service::LexicalWriterService::new(
        instruments.clone(),
    );
    build_syntax_with(instruments, grammar, writer)
}

/// Bind the chosen lexical projection to the provider's document readers.
#[must_use = "returns the parser with the chosen lexical writer"]
pub(crate) fn build_syntax_with<I>(
    instruments: I,
    grammar: impl Attributes + Properties + Send + Sync,
    writer: impl super::adapters::swc_html_parser::writer::service::WriteLexical + Send + Sync,
) -> impl SyntaxPort
where
    I: Instruments,
{
    super::factory::swc_html_parser(
        instruments.clone(),
        writer,
        grammar,
        BasesService::new(
            TargetResolutionService::owned(instruments.clone()),
            ryo_language::TargetsService,
            instruments.clone(),
        ),
        ryo_language::SourceTextService::owned(instruments),
    )
}
