//! Top-down `TreeCursor` descent, ancestor collection, and field-code resolution for Bash bindings.

use super::super::schemas;
use super::super::types::{BashNode, GrammarTables, RootNodeId};
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag};
use tree_sitter::{Node as TsNode, TreeCursor};

/// Phase of a flat single-loop top-down `TreeCursor` descent from `root` to `target`.
enum DescentPhase {
    /// Positioned on an ancestor node; emit it and descend to its first child covering `target`.
    AtAncestor,
    /// Scanning siblings at the current level to locate `target` or an enclosing child.
    ScanningSiblings,
    /// Descent terminated.
    Finished,
}

/// One step emitted by `TargetDescent::step`.
enum DescentStep<'ast> {
    /// Visited an ancestor node before descending into its children.
    Ancestor(TsNode<'ast>, FieldCode),
    /// Advanced cursor state; continue stepping.
    Continue,
    /// Reached `target` itself with its resolved incoming `FieldCode`.
    ReachedTarget(FieldCode),
    /// Could not descend further.
    Done,
}

/// Flat single-loop cursor descent state machine from `root` to `target`.
struct TargetDescent<'ast, 'a> {
    /// Active tree-sitter cursor.
    cursor: TreeCursor<'ast>,
    /// Precomputed grammar tables for field-code lookup.
    tables: &'a GrammarTables,
    /// Target start byte offset.
    target_start: usize,
    /// Target end byte offset.
    target_end: usize,
    /// Target node identity.
    target_id: usize,
    /// Current state-machine phase.
    phase: DescentPhase,
}

impl<'ast, 'a> TargetDescent<'ast, 'a> {
    /// Initialize a top-down descent cursor rooted at `root` toward `target`.
    fn new(root: TsNode<'ast>, target: TsNode<'_>, tables: &'a GrammarTables) -> Self {
        Self {
            cursor: root.walk(),
            tables,
            target_start: target.start_byte(),
            target_end: target.end_byte(),
            target_id: target.id(),
            phase: DescentPhase::AtAncestor,
        }
    }

    /// Resolve the current cursor position's incoming `FieldCode`.
    fn current_field_code(&self) -> FieldCode {
        self.cursor
            .field_id()
            .map_or(FieldCode::NO_FIELD, |raw_id| {
                schemas::field_code(self.tables, raw_id.get())
            })
    }

    /// Advance the descent by one O(1) cursor transition without inner loops.
    fn step(&mut self) -> DescentStep<'ast> {
        match self.phase {
            DescentPhase::AtAncestor => {
                let current = self.cursor.node();
                let field_code = self.current_field_code();
                if self
                    .cursor
                    .goto_first_child_for_byte(self.target_start)
                    .is_some()
                {
                    self.phase = DescentPhase::ScanningSiblings;
                } else {
                    self.phase = DescentPhase::Finished;
                }
                DescentStep::Ancestor(current, field_code)
            }
            DescentPhase::ScanningSiblings => {
                let child = self.cursor.node();
                if child.id() == self.target_id {
                    let field_code = self.current_field_code();
                    self.phase = DescentPhase::Finished;
                    return DescentStep::ReachedTarget(field_code);
                }
                let contains = if self.target_start < self.target_end {
                    child.start_byte() <= self.target_start && child.end_byte() >= self.target_end
                } else {
                    (child.start_byte() < self.target_start && child.end_byte() > self.target_start)
                        || (child.start_byte() == self.target_start
                            && child.end_byte() >= self.target_start)
                };
                if contains {
                    self.phase = DescentPhase::AtAncestor;
                    return DescentStep::Continue;
                }
                if child.start_byte() > self.target_start || !self.cursor.goto_next_sibling() {
                    self.phase = DescentPhase::Finished;
                    return DescentStep::Done;
                }
                DescentStep::Continue
            }
            DescentPhase::Finished => DescentStep::Done,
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
    let mut descent = TargetDescent::new(root, target, tables);
    loop {
        match descent.step() {
            DescentStep::Ancestor(current, field_code) => {
                if schemas::is_ast(tables, current.kind_id()) == Flag::Raised {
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
            }
            DescentStep::Continue => {}
            DescentStep::ReachedTarget(_) | DescentStep::Done => break,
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
    let mut descent = TargetDescent::new(root, target, tables);
    loop {
        match descent.step() {
            DescentStep::Ancestor(_, _) | DescentStep::Continue => {}
            DescentStep::ReachedTarget(field_code) => return field_code,
            DescentStep::Done => return FieldCode::NO_FIELD,
        }
    }
}

/// Build a canonical `BashNode` anchor for `anchor` relative to `root`.
pub(super) fn make_anchor<'ast>(
    root: TsNode<'ast>,
    root_id: RootNodeId,
    anchor: TsNode<'ast>,
    tables: &GrammarTables,
) -> BashNode<'ast> {
    let edges = if anchor.id() == root_id.0 {
        SiblingEdges::Neither
    } else {
        SiblingEdges::Both
    };
    BashNode {
        raw: anchor,
        field_code: resolve_field_code(root, anchor, tables),
        edges,
    }
}
