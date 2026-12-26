//! Closed child field names for TOML AST productions.

use ryo_language::FieldCode;

/// Structural field roles in TOML syntax trees.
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
    /// Unnamed positional child (entries, segments, array elements).
    #[strum(serialize = "")]
    None,
    /// Key child (`table.key`, `array-table.key`, `pair.key`).
    Key,
    /// Value child (`pair.value`).
    Value,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        match field {
            Field::None => Self(0_u16),
            Field::Key => Self(1_u16),
            Field::Value => Self(2_u16),
        }
    }
}
