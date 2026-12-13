//! Grammar vocabulary and role classification.
use super::constants::{BANG, IMPORTANT};
use super::interface::{Declarations, Syntax};
use super::types::{
    ColonPresence, Field, Importance, Kind, NamePresence, Word, WordPosition, WordTotal,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::{FieldCode, NameText, field_code_from_le_bytes};
use ryo_language::{FileCompleteness, KindBits, SyntaxCompleteness, TextCarriage};
use strum::IntoEnumIterator as _;

ryo_language::kinds!(pub(crate) Kind { Node(Node), Token(Token), Extra(Extra) } unknown Kind::Extra(Extra::Error));

/// The grammar reader bound to the provider kit.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxService<I> {
    /// Instruments for vocabulary construction.
    instruments: I,
}

impl<I: ryo_language::Instruments> SyntaxService<I> {
    /// Select the provider's instruments.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> Syntax for SyntaxService<I> {
    fn field_name(&self, field: Field) -> NameText<'static> {
        NameText::from(<&'static str>::from(field))
    }
    fn fields(&self) -> impl Iterator<Item = Field> {
        Field::iter()
    }
    fn names(&self) -> ryo_language::WalkKinds {
        kind_names(&self.instruments)
    }
    fn completeness(&self, errors: ryo_language::Count) -> FileCompleteness {
        let whole = if usize::from(errors) == 0 {
            SyntaxCompleteness::Complete
        } else {
            SyntaxCompleteness::Incomplete
        };
        FileCompleteness {
            syntax: whole,
            lexical: whole,
        }
    }

    fn spells(&self, kind: KindBits) -> TextCarriage {
        match kind_of(kind) {
            Kind::Token(_) | Kind::Extra(_) => TextCarriage::Carries,
            Kind::Node(_) => TextCarriage::Omitted,
        }
    }
}

impl<I: ryo_language::Instruments> Declarations for SyntaxService<I> {
    fn field_bits(&self, field: Field) -> FieldCode {
        let raw: u16 = match field {
            Field::None => 0_u16,
            Field::Name => 1_u16,
            Field::Value => 2_u16,
            Field::Important => 3_u16,
        };
        field_code_from_le_bytes(raw.to_le_bytes())
    }
    fn is_important_pair(&self, bang: Word<'_>, word: Word<'_>) -> Importance {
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
    fn declaration_word_field(
        &self,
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
    fn mirror(&self, token: Token) -> Option<Token> {
        match token {
            Token::Function | Token::LeftParenthesis => Some(Token::RightParenthesis),
            Token::LeftSquare => Some(Token::RightSquare),
            Token::LeftCurly => Some(Token::RightCurly),
            Token::Ident
            | Token::AtKeyword
            | Token::Hash
            | Token::String
            | Token::BadString
            | Token::Url
            | Token::BadUrl
            | Token::Delim
            | Token::Number
            | Token::Percentage
            | Token::Dimension
            | Token::UnicodeRange
            | Token::Whitespace
            | Token::Cdo
            | Token::Cdc
            | Token::Colon
            | Token::Semicolon
            | Token::Comma
            | Token::RightSquare
            | Token::RightParenthesis
            | Token::RightCurly => None,
        }
    }
}
