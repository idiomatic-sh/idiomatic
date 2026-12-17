//! Identifier classifier contract for source-word screening.

use crate::connection::concepts::vocabulary::types::WordForm;
use ryo_table::table::types::NameText;

/// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
pub trait SourceWordsServicePort: Sync {
    /// Classifies each element of `texts` into the matching slot of `out`.
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]);
}

/// A stateless language callback classifying a batch of texts into corresponding output slots.
pub type IdentifierClassifier = fn(&[NameText<'_>], &mut [WordForm]);
