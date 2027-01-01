//! Closed control-flow operator vocabulary and capability mask conversions.

use super::constants;
use super::errors::UnknownFlowOperator;
use super::types::{LanguageName, WordText};
use core::fmt::{Display, Formatter, Result as FmtResult};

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

/// Canonical wire spelling for a non-empty [`FlowOperator`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FlowOperatorSpelling<'a>(pub &'a str);

impl<'a> From<&'a str> for FlowOperatorSpelling<'a> {
    #[inline]
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}

impl<'a> From<FlowOperatorSpelling<'a>> for &'a str {
    #[inline]
    fn from(value: FlowOperatorSpelling<'a>) -> Self {
        value.0
    }
}

impl AsRef<str> for FlowOperatorSpelling<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl Display for FlowOperatorSpelling<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(self.0)
    }
}

/// Optional flow-site operator spelling where `""` denotes [`FlowOperator::Absent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct OptionalFlowOperatorSpelling<'a>(pub &'a str);

impl<'a> From<&'a str> for OptionalFlowOperatorSpelling<'a> {
    #[inline]
    fn from(value: &'a str) -> Self {
        Self(value)
    }
}

impl AsRef<str> for OptionalFlowOperatorSpelling<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl TryFrom<FlowOperatorSpelling<'_>> for FlowOperator {
    type Error = UnknownFlowOperator;

    fn try_from(spelling: FlowOperatorSpelling<'_>) -> Result<Self, Self::Error> {
        match spelling.0 {
            constants::OP_LOGICAL_OR => Ok(Self::LogicalOr),
            constants::OP_LOGICAL_AND => Ok(Self::LogicalAnd),
            constants::OP_NULLISH_COALESCING => Ok(Self::NullishCoalescing),
            constants::OP_EQUAL => Ok(Self::Equal),
            constants::OP_NOT_EQUAL => Ok(Self::NotEqual),
            constants::OP_STRICT_EQUAL => Ok(Self::StrictEqual),
            constants::OP_STRICT_NOT_EQUAL => Ok(Self::StrictNotEqual),
            constants::OP_LESS => Ok(Self::Less),
            constants::OP_LESS_EQUAL => Ok(Self::LessEqual),
            constants::OP_GREATER => Ok(Self::Greater),
            constants::OP_GREATER_EQUAL => Ok(Self::GreaterEqual),
            constants::OP_ADD => Ok(Self::Add),
            constants::OP_SUB => Ok(Self::Sub),
            constants::OP_MUL => Ok(Self::Mul),
            constants::OP_DIV => Ok(Self::Div),
            constants::OP_REM => Ok(Self::Rem),
            constants::OP_EXP => Ok(Self::Exp),
            constants::OP_BIT_AND => Ok(Self::BitAnd),
            constants::OP_BIT_OR => Ok(Self::BitOr),
            constants::OP_BIT_XOR => Ok(Self::BitXor),
            constants::OP_SHIFT_LEFT => Ok(Self::ShiftLeft),
            constants::OP_SHIFT_RIGHT => Ok(Self::ShiftRight),
            constants::OP_UNSIGNED_SHIFT_RIGHT => Ok(Self::UnsignedShiftRight),
            constants::OP_IN => Ok(Self::In),
            constants::OP_INSTANCEOF => Ok(Self::Instanceof),
            constants::OP_ASSIGN => Ok(Self::Assign),
            constants::OP_ADD_ASSIGN => Ok(Self::AddAssign),
            constants::OP_SUB_ASSIGN => Ok(Self::SubAssign),
            constants::OP_MUL_ASSIGN => Ok(Self::MulAssign),
            constants::OP_DIV_ASSIGN => Ok(Self::DivAssign),
            constants::OP_REM_ASSIGN => Ok(Self::RemAssign),
            constants::OP_EXP_ASSIGN => Ok(Self::ExpAssign),
            constants::OP_SHIFT_LEFT_ASSIGN => Ok(Self::ShiftLeftAssign),
            constants::OP_SHIFT_RIGHT_ASSIGN => Ok(Self::ShiftRightAssign),
            constants::OP_UNSIGNED_SHIFT_RIGHT_ASSIGN => Ok(Self::UnsignedShiftRightAssign),
            constants::OP_BIT_AND_ASSIGN => Ok(Self::BitAndAssign),
            constants::OP_BIT_OR_ASSIGN => Ok(Self::BitOrAssign),
            constants::OP_BIT_XOR_ASSIGN => Ok(Self::BitXorAssign),
            constants::OP_LOGICAL_OR_ASSIGN => Ok(Self::LogicalOrAssign),
            constants::OP_LOGICAL_AND_ASSIGN => Ok(Self::LogicalAndAssign),
            constants::OP_NULLISH_COALESCING_ASSIGN => Ok(Self::NullishCoalescingAssign),
            constants::OP_NOT => Ok(Self::Not),
            constants::OP_BIT_NOT => Ok(Self::BitNot),
            constants::OP_TYPEOF => Ok(Self::Typeof),
            constants::OP_VOID => Ok(Self::Void),
            constants::OP_DELETE => Ok(Self::Delete),
            constants::OP_INCREMENT => Ok(Self::Increment),
            constants::OP_DECREMENT => Ok(Self::Decrement),
            _ => Err(UnknownFlowOperator),
        }
    }
}

