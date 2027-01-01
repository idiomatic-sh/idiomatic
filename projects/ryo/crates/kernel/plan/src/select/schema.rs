//! Internal selector lowering schema and transparent `From` conversions for fluent value types.

use super::types::{
    Arm, CountBound, CountInput, CountPred, CountSelector, CrossSelector, EmitValue, Expr, FlowOp,
    GlobScope, IntInput, Kinds, MatchKeySide, PropRef, Query, Selector, SyntaxFact, TextInput,
    ValueMod,
};
use crate::query_builder::types::{IntLiteral, KindSelection, OrderComparison};
use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::SyntaxProperty;
use ryo_relations::table::types::Count;

/// Decimal value buffer backing zero-format integer serialization.
pub(super) struct CaptureDigits(pub(super) u128);

impl From<Count> for CaptureDigits {
    fn from(count: Count) -> Self {
        let mut bytes = [0_u8; 16_usize];
        let raw = count.0.to_le_bytes();
        if let Some(dst) = bytes.get_mut(..raw.len()) {
            dst.copy_from_slice(&raw);
        }
        Self(u128::from_le_bytes(bytes))
    }
}

impl From<SyntaxFact> for SyntaxProperty {
    fn from(fact: SyntaxFact) -> Self {
        match fact {
            SyntaxFact::ExpressionKey => Self::ExpressionKey,
            SyntaxFact::ExpressionPure => Self::ExpressionPure,
            SyntaxFact::NumericRadix => Self::NumericRadix,
            SyntaxFact::NumericValue => Self::NumericValue,
            SyntaxFact::NumericDigits => Self::NumericDigits,
            SyntaxFact::NumericSuffix => Self::NumericSuffix,
            SyntaxFact::NumericFloat => Self::NumericFloat,
            SyntaxFact::RangeStart => Self::RangeStart,
            SyntaxFact::NumericOrder => Self::NumericOrder,
            SyntaxFact::RangeEnd => Self::RangeEnd,
            SyntaxFact::StaticName => Self::StaticName,
            SyntaxFact::QualifiedName => Self::QualifiedName,
            SyntaxFact::NumericExact => Self::NumericExact,
            SyntaxFact::StringDecoded => Self::StringDecoded,
            SyntaxFact::StringRaw => Self::StringRaw,
            SyntaxFact::StringEscaped => Self::StringEscaped,
            SyntaxFact::DecorationTarget => Self::DecorationTarget,
            SyntaxFact::DecorationArguments => Self::DecorationArguments,
            SyntaxFact::DecorationItem => Self::DecorationItem,
            SyntaxFact::BindingId => Self::BindingId,
            SyntaxFact::BindingKind => Self::BindingKind,
            SyntaxFact::BindingState => Self::BindingState,
            SyntaxFact::BindingAccess => Self::BindingAccess,
            SyntaxFact::BindingReads => Self::BindingReads,
            SyntaxFact::BindingWrites => Self::BindingWrites,
            SyntaxFact::ScopeId => Self::ScopeId,
            SyntaxFact::FlowReachable => Self::FlowReachable,
            SyntaxFact::FlowImplicitReturn => Self::FlowImplicitReturn,
            SyntaxFact::PatternStatus => Self::PatternStatus,
            SyntaxFact::PatternFlags => Self::PatternFlags,
            SyntaxFact::PatternCharacter => Self::PatternCharacter,
            SyntaxFact::PatternClass => Self::PatternClass,
            SyntaxFact::BindingDepth => Self::BindingDepth,
            SyntaxFact::BindingValueReads => Self::BindingValueReads,
            SyntaxFact::BindingDeclaration => Self::BindingDeclaration,
            SyntaxFact::FlowPath => Self::FlowPath,
            SyntaxFact::PatternSequence => Self::PatternSequence,
            SyntaxFact::PatternIssue => Self::PatternIssue,
            SyntaxFact::PatternReference => Self::PatternReference,
            SyntaxFact::BindingTarget => Self::BindingTarget,
            SyntaxFact::ConstantKey => Self::ConstantKey,
        }
    }
}

