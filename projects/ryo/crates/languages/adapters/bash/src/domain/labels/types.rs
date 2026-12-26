//! Bash grammar field roles matching `tree-sitter-bash` field IDs `1..=19` in exact order.

use ryo_language::{FieldCode, NameText};

/// Incoming child role under a Bash AST production.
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
    /// `alternative`: false branch of ternary expression (`1`).
    Alternative,
    /// `argument`: command or heredoc argument (`2`).
    Argument,
    /// `body`: loop, function, or redirected statement body (`3`).
    Body,
    /// `condition`: `if`, `while`, `for`, or ternary condition (`4`).
    Condition,
    /// `consequence`: true branch of ternary expression (`5`).
    Consequence,
    /// `descriptor`: file descriptor prefix of a redirect (`6`).
    Descriptor,
    /// `destination`: target path or fd of a file redirect (`7`).
    Destination,
    /// `fallthrough`: `;&` or `;;&` terminator of a `case_item` (`8`).
    Fallthrough,
    /// `index`: array subscript index (`9`).
    Index,
    /// `initializer`: C-style `for` initializer (`10`).
    Initializer,
    /// `left`: left operand of a binary expression (`11`).
    Left,
    /// `name`: command, function, variable, or subscript name (`12`).
    Name,
    /// `operator`: binary, unary, postfix, expansion, or heredoc operator (`13`).
    Operator,
    /// `redirect`: attached redirection (`14`).
    Redirect,
    /// `right`: right operand of a binary expression or heredoc list (`15`).
    Right,
    /// `termination`: `;;` terminator of a `case_item` (`16`).
    Termination,
    /// `update`: C-style `for` update expression (`17`).
    Update,
    /// `value`: assigned value, `case` subject/pattern, or `for` word (`18`).
    Value,
    /// `variable`: loop variable of `for_statement` (`19`).
    Variable,
}

impl From<Field> for FieldCode {
    fn from(field: Field) -> Self {
        let raw: u16 = match field {
            Field::None => 0_u16,
            Field::Alternative => 1_u16,
            Field::Argument => 2_u16,
            Field::Body => 3_u16,
            Field::Condition => 4_u16,
            Field::Consequence => 5_u16,
            Field::Descriptor => 6_u16,
            Field::Destination => 7_u16,
            Field::Fallthrough => 8_u16,
            Field::Index => 9_u16,
            Field::Initializer => 10_u16,
            Field::Left => 11_u16,
            Field::Name => 12_u16,
            Field::Operator => 13_u16,
            Field::Redirect => 14_u16,
            Field::Right => 15_u16,
            Field::Termination => 16_u16,
            Field::Update => 17_u16,
            Field::Value => 18_u16,
            Field::Variable => 19_u16,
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