impl TryFrom<OptionalFlowOperatorSpelling<'_>> for FlowOperator {
    type Error = UnknownFlowOperator;

    fn try_from(spelling: OptionalFlowOperatorSpelling<'_>) -> Result<Self, Self::Error> {
        match spelling.0 {
            constants::OP_ABSENT => Ok(Self::Absent),
            constants::OP_LOGICAL_OR => Ok(Self::LogicalOr),
            constants::OP_LOGICAL_AND => Ok(Self::LogicalAnd),
            constants::OP_NULLISH_COALESCING => Ok(Self::NullishCoalescing),
            constants::OP_EQUAL => Ok(Self::Equal),
            constants::OP_NOT_EQUAL => Ok(Self::NotEqual),
            constants::OP_STRICT_EQUAL => Ok(Self::StrictEqual),
            constants::OP_STRICT_NOT_EQUAL => Ok(Self::StrictNotEqual),
            constants::OP_LESS => Ok(Self::Less),
            constants::OP_LESS_EQUAL => Ok(Self::LessEqual),
            constants::OP_GREATER => Ok(Self::Greater),
            constants::OP_GREATER_EQUAL => Ok(Self::GreaterEqual),
            constants::OP_ADD => Ok(Self::Add),
            constants::OP_SUB => Ok(Self::Sub),
            constants::OP_MUL => Ok(Self::Mul),
            constants::OP_DIV => Ok(Self::Div),
            constants::OP_REM => Ok(Self::Rem),
            constants::OP_EXP => Ok(Self::Exp),
            constants::OP_BIT_AND => Ok(Self::BitAnd),
            constants::OP_BIT_OR => Ok(Self::BitOr),
            constants::OP_BIT_XOR => Ok(Self::BitXor),
            constants::OP_SHIFT_LEFT => Ok(Self::ShiftLeft),
            constants::OP_SHIFT_RIGHT => Ok(Self::ShiftRight),
            constants::OP_UNSIGNED_SHIFT_RIGHT => Ok(Self::UnsignedShiftRight),
            constants::OP_IN => Ok(Self::In),
            constants::OP_INSTANCEOF => Ok(Self::Instanceof),
            constants::OP_ASSIGN => Ok(Self::Assign),
            constants::OP_ADD_ASSIGN => Ok(Self::AddAssign),
            constants::OP_SUB_ASSIGN => Ok(Self::SubAssign),
            constants::OP_MUL_ASSIGN => Ok(Self::MulAssign),
            constants::OP_DIV_ASSIGN => Ok(Self::DivAssign),
            constants::OP_REM_ASSIGN => Ok(Self::RemAssign),
            constants::OP_EXP_ASSIGN => Ok(Self::ExpAssign),
            constants::OP_SHIFT_LEFT_ASSIGN => Ok(Self::ShiftLeftAssign),
            constants::OP_SHIFT_RIGHT_ASSIGN => Ok(Self::ShiftRightAssign),
            constants::OP_UNSIGNED_SHIFT_RIGHT_ASSIGN => Ok(Self::UnsignedShiftRightAssign),
            constants::OP_BIT_AND_ASSIGN => Ok(Self::BitAndAssign),
            constants::OP_BIT_OR_ASSIGN => Ok(Self::BitOrAssign),
            constants::OP_BIT_XOR_ASSIGN => Ok(Self::BitXorAssign),
            constants::OP_LOGICAL_OR_ASSIGN => Ok(Self::LogicalOrAssign),
            constants::OP_LOGICAL_AND_ASSIGN => Ok(Self::LogicalAndAssign),
            constants::OP_NULLISH_COALESCING_ASSIGN => Ok(Self::NullishCoalescingAssign),
            constants::OP_NOT => Ok(Self::Not),
            constants::OP_BIT_NOT => Ok(Self::BitNot),
            constants::OP_TYPEOF => Ok(Self::Typeof),
            constants::OP_VOID => Ok(Self::Void),
            constants::OP_DELETE => Ok(Self::Delete),
            constants::OP_INCREMENT => Ok(Self::Increment),
            constants::OP_DECREMENT => Ok(Self::Decrement),
            _ => Err(UnknownFlowOperator),
        }
    }
}

