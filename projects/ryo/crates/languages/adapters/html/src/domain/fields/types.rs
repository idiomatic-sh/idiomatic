//! Closed child field names for HTML5 AST productions.

use ryo_language::FieldCode;

/// Structural field roles in HTML5 syntax trees.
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
    /// Unnamed positional child (child element, text, comment, doctype).
    #[default]
    #[strum(serialize = "")]
    None,
    /// Element attribute child (`element.attribute`).
    Attribute,
    /// Template content fragment child (`element.content`).
    Content,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        match field {
            Field::None => Self(0_u16),
            Field::Attribute => Self(1_u16),
            Field::Content => Self(2_u16),
        }
    }
}