impl From<FlowOp> for FlowOperator {
    fn from(op: FlowOp) -> Self {
        match op {
            FlowOp::Absent => Self::Absent,
            FlowOp::LogicalOr => Self::LogicalOr,
            FlowOp::LogicalAnd => Self::LogicalAnd,
            FlowOp::NullishCoalescing => Self::NullishCoalescing,
            FlowOp::Equal => Self::Equal,
            FlowOp::NotEqual => Self::NotEqual,
            FlowOp::StrictEqual => Self::StrictEqual,
            FlowOp::StrictNotEqual => Self::StrictNotEqual,
            FlowOp::Less => Self::Less,
            FlowOp::LessEqual => Self::LessEqual,
            FlowOp::Greater => Self::Greater,
            FlowOp::GreaterEqual => Self::GreaterEqual,
            FlowOp::Add => Self::Add,
            FlowOp::Sub => Self::Sub,
            FlowOp::Mul => Self::Mul,
            FlowOp::Div => Self::Div,
            FlowOp::Rem => Self::Rem,
            FlowOp::Exp => Self::Exp,
            FlowOp::BitAnd => Self::BitAnd,
            FlowOp::BitOr => Self::BitOr,
            FlowOp::BitXor => Self::BitXor,
            FlowOp::ShiftLeft => Self::ShiftLeft,
            FlowOp::ShiftRight => Self::ShiftRight,
            FlowOp::UnsignedShiftRight => Self::UnsignedShiftRight,
            FlowOp::In => Self::In,
            FlowOp::Instanceof => Self::Instanceof,
            FlowOp::Assign => Self::Assign,
            FlowOp::AddAssign => Self::AddAssign,
            FlowOp::SubAssign => Self::SubAssign,
            FlowOp::MulAssign => Self::MulAssign,
            FlowOp::DivAssign => Self::DivAssign,
            FlowOp::RemAssign => Self::RemAssign,
            FlowOp::ExpAssign => Self::ExpAssign,
            FlowOp::ShiftLeftAssign => Self::ShiftLeftAssign,
            FlowOp::ShiftRightAssign => Self::ShiftRightAssign,
            FlowOp::UnsignedShiftRightAssign => Self::UnsignedShiftRightAssign,
            FlowOp::BitAndAssign => Self::BitAndAssign,
            FlowOp::BitOrAssign => Self::BitOrAssign,
            FlowOp::BitXorAssign => Self::BitXorAssign,
            FlowOp::LogicalOrAssign => Self::LogicalOrAssign,
            FlowOp::LogicalAndAssign => Self::LogicalAndAssign,
            FlowOp::NullishCoalescingAssign => Self::NullishCoalescingAssign,
            FlowOp::Not => Self::Not,
            FlowOp::BitNot => Self::BitNot,
            FlowOp::Typeof => Self::Typeof,
            FlowOp::Void => Self::Void,
            FlowOp::Delete => Self::Delete,
            FlowOp::Increment => Self::Increment,
            FlowOp::Decrement => Self::Decrement,
        }
    }
}

/// Comparison operator and signed integer threshold unpacked from `CountPred`.
pub(crate) struct CountThreshold {
    /// Ordering comparison applied to group cardinality.
    pub(crate) comparison: OrderComparison,
    /// Signed threshold bound.
    pub(crate) threshold: IntLiteral,
}

impl From<&str> for TextInput {
    fn from(value: &str) -> Self {
        Self(String::from(value))
    }
}

