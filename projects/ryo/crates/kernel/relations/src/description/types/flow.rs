//! Closed cross-language control-flow operator vocabulary shared by planning and providers.

use core::fmt::{Display, Formatter, Result as FmtResult};
use std::error::Error;

/// Error returned when an operator spelling does not belong to [`FlowOperator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UnknownFlowOperator;

impl Display for UnknownFlowOperator {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("unknown flow operator spelling")
    }
}

impl Error for UnknownFlowOperator {}

/// Closed vocabulary of language operators recorded on a control-flow graph site.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlowOperator {
    /// This flow site carries no operator discriminator.
    Absent,
    /// Logical OR (`||`).
    LogicalOr,
    /// Logical AND (`&&`).
    LogicalAnd,
    /// Nullish coalescing (`??`).
    NullishCoalescing,
    /// Abstract equality (`==`).
    Equal,
    /// Abstract inequality (`!=`).
    NotEqual,
    /// Strict equality (`===`).
    StrictEqual,
    /// Strict inequality (`!==`).
    StrictNotEqual,
    /// Less than (`<`).
    Less,
    /// Less than or equal (`<=`).
    LessEqual,
    /// Greater than (`>`).
    Greater,
    /// Greater than or equal (`>=`).
    GreaterEqual,
    /// Addition or unary plus (`+`).
    Add,
    /// Subtraction or unary negation (`-`).
    Sub,
    /// Multiplication (`*`).
    Mul,
    /// Division (`/`).
    Div,
    /// Remainder (`%`).
    Rem,
    /// Exponentiation (`**`).
    Exp,
    /// Bitwise AND (`&`).
    BitAnd,
    /// Bitwise OR (`|`).
    BitOr,
    /// Bitwise XOR (`^`).
    BitXor,
    /// Bitwise left shift (`<<`).
    ShiftLeft,
    /// Arithmetic right shift (`>>`).
    ShiftRight,
    /// Logical right shift (`>>>`).
    UnsignedShiftRight,
    /// Membership test (`in`).
    In,
    /// Instance check (`instanceof`).
    Instanceof,
    /// Plain assignment (`=`).
    Assign,
    /// Addition assignment (`+=`).
    AddAssign,
    /// Subtraction assignment (`-=`).
    SubAssign,
    /// Multiplication assignment (`*=`).
    MulAssign,
    /// Division assignment (`/=`).
    DivAssign,
    /// Remainder assignment (`%=`).
    RemAssign,
    /// Exponentiation assignment (`**=`).
    ExpAssign,
    /// Left-shift assignment (`<<=`).
    ShiftLeftAssign,
    /// Arithmetic right-shift assignment (`>>=`).
    ShiftRightAssign,
    /// Logical right-shift assignment (`>>>=`).
    UnsignedShiftRightAssign,
    /// Bitwise AND assignment (`&=`).
    BitAndAssign,
    /// Bitwise OR assignment (`|=`).
    BitOrAssign,
    /// Bitwise XOR assignment (`^=`).
    BitXorAssign,
    /// Logical OR assignment (`||=`).
    LogicalOrAssign,
    /// Logical AND assignment (`&&=`).
    LogicalAndAssign,
    /// Nullish coalescing assignment (`??=`).
    NullishCoalescingAssign,
    /// Logical negation (`!`).
    Not,
    /// Bitwise negation (`~`).
    BitNot,
    /// Type query (`typeof`).
    Typeof,
    /// Void evaluation (`void`).
    Void,
    /// Property deletion (`delete`).
    Delete,
    /// Increment (`++`).
    Increment,
    /// Decrement (`--`).
    Decrement,
}

