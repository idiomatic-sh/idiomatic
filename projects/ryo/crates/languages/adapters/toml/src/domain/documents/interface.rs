//! Contract for classifying TOML document key elements.

use super::types::Keyness;
use crate::domain::syntax::types::Kind;

/// Operations classifying document key parts.
pub(crate) trait Documents {
    /// Whether an element of `kind` can be a part of a key.
    fn keyness(&self, kind: Kind) -> Keyness;
}
