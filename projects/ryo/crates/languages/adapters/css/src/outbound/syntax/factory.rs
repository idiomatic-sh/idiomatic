//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::cssparser::adapter::SyntaxCssparserAdapter;
use super::adapters::cssparser::writer::service::SheetWriterService;

use crate::outbound::syntax::interface::SyntaxPort;

/// The `cssparser` syntax adapter: Servo's CSS parser.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn cssparser<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileView + Send + Sync,
    resolver: impl crate::domain::walked_targets::interface::WalkedTargets + Send + Sync,
    trees: impl ryo_language::Trees + Send + Sync,
    grammar: impl crate::domain::syntax::interface::Declarations + Send + Sync,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
{
    let writer = SheetWriterService::new(instruments.clone(), view, resolver, trees, grammar);
    SyntaxCssparserAdapter::new(instruments, writer)
}
