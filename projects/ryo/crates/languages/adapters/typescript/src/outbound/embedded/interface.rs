//! What the `embedded` port asks of the outside: the blocks of typescript a file of another format carries.

use super::types::Markup;
use crate::domain::syntax::types::ScriptStretches;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;

/// What every `embedded` adapter implements.
pub(crate) trait EmbeddedOutboundPort: Send + Sync {
    /// Whether the adapter reads the format of the file at `path`.
    fn claims(&self, path: SourcePath<'_>) -> Recognition;

    /// Replace `out` with non-overlapping script byte ranges of `text` in file order.
    /// Reuse existing storage when the ranges fit the available capacity.
    fn blocks(&self, text: Markup<'_>, out: &mut ScriptStretches);
}
