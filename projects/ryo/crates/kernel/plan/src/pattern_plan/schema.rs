//! Compile-time value domains.
use super::types::{MatchProperty, MatchValue, Navigation, PatternFault, StructuralMatch};
use ryo_relations::description::types::{KindVocabulary, SyntaxProperty};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;

/// Whether a vocabulary node kind is a pure lexical leaf (zero AST node descendants).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeafKind {
    /// No AST node descendants in the declared grammar closure.
    Leaf,
    /// Compound production or undeclared kind.
    Compound,
}

impl LeafKind {
    /// Classify `kind` against `vocabulary.grammar`.
    pub(super) fn classify(vocabulary: &KindVocabulary, node_count: Count, kind: KindBits) -> Self {
        let code = u16::from(kind);
        if usize::from(code) < usize::from(node_count)
            && vocabulary.grammar.iter().any(|entry| {
                entry.root == code
                    && entry
                        .descendants
                        .iter()
                        .all(|&desc| usize::from(desc) >= usize::from(node_count))
            })
        {
            Self::Leaf
        } else {
            Self::Compound
        }
    }
}

/// Validate a non-empty list of exact operator spellings against `vocabulary.fixed`.
pub(super) fn validate_op_spellings(
    vocabulary: &KindVocabulary,
    names: &[WordText],
) -> Result<Vec<WordText>, PatternFault> {
    if names.is_empty() {
        return Err(PatternFault::Element);
    }
    for name in names {
        if !vocabulary
            .fixed
            .iter()
            .any(|entry| entry.as_ref() == name.as_ref())
        {
            return Err(PatternFault::Element);
        }
    }
    Ok(names.to_vec())
}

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
            | MatchValue::ByteSet(_)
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
