//! The `syntax` service: free functions named by verb over the domain's types, with no IO and no ports. It maps a kind to the number
//! the file tree holds and back, says its name, and says the role a node of a kind has under its parent.

use super::constants::{BANG, IMPORTANT};
use super::types::{
    ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The number the file tree holds for a role.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn field_bits(field: Field) -> FieldCode {
    let raw: u16 = match field {
        Field::None => 0_u16,
        Field::Name => 1_u16,
        Field::Value => 2_u16,
        Field::Important => 3_u16,
    };
    field_code_from_le_bytes(raw.to_le_bytes())
}

/// A role's name, in kebab case: text that leaves the engine.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn field_name(field: Field) -> NameText<'static> {
    NameText::from(<&'static str>::from(field))
}

/// Every role, in the order of their numbers.
pub(crate) fn fields() -> impl Iterator<Item = Field> {
    Field::iter()
}

/// Reports whether `(bang, word)` forms CSS `!important`.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn is_important_pair(bang: Word<'_>, word: Word<'_>) -> Importance {
    let bang_text: &str = bang.spelled.into();
    let word_text: &str = word.decoded.unwrap_or(word.spelled).into();
    if bang.kind == Kind::Token(Token::Delim)
        && bang_text == BANG
        && word.kind == Kind::Token(Token::Ident)
        && word_text.eq_ignore_ascii_case(IMPORTANT)
    {
        Importance::Important
    } else {
        Importance::Regular
    }
}

/// Returns the field role of the `place`-th non-trivia word of a declaration.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) const fn declaration_word_field(
    place: WordPosition,
    word_count: WordTotal,
    name: NamePresence,
    colon: ColonPresence,
    importance: Importance,
) -> Field {
    let value_end = match importance {
        Importance::Important => word_count.0.saturating_sub(2),
        Importance::Regular => word_count.0,
    };
    if place.0 == 0 && matches!(name, NamePresence::Present) {
        Field::Name
    } else if matches!(importance, Importance::Important) && place.0 + 1 == word_count.0 {
        Field::Important
    } else if place.0 >= 2 && place.0 < value_end && matches!(colon, ColonPresence::Present) {
        Field::Value
    } else {
        Field::None
    }
}
