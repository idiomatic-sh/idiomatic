//! TOML provider composition for the parser and its per-file tree writer.

use super::interface::SyntaxOutboundPort;
use crate::domain::file_view::interface::FileView;
use crate::domain::syntax::interface::Syntax;
use ryo_language::Instruments;

/// Bind both parser passes to the same grammar and kit as the file readers.
#[must_use = "constructs the TOML syntax adapter and its parser passes"]
pub(crate) fn build_parser<I>(
    instruments: I,
    recorder: impl FileView + Send + Sync + 'static,
    grammar: impl Syntax + Send + Sync + 'static,
    source: impl ryo_language::Trees + Send + Sync + 'static,
) -> impl SyntaxOutboundPort<I>
where
    I: Instruments,
{
    use super::adapters::toml_parser::walk::service::WalkService;
    use super::adapters::toml_parser::writer::service::TomlWriterService;

    let walk = WalkService::new(instruments.clone(), recorder, grammar);
    let writer = TomlWriterService::new(instruments.clone(), source, walk);
    super::factory::toml_parser(instruments, writer)
}
