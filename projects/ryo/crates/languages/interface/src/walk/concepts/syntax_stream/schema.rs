//! Candidate-scoped catalog values and policy inputs.
use crate::{ByteSpan, Integer, NameText, SuppressionKind};

/// An optional catalog property with a closed value domain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxValue {
    /// No such property on this syntax.
    Absent,
    /// Integer or truth value.
    Number(Integer),
    /// Textual or structural key.
    Text(String),
    /// Floating order in the declared or default precision and the contextual binary32 order.
    FloatOrder {
        /// Ordinary sort key.
        key: String,
        /// Rounding constraints to apply when comparing operands.
        precision: FloatPrecision,
    },
    /// One value and relative source range for each member of a collection.
    Items(Vec<SyntaxItem>),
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
    pub key: String,
}
