//! Closed CSS grammar field roles in kebab-case.

use ryo_language::FieldCode;

/// Incoming role of a child element under its parent CSS production.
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
pub(crate) enum Role {
    /// Unfielded edge (`FieldCode(0)`).
    #[default]
    None,
    /// `name`: declaration property name, at-rule keyword, or function token.
    Name,
    /// `prelude`: rule prelude preceding `{ ... }` or `;`.
    Prelude,
    /// `block`: curly-braced body of a qualified rule or at-rule.
    Block,
    /// `value`: declaration value components or function argument components.
    Value,
    /// `important`: `!important` keyword token of a declaration.
    Important,
}

impl From<Role> for FieldCode {
    fn from(field: Role) -> Self {
        let code = match field {
            Role::None => 0_u16,
            Role::Name => 1_u16,
            Role::Prelude => 2_u16,
            Role::Block => 3_u16,
            Role::Value => 4_u16,
            Role::Important => 5_u16,
        };
        FieldCode(code)
    }
}
