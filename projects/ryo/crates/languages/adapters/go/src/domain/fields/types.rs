//! Closed Go grammar field roles matching `tree-sitter-go 0.25.0` in kebab-case.

use ryo_language::FieldCode;

/// Incoming role of a child element under its parent production.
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
    /// `alias`.
    Alias,
    /// `alternative`.
    Alternative,
    /// `arguments`.
    Arguments,
    /// `body`.
    Body,
    /// `capacity`.
    Capacity,
    /// `channel`.
    Channel,
    /// `communication`.
    Communication,
    /// `condition`.
    Condition,
    /// `consequence`.
    Consequence,
    /// `element`.
    Element,
    /// `end`.
    End,
    /// `field`.
    Field,
    /// `function`.
    Function,
    /// `index`.
    Index,
    /// `initializer`.
    Initializer,
    /// `key`.
    Key,
    /// `label`.
    Label,
    /// `left`.
    Left,
    /// `length`.
    Length,
    /// `name`.
    Name,
    /// `operand`.
    Operand,
    /// `operator`.
    Operator,
    /// `package`.
    Package,
    /// `parameters`.
    Parameters,
    /// `path`.
    Path,
    /// `receiver`.
    Receiver,
    /// `result`.
    Result,
    /// `right`.
    Right,
    /// `start`.
    Start,
    /// `tag`.
    Tag,
    /// `type`.
    Type,
    /// `type_arguments`.
    TypeArguments,
    /// `type_parameters`.
    TypeParameters,
    /// `update`.
    Update,
    /// `value`.
    Value,
}

/// Exhaustive mapping from `Role` variants to typed `FieldCode` indices.
macro_rules! field_codes {
    ($value:expr; $($variant:ident => $code:expr,)*) => {
        match $value {
            $(Role::$variant => FieldCode($code),)*
        }
    };
}

impl From<Role> for FieldCode {
    fn from(field: Role) -> Self {
        field_codes!(field;
            None => 0_u16,
            Alias => 1_u16,
            Alternative => 2_u16,
            Arguments => 3_u16,
            Body => 4_u16,
            Capacity => 5_u16,
            Channel => 6_u16,
            Communication => 7_u16,
            Condition => 8_u16,
            Consequence => 9_u16,
            Element => 10_u16,
            End => 11_u16,
            Field => 12_u16,
            Function => 13_u16,
            Index => 14_u16,
            Initializer => 15_u16,
            Key => 16_u16,
            Label => 17_u16,
            Left => 18_u16,
            Length => 19_u16,
            Name => 20_u16,
            Operand => 21_u16,
            Operator => 22_u16,
            Package => 23_u16,
            Parameters => 24_u16,
            Path => 25_u16,
            Receiver => 26_u16,
            Result => 27_u16,
            Right => 28_u16,
            Start => 29_u16,
            Tag => 30_u16,
            Type => 31_u16,
            TypeArguments => 32_u16,
            TypeParameters => 33_u16,
            Update => 34_u16,
            Value => 35_u16,
        )
    }
}
