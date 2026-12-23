//! The types of the `ra_ap_syntax` adapter: plain data, public fields and derives, with no constructor and no inherent impl.
use ra_ap_syntax::SyntaxNode;
use rustc_hash::FxHashMap;
use ryo_language::{Count, FieldCode};
/// Position and grammar role.
#[derive(Clone, Copy)]
pub(super) struct Incoming {
    /// Production slot.
    pub(super) field: FieldCode,
    /// Position.
    pub(super) index: Count,
    /// Preceding significant children.
    pub(super) significant: Count,
}
/// Indexed only on a role or position request.
#[derive(Default)]
pub(super) struct RowanChildren<N> {
    /// Grammar order.
    pub(super) all: Vec<N>,
    /// Per-field order.
    pub(super) roles: FxHashMap<FieldCode, Vec<N>>,
    /// Incoming field, ordinal and significant position.
    pub(super) incoming: FxHashMap<N, Incoming>,
}
/// Failure extracting a property.
pub(super) enum ScalarFailure {
    /// Malformed syntax or missing delimiters.
    Syntax,
    /// The requested property does not apply.
    Inapplicable,
    /// Value outside the numeric property domain.
    Number,
}
/// Numeric family.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ScalarForm {
    /// Integral literal.
    Integer,
    /// Floating-point literal or suffix.
    Float,
}
/// Sign of a folded literal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Sign {
    /// Non-negated magnitude.
    Positive,
    /// Negated magnitude.
    Negative,
}
/// Explicit or inferred floating precision.
#[derive(Clone, Copy)]
pub(super) enum NumericPrecision {
    /// Unconstrained float.
    Inferred,
    /// Single precision.
    Single,
    /// Double precision.
    Double,
}
/// Evaluation of a subtree.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RowanEffect {
    /// No effectful production.
    Pure,
    /// At least one effectful production.
    Observable,
}

/// Reusable native allocation owned by one worker.
#[derive(Default)]
pub(crate) struct RowanStorage(pub(crate) Vec<SyntaxNode>);
