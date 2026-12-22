//! Compile-time value domains.
use super::types::{MatchProperty, MatchValue};
use ryo_relations::description::types::SyntaxProperty;
/// Scalar domains are checked before visiting any file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarDomain {
    /// Structural compatibility has no ordering or textual representation.
    Expression,
    /// Borrowed source bytes.
    Text,
    /// Integer coordinates and arithmetic.
    Number,
}
/// Determine a scalar's domain without inspecting data.
impl From<&MatchValue> for ScalarDomain {
    fn from(value: &MatchValue) -> Self {
        match value {
            MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::ExpressionKey)) => {
                ScalarDomain::Expression
            }
            MatchValue::Bytes(_)
            | MatchValue::Read(
                _,
                MatchProperty::Text
                | MatchProperty::File
                | MatchProperty::Fact(
                    SyntaxProperty::NumericOrder
                    | SyntaxProperty::NumericDigits
                    | SyntaxProperty::NumericSuffix
                    | SyntaxProperty::StringDecoded
                    | SyntaxProperty::StaticName
                    | SyntaxProperty::DecorationTarget
                    | SyntaxProperty::DecorationItem
                    | SyntaxProperty::BindingKind
                    | SyntaxProperty::BindingState
                    | SyntaxProperty::BindingAccess
                    | SyntaxProperty::FlowExit
                    | SyntaxProperty::PatternStatus
                    | SyntaxProperty::PatternFlags
                    | SyntaxProperty::PatternCharacter
                    | SyntaxProperty::BindingTarget
                    | SyntaxProperty::PatternReference
                    | SyntaxProperty::PatternIssue
                    | SyntaxProperty::PatternSequence
                    | SyntaxProperty::BindingDeclaration
                    | SyntaxProperty::PatternClass
                    | SyntaxProperty::DecorationArguments,
                ),
            )
            | MatchValue::Between(_, _)
            | MatchValue::StripSuffix(_, _)
            | MatchValue::StripPrefix(_, _) => ScalarDomain::Text,
            MatchValue::BitLength(..)
            | MatchValue::SameSet(..)
            | MatchValue::Path(_)
            | MatchValue::Maximum(_)
            | MatchValue::Number(_)
            | MatchValue::Read(_, _)
            | MatchValue::Add(_, _)
            | MatchValue::Subtract(_, _) => ScalarDomain::Number,
        }
    }
}
