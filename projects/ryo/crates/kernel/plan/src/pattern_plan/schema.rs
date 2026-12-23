//! Compile-time value domains.
use super::types::{MatchProperty, MatchValue, Navigation, PatternFault, StructuralMatch};
use ryo_relations::description::types::{KindVocabulary, SyntaxProperty};
use ryo_table::table::types::Count;

/// Count descendant searches bottom up after all definitions have been expanded.
pub(super) struct DescendantScans(Count);

impl TryFrom<(&StructuralMatch, &KindVocabulary)> for DescendantScans {
    type Error = PatternFault;
    fn try_from(
        (shape, vocabulary): (&StructuralMatch, &KindVocabulary),
    ) -> Result<Self, PatternFault> {
        let mut scans = 0_usize;
        for edge in &shape.edges {
            let nested = usize::from(Self::try_from((&edge.target, vocabulary))?.0);
            if edge.navigation == Navigation::Ancestor && nested > 0 {
                if nested > 1 {
                    return Err(PatternFault::Element);
                }
                for kind in &edge.target.kinds {
                    let word = vocabulary
                        .kinds
                        .get(usize::from(u16::from(*kind)))
                        .ok_or(PatternFault::Element)?;
                    if vocabulary.roots.contains(word) {
                        return Err(PatternFault::Element);
                    }
                }
            }
            scans += nested + usize::from(edge.navigation == Navigation::Descendant);
        }
        Ok(Self(scans.into()))
    }
}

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
            | MatchValue::DistinctCount(_)
            | MatchValue::Number(_)
            | MatchValue::Read(_, _)
            | MatchValue::Add(_, _)
            | MatchValue::Subtract(_, _) => ScalarDomain::Number,
        }
    }
}
