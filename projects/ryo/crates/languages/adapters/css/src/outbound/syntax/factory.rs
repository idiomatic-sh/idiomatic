//! Builds the syntax adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

use super::adapters::cssparser::types::SheetWriter;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `cssparser` syntax adapter: Servo's CSS parser.
#[must_use = "discarding the constructed adapter drops the parser"]
pub(crate) fn cssparser<I, V, R, T>(
    instruments: I,
    view: V,
    resolver: R,
    trees: T,
) -> impl SyntaxPort<I>
where
    I: ryo_language::Instruments,
    V: crate::domain::file_view::interface::FileView + Send + Sync,
    R: crate::domain::walked_targets::interface::WalkedTargets + Send + Sync,
    T: ryo_language::Trees + Send + Sync,
{
    super::adapters::cssparser::adapter::SyntaxCssparserAdapter {
        instruments: instruments.clone(),
        writer: SheetWriter {
            view,
            resolver,
            trees,
            instruments,
        },
    }
}
