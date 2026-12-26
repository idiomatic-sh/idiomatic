//! Closed child field names for JSON AST productions.

use ryo_language::FieldCode;

/// Structural field roles in JSON syntax trees.
#[derive(
    Clone,
    Copy,
    Debug,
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
    /// Unnamed positional child (array element, object member).
    #[strum(serialize = "")]
    None,
    /// Member key string child (`member.name`).
    Name,
    /// Value child (`json-text.value`, `member.value`).
    Value,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        match field {
            Field::None => Self(0_u16),
            Field::Name => Self(1_u16),
            Field::Value => Self(2_u16),
        }
    }
}
