//! Pure `tree-sitter-go` child, sibling, and cursor traversal helpers for `TsGoTreeService`.

use super::super::types::{
    CursorStep, GoGrammarTables, GoNode, MappedTsField, SingleMatch, WalkStep,
};
use core::num::NonZeroUsize;
use ryo_language::FieldCode;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};
use tree_sitter::TreeCursor;

/// Advance `cursor` one raw step without touching visitor or stack state.
pub(in super::super) fn advance_cursor(
    cursor: &mut TreeCursor<'_>,
    step: &mut WalkStep,
) -> CursorStep {
    match *step {
        WalkStep::Descend => {
            if cursor.goto_first_child() {
                CursorStep::AtNode
            } else {
                *step = WalkStep::Advance;
                CursorStep::LeaveParent
            }
        }
        WalkStep::Advance => {
            if cursor.goto_next_sibling() {
                CursorStep::AtNode
            } else if cursor.goto_parent() {
                CursorStep::LeaveParent
            } else {
                CursorStep::Done
            }
        }
    }
}

/// Classify whether `node` has non-comment named previous and/or next siblings.
#[inline]
pub(in super::super) fn sibling_edges(node: GoNode<'_>, tables: &GoGrammarTables) -> SiblingEdges {
    let comment_id = tables.comment_kind_id.0;
    let mut prev = node.inner.prev_named_sibling();
    while let Some(cand) = prev {
        if cand.kind_id() != comment_id {
            break;
        }
        prev = cand.prev_named_sibling();
    }
    let mut next = node.inner.next_named_sibling();
    while let Some(cand) = next {
        if cand.kind_id() != comment_id {
            break;
        }
        next = cand.next_named_sibling();
    }
    match (prev.is_some(), next.is_some()) {
        (true, true) => SiblingEdges::Both,
        (false, true) => SiblingEdges::NoPrev,
        (true, false) => SiblingEdges::NoNext,
        (false, false) => SiblingEdges::Neither,
    }
}

/// Append all non-comment named children of `node` in source order into `out`.
pub(in super::super) fn push_children<'ast>(
    node: GoNode<'ast>,
    tables: &GoGrammarTables,
    out: &mut Vec<GoNode<'ast>>,
) {
    let comment_id = tables.comment_kind_id.0;
    let mut cursor = node.inner.walk();
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        let child = cursor.node();
        if child.is_named() && child.kind_id() != comment_id {
            let field = cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                tables
                    .field_by_ts_id
                    .get(NonZeroUsize::from(fid).get())
                    .copied()
                    .unwrap_or(FieldCode::NO_FIELD)
            });
            out.push(GoNode {
                inner: child,
                field,
            });
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Append all non-comment named children of `node` matching `field` into `out`.
pub(in super::super) fn push_field_children<'ast>(
    node: GoNode<'ast>,
    field: FieldCode,
    tables: &GoGrammarTables,
    out: &mut Vec<GoNode<'ast>>,
) {
    let Some(&MappedTsField::Present(ts_field_id)) =
        tables.ts_field_by_code.get(usize::from(field.0))
    else {
        return;
    };
    let comment_id = tables.comment_kind_id.0;
    let mut cursor = node.inner.walk();
    for child in node.inner.children_by_field_id(ts_field_id, &mut cursor) {
        if child.is_named() && child.kind_id() != comment_id {
            out.push(GoNode {
                inner: child,
                field,
            });
        }
    }
}

/// Resolve the unique non-comment named child of `node` matching `field`.
pub(in super::super) fn find_field_child<'ast>(
    node: GoNode<'ast>,
    field: FieldCode,
    tables: &GoGrammarTables,
) -> FieldChild<GoNode<'ast>> {
    let Some(&MappedTsField::Present(ts_field_id)) =
        tables.ts_field_by_code.get(usize::from(field.0))
    else {
        return FieldChild::Absent;
    };
    let comment_id = tables.comment_kind_id.0;
    let mut cursor = node.inner.walk();
    let mut matched = SingleMatch::Absent;
    for child in node.inner.children_by_field_id(ts_field_id, &mut cursor) {
        if !child.is_named() || child.kind_id() == comment_id {
            continue;
        }
        match matched {
            SingleMatch::Absent => {
                matched = SingleMatch::Single(GoNode {
                    inner: child,
                    field,
                });
            }
            SingleMatch::Single(_) => return FieldChild::Multiple,
        }
    }
    match matched {
        SingleMatch::Absent => FieldChild::Absent,
        SingleMatch::Single(single) => FieldChild::Single(single),
    }
}
