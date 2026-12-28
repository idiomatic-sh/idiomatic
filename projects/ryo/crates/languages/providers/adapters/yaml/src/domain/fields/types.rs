//! Closed child field names for YAML AST productions.

use ryo_language::FieldCode;

/// Structural field roles in `tree-sitter-yaml` trees.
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
    /// Unnamed positional child.
    #[strum(serialize = "")]
    None,
    /// Mapping pair key child (`block-mapping-pair.key`, `flow-pair.key`).
    Key,
    /// Mapping pair value child (`block-mapping-pair.value`, `flow-pair.value`).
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