impl FlowOperator {
    /// Parse a non-empty operator spelling into its closed [`FlowOperator`] variant.
    ///
    /// # Errors
    ///
    /// Returns [`UnknownFlowOperator`] when `label` is empty or is not a recognized operator.
    pub fn parse(label: &str) -> Result<Self, UnknownFlowOperator> {
        match label {
            "||" => Ok(Self::LogicalOr),
            "&&" => Ok(Self::LogicalAnd),
            "??" => Ok(Self::NullishCoalescing),
            "==" => Ok(Self::Equal),
            "!=" => Ok(Self::NotEqual),
            "===" => Ok(Self::StrictEqual),
            "!==" => Ok(Self::StrictNotEqual),
            "<" => Ok(Self::Less),
            "<=" => Ok(Self::LessEqual),
            ">" => Ok(Self::Greater),
            ">=" => Ok(Self::GreaterEqual),
            "+" => Ok(Self::Add),
            "-" => Ok(Self::Sub),
            "*" => Ok(Self::Mul),
            "/" => Ok(Self::Div),
            "%" => Ok(Self::Rem),
            "**" => Ok(Self::Exp),
            "&" => Ok(Self::BitAnd),
            "|" => Ok(Self::BitOr),
            "^" => Ok(Self::BitXor),
            "<<" => Ok(Self::ShiftLeft),
            ">>" => Ok(Self::ShiftRight),
            ">>>" => Ok(Self::UnsignedShiftRight),
            "in" => Ok(Self::In),
            "instanceof" => Ok(Self::Instanceof),
            "=" => Ok(Self::Assign),
            "+=" => Ok(Self::AddAssign),
            "-=" => Ok(Self::SubAssign),
            "*=" => Ok(Self::MulAssign),
            "/=" => Ok(Self::DivAssign),
            "%=" => Ok(Self::RemAssign),
            "**=" => Ok(Self::ExpAssign),
            "<<=" => Ok(Self::ShiftLeftAssign),
            ">>=" => Ok(Self::ShiftRightAssign),
            ">>>=" => Ok(Self::UnsignedShiftRightAssign),
            "&=" => Ok(Self::BitAndAssign),
            "|=" => Ok(Self::BitOrAssign),
            "^=" => Ok(Self::BitXorAssign),
            "||=" => Ok(Self::LogicalOrAssign),
            "&&=" => Ok(Self::LogicalAndAssign),
            "??=" => Ok(Self::NullishCoalescingAssign),
            "!" => Ok(Self::Not),
            "~" => Ok(Self::BitNot),
            "typeof" => Ok(Self::Typeof),
            "void" => Ok(Self::Void),
            "delete" => Ok(Self::Delete),
            "++" => Ok(Self::Increment),
            "--" => Ok(Self::Decrement),
            _ => Err(UnknownFlowOperator),
        }
    }

    /// Construct a flow-site operator discriminator (`""` maps to [`Self::Absent`]).
    ///
    /// # Errors
    ///
    /// Returns [`UnknownFlowOperator`] when `label` is non-empty and not in the closed operator set.
    pub fn from_spelling(label: &str) -> Result<Self, UnknownFlowOperator> {
        if label.is_empty() {
            Ok(Self::Absent)
        } else {
            Self::parse(label)
        }
    }

    /// Borrow the static canonical operator spelling (`""` when [`Self::Absent`]).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "",
            Self::LogicalOr => "||",
            Self::LogicalAnd => "&&",
            Self::NullishCoalescing => "??",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::StrictEqual => "===",
            Self::StrictNotEqual => "!==",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
            Self::Div => "/",
            Self::Rem => "%",
            Self::Exp => "**",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::UnsignedShiftRight => ">>>",
            Self::In => "in",
            Self::Instanceof => "instanceof",
            Self::Assign => "=",
            Self::AddAssign => "+=",
            Self::SubAssign => "-=",
            Self::MulAssign => "*=",
            Self::DivAssign => "/=",
            Self::RemAssign => "%=",
            Self::ExpAssign => "**=",
            Self::ShiftLeftAssign => "<<=",
            Self::ShiftRightAssign => ">>=",
            Self::UnsignedShiftRightAssign => ">>>=",
            Self::BitAndAssign => "&=",
            Self::BitOrAssign => "|=",
            Self::BitXorAssign => "^=",
            Self::LogicalOrAssign => "||=",
            Self::LogicalAndAssign => "&&=",
            Self::NullishCoalescingAssign => "??=",
            Self::Not => "!",
            Self::BitNot => "~",
            Self::Typeof => "typeof",
            Self::Void => "void",
            Self::Delete => "delete",
            Self::Increment => "++",
            Self::Decrement => "--",
        }
    }
}

impl TryFrom<&str> for FlowOperator {
    type Error = UnknownFlowOperator;

    fn try_from(label: &str) -> Result<Self, Self::Error> {
        Self::parse(label)
    }
}
