//! Top-down `TreeCursor` descent, ancestor collection, and field-code resolution for Bash bindings.

use super::super::schemas;
use super::super::types::{BashNode, GrammarTables};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Step result while descending a `TreeCursor` from `root` to `target`.
enum DescendStep {
    /// Moved to an ancestor child containing `target`.
    Descended,
    /// Reached `target` itself; stop before pushing `target`.
    ReachedTarget,
    /// Could not descend further.
    Done,
}

/// Descend `cursor` one level toward `target` using byte-indexed child lookup.
fn descend_to_target(cursor: &mut TreeCursor<'_>, target: TsNode<'_>) -> DescendStep {
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    let target_id = target.id();
    if cursor.goto_first_child_for_byte(target_start).is_none() {
        return DescendStep::Done;
    }
    loop {
        let child = cursor.node();
        if child.id() == target_id {
            return DescendStep::ReachedTarget;
        }
        let contains = if target_start < target_end {
            child.start_byte() <= target_start && child.end_byte() >= target_end
        } else {
            (child.start_byte() < target_start && child.end_byte() > target_start)
                || (child.start_byte() == target_start && child.end_byte() >= target_start)
        };
        if contains {
            return DescendStep::Descended;
        }
        if child.start_byte() > target_start || !cursor.goto_next_sibling() {
            return DescendStep::Done;
        }
    }
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(super) fn push_ancestors<'ast>(
    root: TsNode<'ast>,
    target: TsNode<'ast>,
    tables: &GrammarTables,
    ancestors: &mut Vec<BashNode<'ast>>,
) {
    if root.id() == target.id() {
        return;
    }
    let root_id = root.id();
    let mut cursor = root.walk();
    loop {
        let current = cursor.node();
        if schemas::is_ast(tables, current.kind_id()) == Flag::Raised {
            let field_code = cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                schemas::field_code(tables, raw_id.get())
            });
            let edges = if current.id() == root_id {
                SiblingEdges::Neither
            } else {
                SiblingEdges::Both
            };
            ancestors.push(BashNode {
                raw: current,
                field_code,
                edges,
            });
        }
        match descend_to_target(&mut cursor, target) {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget | DescendStep::Done => break,
        }
    }
}

/// Whether `node` has a named child sharing its exact byte span.
pub(super) fn has_same_span_child(node: TsNode<'_>) -> Flag {
    let start = node.start_byte();
    let end = node.end_byte();
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.start_byte() == start && child.end_byte() == end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Resolve the incoming grammar `FieldCode` of `target` by top-down cursor descent from `root`.
pub(super) fn resolve_field_code(
    root: TsNode<'_>,
    target: TsNode<'_>,
    tables: &GrammarTables,
) -> FieldCode {
    if root.id() == target.id() {
        return FieldCode::NO_FIELD;
    }
    let mut cursor = root.walk();
    loop {
        match descend_to_target(&mut cursor, target) {
            DescendStep::Descended => {}
            DescendStep::ReachedTarget => {
                return cursor.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                    schemas::field_code(tables, raw_id.get())
                });
            }
            DescendStep::Done => return FieldCode::NO_FIELD,
        }
    }
}
