//! Internal zero-copy handles and worker storage for `ra_tree`.

use core::ops::Deref;
use ra_ap_syntax::GreenNode;
use ryo_language::{FieldCode, Offset};

/// Borrowed immutable Rowan green node backing every `RaNode` handle.
pub(super) type GreenData = <GreenNode as Deref>::Target;

/// Whether a handle refers to the file root or a nested grammar child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodePosition {
    /// Outermost `SourceFile` node (starts at byte 0, includes optional UTF-8 BOM).
    Root,
    /// Any descendant node inside the file.
    Child,
}

/// Zero-copy opaque handle into the borrowed `GreenNode` tree.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RaNode<'ast> {
    /// Borrowed immutable Rowan green node.
    pub(super) green: &'ast GreenData,
    /// Byte offset where this node starts in the repaired source.
    pub(super) start: Offset,
    /// Incoming grammar field code under the parent.
    pub(super) field: FieldCode,
    /// Child ordinal under the parent (0 for root) to disambiguate zero-width nodes.
    pub(super) ordinal: u32,
    /// Root vs child position marker for BOM span accounting.
    pub(super) position: NodePosition,
}

impl PartialEq for RaNode<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.start == other.start
            && self.field == other.field
            && self.ordinal == other.ordinal
            && self.position == other.position
            && self.green.kind() == other.green.kind()
            && self.green.text_len() == other.green.text_len()
    }
}

impl Eq for RaNode<'_> {}

/// Worker-local reusable scratch retained across Rust files.
#[derive(Debug, Default)]
pub(crate) struct RaTreeStorage;

/// Whether a numeric literal denotes an integer or floating-point value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NumericForm {
    /// Integer scalar literal.
    Integer,
    /// Floating-point scalar literal.
    Float,
}

/// Sign prefix folded while reading numeric literal ordering or scalar values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Signedness {
    /// Non-negative value.
    Positive,
    /// Negated value.
    Negative,
}

/// Failure while extracting a node-local language fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FactMiss {
    /// Malformed or incomplete syntax node.
    Syntax,
    /// Property is valid for Rust generally but does not apply to this node.
    Inapplicable,
    /// Numeric value exceeds the query integer domain.
    Overflow,
}
