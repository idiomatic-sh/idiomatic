//! Linear links over the completed native token prefix, never a second lexer.
use super::constants;
use super::interface::TokenLinks;
use super::types::LinkKind;

use ryo_language::NameText;

/// The `token_links` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TokenLinksService;

impl TokenLinks for TokenLinksService {
    fn link_kind(&self, kind: LinkKind) -> NameText<'static> {
        match kind {
            LinkKind::Next => NameText::from(constants::NEXT_TOKEN),
            LinkKind::Matching => NameText::from(constants::MATCHING_DELIMITER),
            LinkKind::Enclosing => NameText::from(constants::ENCLOSING_DELIMITER),
        }
    }
}
