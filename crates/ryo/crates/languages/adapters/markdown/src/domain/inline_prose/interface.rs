//! Contract for classifying inline Markdown elements during prose extraction.

use super::types::Inline;
use crate::domain::syntax::types::Kind;

/// Operations classifying Markdown syntax kinds for prose runs.
pub(crate) trait InlineProse {
    /// Classifies how an inline element of kind `of` contributes to a prose run.
    fn inline_of(&self, of: Kind) -> Inline;
}
