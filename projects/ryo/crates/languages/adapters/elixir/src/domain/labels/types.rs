//! Elixir grammar field roles matching `tree-sitter-elixir` field IDs `1..=9` in exact order.

use ryo_language::{FieldCode, NameText};

/// Incoming child role under an Elixir AST production.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Field {
    /// Edge has no named grammar field (`0`).
    #[default]
    None,
    /// `key`: keyword pair key or access-call subscript key (`1`).
    Key,
    /// `left`: left operand of a binary operator, dot, or stab clause (`2`).
    Left,
    /// `operand`: operand of a unary operator (`3`).
    Operand,
    /// `operator`: operator token of a binary, unary, dot, or stab production (`4`).
    Operator,
    /// `quoted_end`: closing delimiter of a string, charlist, quoted atom/keyword, or sigil (`5`).
    QuotedEnd,
    /// `quoted_start`: opening delimiter of a string, charlist, quoted atom/keyword, or sigil (`6`).
    QuotedStart,
    /// `right`: right operand of a binary operator, dot, or stab clause (`7`).
    Right,
    /// `target`: callee of a `call` or receiver of an `access_call` (`8`).
    Target,
    /// `value`: value expression of a keyword `pair` (`9`).
    Value,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0_u16,
            Field::Key => 1_u16,
            Field::Left => 2_u16,
            Field::Operand => 3_u16,
            Field::Operator => 4_u16,
            Field::QuotedEnd => 5_u16,
            Field::QuotedStart => 6_u16,
            Field::Right => 7_u16,
            Field::Target => 8_u16,
            Field::Value => 9_u16,
        };
        Self(raw)
    }
}

impl From<Field> for NameText<'static> {
    fn from(field: Field) -> Self {
        let text: &'static str = field.into();
        Self::from(text)
    }
}