impl From<String> for TextInput {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<i64> for IntInput {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<usize> for CountInput {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<&str> for Kinds {
    fn from(kind: &str) -> Self {
        Self {
            selection: KindSelection::Only(vec![kind.into()]),
        }
    }
}

impl From<String> for Kinds {
    fn from(kind: String) -> Self {
        Self {
            selection: KindSelection::Only(vec![kind.into()]),
        }
    }
}

impl From<TextInput> for Kinds {
    fn from(kind: TextInput) -> Self {
        Self {
            selection: KindSelection::Only(vec![kind.0.into()]),
        }
    }
}

impl From<&str> for ValueMod<TextInput> {
    fn from(value: &str) -> Self {
        Self::Exact(TextInput(String::from(value)))
    }
}

impl From<String> for ValueMod<TextInput> {
    fn from(value: String) -> Self {
        Self::Exact(TextInput(value))
    }
}

impl From<TextInput> for ValueMod<TextInput> {
    fn from(value: TextInput) -> Self {
        Self::Exact(value)
    }
}

impl From<ValueMod<&str>> for ValueMod<TextInput> {
    fn from(value: ValueMod<&str>) -> Self {
        match value {
            ValueMod::Exact(v) => Self::Exact(TextInput(String::from(v))),
            ValueMod::Not(v) => Self::Not(TextInput(String::from(v))),
            ValueMod::Gt(v) => Self::Gt(TextInput(String::from(v))),
            ValueMod::Ge(v) => Self::Ge(TextInput(String::from(v))),
            ValueMod::Lt(v) => Self::Lt(TextInput(String::from(v))),
            ValueMod::Le(v) => Self::Le(TextInput(String::from(v))),
        }
    }
}

impl From<ValueMod<String>> for ValueMod<TextInput> {
    fn from(value: ValueMod<String>) -> Self {
        match value {
            ValueMod::Exact(v) => Self::Exact(TextInput(v)),
            ValueMod::Not(v) => Self::Not(TextInput(v)),
            ValueMod::Gt(v) => Self::Gt(TextInput(v)),
            ValueMod::Ge(v) => Self::Ge(TextInput(v)),
            ValueMod::Lt(v) => Self::Lt(TextInput(v)),
            ValueMod::Le(v) => Self::Le(TextInput(v)),
        }
    }
}

impl From<i64> for ValueMod<IntInput> {
    fn from(value: i64) -> Self {
        Self::Exact(IntInput(value))
    }
}

impl From<IntInput> for ValueMod<IntInput> {
    fn from(value: IntInput) -> Self {
        Self::Exact(value)
    }
}

impl From<ValueMod<i64>> for ValueMod<IntInput> {
    fn from(value: ValueMod<i64>) -> Self {
        match value {
            ValueMod::Exact(v) => Self::Exact(IntInput(v)),
            ValueMod::Not(v) => Self::Not(IntInput(v)),
            ValueMod::Gt(v) => Self::Gt(IntInput(v)),
            ValueMod::Ge(v) => Self::Ge(IntInput(v)),
            ValueMod::Lt(v) => Self::Lt(IntInput(v)),
            ValueMod::Le(v) => Self::Le(IntInput(v)),
        }
    }
}

impl From<PropRef> for ValueMod<PropRef> {
    fn from(value: PropRef) -> Self {
        Self::Exact(value)
    }
}

impl From<PropRef> for MatchKeySide {
    fn from(prop: PropRef) -> Self {
        Self::Prop(prop)
    }
}

impl From<Expr> for MatchKeySide {
    fn from(expr: Expr) -> Self {
        Self::Expr(expr)
    }
}

impl From<PropRef> for EmitValue {
    fn from(prop: PropRef) -> Self {
        Self::Prop(prop)
    }
}

impl From<Expr> for EmitValue {
    fn from(expr: Expr) -> Self {
        Self::Expr(expr)
    }
}

impl From<CountInput> for CountBound {
    fn from(n: CountInput) -> Self {
        if n.0 == 0_usize {
            Self::Zero
        } else {
            Self::Exact(n)
        }
    }
}

impl From<usize> for CountBound {
    fn from(n: usize) -> Self {
        if n == 0_usize {
            Self::Zero
        } else {
            Self::Exact(CountInput(n))
        }
    }
}

impl From<CountInput> for CountPred {
    fn from(n: CountInput) -> Self {
        Self::Eq(n)
    }
}

impl From<usize> for CountPred {
    fn from(n: usize) -> Self {
        Self::Eq(CountInput(n))
    }
}

impl From<Selector> for Arm {
    fn from(selector: Selector) -> Self {
        Self::Single(Box::new(selector))
    }
}

impl From<CountSelector> for Arm {
    fn from(group: CountSelector) -> Self {
        Self::Group(Box::new(group))
    }
}

impl From<CrossSelector> for Arm {
    fn from(cross: CrossSelector) -> Self {
        Self::Cross(Box::new(cross))
    }
}

impl From<GlobScope> for Selector {
    fn from(scope: GlobScope) -> Self {
        scope.selector
    }
}

impl From<GlobScope> for Arm {
    fn from(scope: GlobScope) -> Self {
        Self::Single(Box::new(scope.selector))
    }
}

impl From<GlobScope> for Query {
    fn from(scope: GlobScope) -> Self {
        Self::of(scope.selector)
    }
}

impl From<Arm> for Query {
    fn from(arm: Arm) -> Self {
        Self::of(arm)
    }
}

impl From<Selector> for Query {
    fn from(selector: Selector) -> Self {
        Self::of(selector)
    }
}

impl From<CountSelector> for Query {
    fn from(group: CountSelector) -> Self {
        Self::of(group)
    }
}

impl From<CrossSelector> for Query {
    fn from(cross: CrossSelector) -> Self {
        Self::of(cross)
    }
}
