//! Thin checked wrappers over `ryo_parser::DraftTreeArena` and leaf token recording for Haskell.

use crate::fields::HaskellField;
use crate::syntax::HaskellNodeKind;
use crate::tokens::{HaskellTokenKind, HaskellTokenMask};
use ryo_parser::{
    DraftNode, DraftTreeArena, NodeIndex, ParseError, SourceOffset, SourceSpan, checked_node_index,
};

/// Shared zero-metadata draft AST arena specialized for Haskell nodes and fields.
pub(crate) type HsDraftArena = DraftTreeArena<HaskellNodeKind, HaskellField>;

/// Shared 24-byte draft AST node specialized for Haskell nodes and fields.
pub(crate) type HsDraftNode = DraftNode<HaskellNodeKind, HaskellField>;

/// Optional `u32` draft node index avoiding bare `Option`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HsOptionalIdx {
    /// No node index present.
    Absent,
    /// Valid draft arena node index.
    At(u32),
}

/// Convert a `u32` index or byte offset into `usize` without lossy fallbacks or `as`.
#[inline]
pub(crate) fn u32_to_usize(value: u32) -> usize {
    if let Ok(wide) = usize::try_from(value) {
        return wide;
    }
    assert!(
        usize::try_from(value).is_ok(),
        "Haskell u32 index {value} does not fit in usize"
    );
    std::process::abort()
}

/// Convert a `usize` arena index into a checked non-sentinel `u32` (`< NO_NODE`).
#[inline]
pub(crate) fn checked_node_idx(value: usize) -> Result<u32, ParseError> {
    Ok(u32::from(checked_node_index(value)?))
}

/// Convert a `usize` byte offset into a checked `u32`.
#[inline]
pub(crate) fn checked_u32(value: usize) -> Result<u32, ParseError> {
    match u32::try_from(value) {
        Ok(narrow) => Ok(narrow),
        Err(_) => Err(ParseError::SourceTooLarge { byte_len: value }),
    }
}

/// Allocate one [`HsDraftNode`] in `draft`, returning its checked `u32` index.
#[inline]
pub(crate) fn alloc_draft(
    draft: &mut HsDraftArena,
    kind: HaskellNodeKind,
    field: HaskellField,
    start: u32,
    end: u32,
) -> Result<u32, ParseError> {
    let idx = draft.alloc(
        kind,
        field,
        SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end)),
        (),
    )?;
    Ok(u32::from(idx))
}

/// Checked immutable lookup of `draft[idx]`, failing loudly on out-of-bounds indices.
#[inline]
pub(crate) fn draft_node(draft: &HsDraftArena, idx: u32) -> Result<&HsDraftNode, ParseError> {
    draft.get(NodeIndex::try_from(idx)?)
}

/// Checked mutable lookup of `draft[idx]`, failing loudly on out-of-bounds indices.
#[inline]
pub(crate) fn draft_node_mut(
    draft: &mut HsDraftArena,
    idx: u32,
) -> Result<&mut HsDraftNode, ParseError> {
    draft.get_mut(NodeIndex::try_from(idx)?)
}

/// Append `child_idx` to the end of `parent_idx`'s child list in O(1) and expand `parent_idx`'s span.
///
/// # Errors
/// Returns [`ParseError`] if any referenced draft index is out of bounds, `child_idx == parent_idx`,
/// or `child_idx` was already attached to a parent.
#[inline]
pub(crate) fn append_child(
    draft: &mut HsDraftArena,
    parent_idx: u32,
    child_idx: u32,
    field: HaskellField,
) -> Result<(), ParseError> {
    draft.append_child_with_field(
        NodeIndex::try_from(parent_idx)?,
        NodeIndex::try_from(child_idx)?,
        field,
    )
}

/// Update `node_idx`'s inclusive start / exclusive end span to cover `start..end`.
///
/// # Errors
/// Returns [`ParseError`] if `node_idx` is out of bounds.
#[inline]
pub(crate) fn expand_span(
    draft: &mut HsDraftArena,
    node_idx: u32,
    start: u32,
    end: u32,
) -> Result<(), ParseError> {
    draft.expand_span(
        NodeIndex::try_from(node_idx)?,
        SourceSpan::new(SourceOffset::from(start), SourceOffset::from(end)),
    )
}

/// Extend `node_idx`'s exclusive end offset to at least `end` without moving `start` backwards.
///
/// # Errors
/// Returns [`ParseError`] if `node_idx` is out of bounds.
#[inline]
pub(crate) fn expand_end(
    draft: &mut HsDraftArena,
    node_idx: u32,
    end: u32,
) -> Result<(), ParseError> {
    draft.expand_end(NodeIndex::try_from(node_idx)?, SourceOffset::from(end))
}

/// Return the checked `(start, end)` byte span of `draft[idx]`.
///
/// # Errors
/// Returns [`ParseError`] if `idx` is out of bounds.
#[inline]
pub(crate) fn draft_span(draft: &HsDraftArena, idx: u32) -> Result<(u32, u32), ParseError> {
    let span = draft.span(NodeIndex::try_from(idx)?)?;
    Ok((u32::from(span.start), u32::from(span.end)))
}

/// Record the lexical token kind associated with a leaf Haskell AST node, if any.
#[inline]
pub(crate) fn record_leaf_token(kind: HaskellNodeKind, mask: &mut HaskellTokenMask) {
    let tok = if kind == HaskellNodeKind::Pragma {
        HaskellTokenKind::PragmaLex
    } else if matches!(
        kind,
        HaskellNodeKind::Variable
            | HaskellNodeKind::ImplicitVariable
            | HaskellNodeKind::Label
            | HaskellNodeKind::Name
    ) {
        HaskellTokenKind::VariableLex
    } else if kind == HaskellNodeKind::Constructor {
        HaskellTokenKind::ConstructorLex
    } else if kind == HaskellNodeKind::Operator {
        HaskellTokenKind::OperatorLex
    } else if kind == HaskellNodeKind::ConstructorOperator {
        HaskellTokenKind::ConstructorOperatorLex
    } else if kind == HaskellNodeKind::Integer {
        HaskellTokenKind::IntegerLex
    } else if kind == HaskellNodeKind::Float {
        HaskellTokenKind::FloatLex
    } else if kind == HaskellNodeKind::Char {
        HaskellTokenKind::CharLex
    } else if kind == HaskellNodeKind::String {
        HaskellTokenKind::StringLex
    } else if kind == HaskellNodeKind::ModuleId {
        HaskellTokenKind::ModuleIdLex
    } else if kind == HaskellNodeKind::QuasiquoteBody {
        HaskellTokenKind::QuasiquoteBodyLex
    } else {
        return;
    };
    mask.insert(tok);
}