impl From<FlowOperator> for FlowOperatorSpelling<'static> {
    fn from(operator: FlowOperator) -> Self {
        Self(match operator {
            FlowOperator::Absent => constants::OP_ABSENT,
            FlowOperator::LogicalOr => constants::OP_LOGICAL_OR,
            FlowOperator::LogicalAnd => constants::OP_LOGICAL_AND,
            FlowOperator::NullishCoalescing => constants::OP_NULLISH_COALESCING,
            FlowOperator::Equal => constants::OP_EQUAL,
            FlowOperator::NotEqual => constants::OP_NOT_EQUAL,
            FlowOperator::StrictEqual => constants::OP_STRICT_EQUAL,
            FlowOperator::StrictNotEqual => constants::OP_STRICT_NOT_EQUAL,
            FlowOperator::Less => constants::OP_LESS,
            FlowOperator::LessEqual => constants::OP_LESS_EQUAL,
            FlowOperator::Greater => constants::OP_GREATER,
            FlowOperator::GreaterEqual => constants::OP_GREATER_EQUAL,
            FlowOperator::Add => constants::OP_ADD,
            FlowOperator::Sub => constants::OP_SUB,
            FlowOperator::Mul => constants::OP_MUL,
            FlowOperator::Div => constants::OP_DIV,
            FlowOperator::Rem => constants::OP_REM,
            FlowOperator::Exp => constants::OP_EXP,
            FlowOperator::BitAnd => constants::OP_BIT_AND,
            FlowOperator::BitOr => constants::OP_BIT_OR,
            FlowOperator::BitXor => constants::OP_BIT_XOR,
            FlowOperator::ShiftLeft => constants::OP_SHIFT_LEFT,
            FlowOperator::ShiftRight => constants::OP_SHIFT_RIGHT,
            FlowOperator::UnsignedShiftRight => constants::OP_UNSIGNED_SHIFT_RIGHT,
            FlowOperator::In => constants::OP_IN,
            FlowOperator::Instanceof => constants::OP_INSTANCEOF,
            FlowOperator::Assign => constants::OP_ASSIGN,
            FlowOperator::AddAssign => constants::OP_ADD_ASSIGN,
            FlowOperator::SubAssign => constants::OP_SUB_ASSIGN,
            FlowOperator::MulAssign => constants::OP_MUL_ASSIGN,
            FlowOperator::DivAssign => constants::OP_DIV_ASSIGN,
            FlowOperator::RemAssign => constants::OP_REM_ASSIGN,
            FlowOperator::ExpAssign => constants::OP_EXP_ASSIGN,
            FlowOperator::ShiftLeftAssign => constants::OP_SHIFT_LEFT_ASSIGN,
            FlowOperator::ShiftRightAssign => constants::OP_SHIFT_RIGHT_ASSIGN,
            FlowOperator::UnsignedShiftRightAssign => constants::OP_UNSIGNED_SHIFT_RIGHT_ASSIGN,
            FlowOperator::BitAndAssign => constants::OP_BIT_AND_ASSIGN,
            FlowOperator::BitOrAssign => constants::OP_BIT_OR_ASSIGN,
            FlowOperator::BitXorAssign => constants::OP_BIT_XOR_ASSIGN,
            FlowOperator::LogicalOrAssign => constants::OP_LOGICAL_OR_ASSIGN,
            FlowOperator::LogicalAndAssign => constants::OP_LOGICAL_AND_ASSIGN,
            FlowOperator::NullishCoalescingAssign => constants::OP_NULLISH_COALESCING_ASSIGN,
            FlowOperator::Not => constants::OP_NOT,
            FlowOperator::BitNot => constants::OP_BIT_NOT,
            FlowOperator::Typeof => constants::OP_TYPEOF,
            FlowOperator::Void => constants::OP_VOID,
            FlowOperator::Delete => constants::OP_DELETE,
            FlowOperator::Increment => constants::OP_INCREMENT,
            FlowOperator::Decrement => constants::OP_DECREMENT,
        })
    }
}

impl Display for FlowOperator {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(FlowOperatorSpelling::from(*self).0)
    }
}

impl From<String> for WordText {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<&str> for WordText {
    fn from(value: &str) -> Self {
        Self(Box::from(value))
    }
}

impl From<&str> for LanguageName {
    fn from(value: &str) -> Self {
        Self(String::from(value))
    }
}
