//! The `token_links` concept's interface.

use super::types::LinkKind;
use ryo_language::NameText;

/// The `token_links` concept interface.
pub(crate) trait TokenLinks {
    /// Public vocabulary belongs to the structural fact, not a linter.
    fn link_kind(&self, kind: LinkKind) -> NameText<'static>;
}
