//! Implementation of `Documents`: classifying TOML key-part element kinds.

use super::interface::Documents;
use super::types::Keyness;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;

/// Stateless service implementing `Documents`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DocumentsService;

impl Documents for DocumentsService {
    fn keyness(&self, kind: Kind) -> Keyness {
        if matches!(
            kind,
            Kind::Token(Token::UnquotedKey | Token::BasicString | Token::LiteralString)
        ) {
            Keyness::Part
        } else {
            Keyness::Other
        }
    }
}
