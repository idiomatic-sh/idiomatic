//! Candidate-scoped catalog values and policy inputs.
use crate::{ByteSpan, Integer, NameText, SuppressionKind, SyntaxProperty};

/// Byte ranges of a grammar annotation and the production it governs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopedAnnotation {
    /// Original annotation, including its delimiters.
    pub span: ByteSpan,
    /// Complete extent of the annotated production.
    pub owner: ByteSpan,
}

/// An optional catalog property with a closed value domain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxValue {
    /// No such property on this syntax.
    Absent,
    /// Integer or truth value.
    Number(Integer),
    /// Textual or structural key.
    Text(String),
    /// Token structure and numeric constraints, aligned in preorder.
    Expression(ExpressionKey),
    /// Floating order in the declared or default precision and the contextual binary32 order.
    FloatOrder {
        /// Ordinary sort key.
        key: String,
        /// Rounding constraints to apply when comparing operands.
        precision: FloatPrecision,
    },
    /// One value and relative source range for each member of a collection.
    Items(Box<[SyntaxItem]>),
}

/// Precision of a floating literal, including the alternate order for a
/// literal whose type is determined by its peer.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FloatPrecision {
    /// A binary32 literal.
    Single,
    /// A binary64 literal.
    Double,
    /// The alternate ordering key when the peer requires binary32.
    Inferred(String),
}

/// A policy observes a range without permission to replace it.
#[derive(Clone, Copy, Debug)]
pub struct SuppressionRequest<'a> {
    /// Policy name.
    pub kind: SuppressionKind,
    /// Selected names.
    pub argument: NameText<'a>,
    /// Original result range.
    pub span: ByteSpan,
}

/// Candidate decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    /// Publish this candidate.
    Publish,
    /// Suppress this candidate.
    Suppress,
}

/// One element of a candidate-local collection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyntaxItem {
    /// Relative to the original capture.
    pub span: ByteSpan,
    /// Canonical element key.
    pub key: Box<str>,
}

/// Structural spelling with one entry for each contextual numeric literal.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ExpressionKey {
    /// Token boundaries and integer magnitudes.
    pub shape: Box<str>,
    /// Numeric constraints in source order.
    pub literals: Box<[LiteralKey]>,
}

/// Literal types that may be inferred from a comparison peer.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum LiteralKey {
    /// An empty suffix can unify with any explicit integer suffix.
    Integer(Box<str>),
    /// Explicit single precision, widened after rounding.
    Single(u64),
    /// Explicit double precision.
    Double(u64),
    /// Double and single precision, rounded independently.
    Inferred(u64, u64),
}

/// Context-sensitive equivalence of two expressions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compatibility {
    /// Both expressions agree at the shared precision.
    Compatible,
    /// Shape or type constraints conflict.
    Distinct,
}

impl From<(&ExpressionKey, &ExpressionKey)> for Compatibility {
    /// Compare with contextual type inference. Compatibility is not transitive.
    fn from((this, other): (&ExpressionKey, &ExpressionKey)) -> Self {
        let agrees = this.shape == other.shape
            && this.literals.len() == other.literals.len()
            && this
                .literals
                .iter()
                .zip(&other.literals)
                .all(|(left, right)| match (left, right) {
                    (LiteralKey::Integer(lhs), LiteralKey::Integer(rhs)) => {
                        lhs.is_empty() || rhs.is_empty() || lhs == rhs
                    }
                    (LiteralKey::Inferred(_, lhs), LiteralKey::Single(rhs))
                    | (LiteralKey::Single(rhs), LiteralKey::Inferred(_, lhs))
                    | (
                        LiteralKey::Inferred(lhs, _),
                        LiteralKey::Double(rhs) | LiteralKey::Inferred(rhs, _),
                    )
                    | (LiteralKey::Double(rhs), LiteralKey::Inferred(lhs, _)) => lhs == rhs,
                    _ => left == right,
                });
        if agrees {
            Self::Compatible
        } else {
            Self::Distinct
        }
    }
}

/// Parser-owned delimiters and the unmodified inner text in source coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RawComment {
    /// Whole comment.
    pub span: ByteSpan,
    /// Content without delimiters.
    pub body: ByteSpan,
}

/// Whether a surviving projection uses a comment policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommentDemand {
    /// No applicable candidates.
    Dormant,
    /// Return parsed comments in source order.
    Requested,
}

/// A missing value is distinct from an unanswered request.
#[derive(Debug)]
pub enum FactValue {
    /// The provider must answer before releasing the syntax tree.
    Pending,
    /// Includes absence when the property is undefined on the capture.
    Ready(SyntaxValue),
}

/// One file-relative property on a surviving binding.
#[derive(Debug)]
pub struct FactRequest {
    /// Original captured bytes.
    pub span: ByteSpan,
    /// Requested column.
    pub property: SyntaxProperty,
    /// Answer from this parse only.
    pub value: FactValue,
}

/// File-local answers returned before the parser releases its storage.
#[derive(Debug, Default)]
pub struct FileFacts {
    /// Scopes attached to syntax.
    pub annotations: Vec<ScopedAnnotation>,
    /// Original comments when requested.
    pub comments: Vec<RawComment>,
    /// Context-sensitive reads.
    pub requests: Vec<FactRequest>,
}
