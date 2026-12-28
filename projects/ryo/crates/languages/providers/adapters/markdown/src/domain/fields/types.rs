//! Closed child field names for Markdown AST productions.

use ryo_language::FieldCode;

/// Structural field roles in Markdown syntax trees.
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
    /// Table header row child (`table.header`).
    Header,
    /// Table body row child (`table.row`).
    Row,
    /// Table cell child (`table-head.cell`, `table-row.cell`).
    Cell,
    /// List item child (`list.item`).
    Item,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        match field {
            Field::None => Self(0_u16),
            Field::Header => Self(1_u16),
            Field::Row => Self(2_u16),
            Field::Cell => Self(3_u16),
            Field::Item => Self(4_u16),
        }
    }
}
