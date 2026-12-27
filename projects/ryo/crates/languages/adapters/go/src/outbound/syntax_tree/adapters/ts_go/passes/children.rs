//! Pure `tree-sitter-go` child, sibling, and cursor traversal helpers for `TsGoTreeService`.

use super::super::types::{
    CursorStep, GoGrammarTables, GoNode, MappedNode, MappedTsField, SingleMatch, WalkStep,
};
use crate::domain::nodes::types::Node;
use core::num::NonZeroUsize;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, SiblingEdges};
use ryo_language::{FieldCode, Flag};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Advance `cursor` one raw step without touching visitor or stack state.
#[inline]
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

/// Whether `field` is guaranteed to hold at most one child on `node` by `tree-sitter-go`.
#[inline]
fn is_single_for_node(node: TsNode<'_>, field: FieldCode, tables: &GoGrammarTables) -> Flag {
    if matches!(
        tables.single_field_by_code.get(usize::from(field.0)),
        Some(&Flag::Raised)
    ) {
        return Flag::Raised;
    }
    let Some(&MappedTsField::Present(ts_fid)) = tables.ts_field_by_code.get(usize::from(field.0))
    else {
        return Flag::Lowered;
    };
    if tables.fields.ty == MappedTsField::Present(ts_fid) {
        return if node.kind_id() == tables.type_case_kind_id.0 {
            Flag::Lowered
        } else {
            Flag::Raised
        };
    }
    if tables.fields.name == MappedTsField::Present(ts_fid)
        && let Some(&MappedNode::Known(kind)) = tables.node_by_id.get(usize::from(node.kind_id()))
        && !matches!(
            kind,
            Node::ConstSpec
                | Node::FieldDeclaration
                | Node::ParameterDeclaration
                | Node::TypeParameterDeclaration
                | Node::VarSpec
        )
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Append all non-comment named children of `node` in source order into `out` reusing `cursor`.
#[inline]
pub(in super::super) fn push_children<'ast>(
    node: GoNode<'ast>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
    out: &mut Vec<GoNode<'ast>>,
) {
    let comment_id = tables.comment_kind_id.0;
    cursor.reset(node.inner);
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

/// Append all non-comment named children of `node` matching `field` into `out` reusing `cursor`.
#[inline]
pub(in super::super) fn push_field_children<'ast>(
    node: GoNode<'ast>,
    field: FieldCode,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
    out: &mut Vec<GoNode<'ast>>,
) {
    let Some(&MappedTsField::Present(ts_field_id)) =
        tables.ts_field_by_code.get(usize::from(field.0))
    else {
        return;
    };
    let comment_id = tables.comment_kind_id.0;
    let Some(first) = node.inner.child_by_field_id(ts_field_id.get()) else {
        return;
    };
    if is_single_for_node(node.inner, field, tables) == Flag::Raised {
        if first.is_named() && first.kind_id() != comment_id {
            out.push(GoNode {
                inner: first,
                field,
            });
        }
        return;
    }
    cursor.reset(node.inner);
    if !cursor.goto_first_child() {
        return;
    }
    loop {
        if cursor.field_id() == Some(ts_field_id) {
            let child = cursor.node();
            if child.is_named() && child.kind_id() != comment_id {
                out.push(GoNode {
                    inner: child,
                    field,
                });
            }
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
}

/// Resolve the unique non-comment named child of `node` matching `field` reusing `cursor`.
#[inline]
pub(in super::super) fn find_field_child<'ast>(
    node: GoNode<'ast>,
    field: FieldCode,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'ast>,
) -> FieldChild<GoNode<'ast>> {
    let Some(&MappedTsField::Present(ts_field_id)) =
        tables.ts_field_by_code.get(usize::from(field.0))
    else {
        return FieldChild::Absent;
    };
    let comment_id = tables.comment_kind_id.0;
    let Some(first) = node.inner.child_by_field_id(ts_field_id.get()) else {
        return FieldChild::Absent;
    };
    if is_single_for_node(node.inner, field, tables) == Flag::Raised {
        return if first.is_named() && first.kind_id() != comment_id {
            FieldChild::Single(GoNode {
                inner: first,
                field,
            })
        } else {
            FieldChild::Absent
        };
    }
    cursor.reset(node.inner);
    if !cursor.goto_first_child() {
        return FieldChild::Absent;
    }
    let mut matched = SingleMatch::Absent;
    loop {
        if cursor.field_id() == Some(ts_field_id) {
            let child = cursor.node();
            if child.is_named() && child.kind_id() != comment_id {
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
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    match matched {
        SingleMatch::Absent => FieldChild::Absent,
        SingleMatch::Single(single) => FieldChild::Single(single),
    }
}
