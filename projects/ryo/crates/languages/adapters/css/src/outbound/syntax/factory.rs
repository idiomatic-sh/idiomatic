//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::cssparser::writer::service::SheetWriterService;
use super::adapters::cssparser::writer::service::WriteSheet;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `cssparser` syntax adapter: Servo's CSS parser.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn cssparser<I>(
    instruments: I,
    writer: impl WriteSheet<I> + Send + Sync,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    super::adapters::cssparser::adapter::SyntaxCssparserAdapter {
        instruments,
        writer,
    }
}

/// Compose stylesheet parsing with the selected readers and provider kit.
pub(crate) fn sheet_writer<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileView + Send + Sync,
    resolver: impl crate::domain::walked_targets::interface::WalkedTargets + Send + Sync,
    trees: impl ryo_language::Trees + Send + Sync,
    grammar: impl crate::domain::syntax::interface::Declarations + Send + Sync,
) -> impl WriteSheet<I> + Send + Sync
where
    I: ryo_language::Instruments,
{
    SheetWriterService::new(instruments, view, resolver, trees, grammar)
}
