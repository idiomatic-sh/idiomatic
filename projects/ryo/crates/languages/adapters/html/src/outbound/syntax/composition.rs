//! Compose the HTML parser and its lexical projection.
use super::adapters::swc_html_parser::writer::service::LexicalWriterService;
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
    let writer = LexicalWriterService::new(instruments.clone());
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
