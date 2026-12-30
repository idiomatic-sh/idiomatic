//! Nominal tag types for `SyntaxProperty`, `FlowOperator`, and `Comparison` canonical encoding.

mod conversions;

/// Canonical single-byte discriminant for a `SyntaxProperty`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxPropertyTag(pub(crate) u8);

/// Canonical single-byte discriminant for a `FlowOperator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlowOperatorTag(pub(crate) u8);
