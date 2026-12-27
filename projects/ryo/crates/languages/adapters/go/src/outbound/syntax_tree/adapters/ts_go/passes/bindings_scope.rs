//! Reusable lexical scope name tracker, ancestor resolution, and node helpers for Go bindings.

use super::super::schemas;
use super::super::types::{
    GoBindingKind, GoGrammarTables, GoNode, IdentSlice, MappedNode, TsChild,
};
use super::go_scope;
use crate::domain::nodes::types::Node;
use core::num::NonZeroUsize;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{FieldCode, Flag};
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Explicit iterative worklist action replacing recursive AST calls in [`super::bindings`].
pub(super) enum VisitAction<'tree> {
    /// Visit one AST node.
    Visit(TsNode<'tree>),
    /// Enqueue all non-comment named children of a container node in source order.
    VisitChildren(TsNode<'tree>),
    /// Pop the active nested lexical scope.
    ExitScope,
    /// Declare parameter bindings from a `parameter_list` into the active callable scope.
    DeclareParamList {
        /// Parameter list node.
        list: TsNode<'tree>,
        /// Binding category (`Receiver`, `Parameter`, or `Result`).
        kind: GoBindingKind,
    },
    /// Bind LHS targets of a short variable declaration (`:=`) after its RHS has been visited.
    BindShortVarLhs {
        /// LHS expression list.
        lhs: TsNode<'tree>,
        /// Enclosing declaration anchor node.
        anchor: TsNode<'tree>,
    },
    /// Visit LHS targets of an assignment statement after its RHS has been visited.
    AssignLhs {
        /// LHS expression list.
        lhs: TsNode<'tree>,
        /// Access kind (`Write` for `=`, `ReadWrite` for compound assignment).
        access: BindingAccess,
    },
    /// Process LHS targets of a `range_clause` or `receive_statement` after its RHS.
    RangeOrReceiveLhs {
        /// Enclosing `range_clause` or `receive_statement` node.
        node: TsNode<'tree>,
        /// LHS expression list.
        lhs: TsNode<'tree>,
    },
    /// Declare local `var_spec` or `const_spec` identifiers after visiting type and value.
    DeclareLocalValueSpec {
        /// Enclosing `var_spec` or `const_spec` node.
        node: TsNode<'tree>,
        /// Binding category (`Var` or `Const`).
        kind: GoBindingKind,
    },
    /// Visit composite literal body whose keyed elements use expression keys (map/slice/array).
    VisitExprKeyLiteralBody(TsNode<'tree>),
    /// Visit composite literal body whose bare identifier keys are struct field labels.
    VisitStructLiteralBody(TsNode<'tree>),
}

/// Generation-indexed flat lexical scope name tracker avoiding per-block hash-set allocations.
pub(super) struct ScopeNameTracker<'ast> {
    /// Active name -> generation id of the innermost scope where it was declared.
    name_gen: FxHashMap<Cow<'ast, str>, u32>,
    /// Stack of active scope generation ids (bottom is `1` for package scope).
    gen_stack: Vec<u32>,
    /// Monotonically increasing scope generation counter.
    next_gen: u32,
    /// Undo log recording `(name, previous_gen)` where `0` means the name was absent prior to insertion.
    undo_log: Vec<(Cow<'ast, str>, u32)>,
    /// Start index in `undo_log` for each nested scope above package scope.
    undo_marks: Vec<usize>,
}

impl<'ast> ScopeNameTracker<'ast> {
    /// Create a tracker initialized with the package/file root scope (generation `1`).
    pub(super) fn new() -> Self {
        Self {
            name_gen: FxHashMap::default(),
            gen_stack: vec![1_u32],
            next_gen: 1_u32,
            undo_log: Vec::new(),
            undo_marks: Vec::new(),
        }
    }

    /// Push a new nested lexical scope generation without heap-allocating a per-scope set.
    #[inline]
    pub(super) fn push_scope(&mut self) {
        self.next_gen = self.next_gen.saturating_add(1_u32);
        self.gen_stack.push(self.next_gen);
        self.undo_marks.push(self.undo_log.len());
    }

    /// Pop the active nested scope and restore overwritten outer-scope generations.
    #[inline]
    pub(super) fn pop_scope(&mut self) {
        let popped_gen = self.gen_stack.pop();
        debug_assert!(popped_gen.is_some(), "matching lexical scope frame");
        if let Some(mark) = self.undo_marks.pop() {
            while self.undo_log.len() > mark {
                if let Some((name, prev_gen)) = self.undo_log.pop() {
                    if prev_gen == 0_u32 {
                        match self.name_gen.remove(name.as_ref()) {
                            Some(_) | None => {}
                        }
                    } else {
                        self.name_gen.extend([(name, prev_gen)]);
                    }
                }
            }
        }
    }

    /// Current active scope generation id.
    #[inline]
    fn current_gen(&self) -> u32 {
        self.gen_stack.last().copied().unwrap_or(1_u32)
    }

    /// Whether the tracker is currently inside a nested scope below the file package scope.
    #[inline]
    pub(super) fn in_nested_scope(&self) -> Flag {
        if self.gen_stack.len() > 1_usize {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether `name` is already declared in the innermost active lexical scope.
    #[inline]
    pub(super) fn contains_in_current(&self, name: &str) -> Flag {
        if self.name_gen.get(name).copied() == Some(self.current_gen()) {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Mark `name` as declared in the innermost active scope, returning `Flag::Raised` if newly inserted.
    #[inline]
    pub(super) fn insert_in_current(&mut self, name: Cow<'ast, str>) -> Flag {
        let cur = self.current_gen();
        let nested = self.gen_stack.len() > 1_usize;
        if let Some(slot) = self.name_gen.get_mut(name.as_ref()) {
            if *slot == cur {
                return Flag::Lowered;
            }
            let prev = *slot;
            *slot = cur;
            if nested {
                self.undo_log.push((name, prev));
            }
            return Flag::Raised;
        }
        if nested {
            self.undo_log.push((name.clone(), 0_u32));
        }
        self.name_gen.extend([(name, cur)]);
        Flag::Raised
    }
}

/// Resolve the `FieldCode` at the current `TreeCursor` position in O(1).
#[inline]
fn cursor_field_code(cursor: &TreeCursor<'_>, tables: &GoGrammarTables) -> FieldCode {
    cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
        tables
            .field_by_ts_id
            .get(NonZeroUsize::from(fid).get())
            .copied()
            .unwrap_or(FieldCode::NO_FIELD)
    })
}

/// Append canonical AST ancestors of `target` in root-to-parent order and return `target`'s field code.
pub(in super::super) fn push_ancestors_and_field<'tree>(
    root: TsNode<'tree>,
    target: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    ancestors: &mut Vec<GoNode<'tree>>,
) -> FieldCode {
    let root_id = root.id();
    let target_id = target.id();
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    cursor.reset(root);
    loop {
        let curr = cursor.node();
        if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
            let field = cursor_field_code(cursor, tables);
            if curr.id() == target_id {
                return field;
            }
            if matches!(
                tables.node_by_id.get(usize::from(curr.kind_id())),
                Some(&MappedNode::Known(_))
            ) {
                let edges = if curr.id() == root_id {
                    SiblingEdges::Neither
                } else {
                    SiblingEdges::Both
                };
                ancestors.push(GoNode {
                    inner: curr,
                    field,
                    edges,
                });
            }
            if cursor.goto_first_child_for_byte(target_start).is_none() {
                return FieldCode::NO_FIELD;
            }
        } else if curr.start_byte() <= target_start {
            if !cursor.goto_next_sibling() {
                return FieldCode::NO_FIELD;
            }
        } else {
            return FieldCode::NO_FIELD;
        }
    }
}

/// Resolve the incoming grammar `FieldCode` of `target` by top-down cursor descent from `root`.
pub(in super::super) fn resolve_field_code<'tree>(
    root: TsNode<'tree>,
    target: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
) -> FieldCode {
    let target_id = target.id();
    if root.id() == target_id {
        return FieldCode::NO_FIELD;
    }
    let target_start = target.start_byte();
    let target_end = target.end_byte();
    cursor.reset(root);
    loop {
        let curr = cursor.node();
        if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
            if curr.id() == target_id {
                return cursor_field_code(cursor, tables);
            }
            if cursor.goto_first_child_for_byte(target_start).is_none() {
                return FieldCode::NO_FIELD;
            }
        } else if curr.start_byte() <= target_start {
            if !cursor.goto_next_sibling() {
                return FieldCode::NO_FIELD;
            }
        } else {
            return FieldCode::NO_FIELD;
        }
    }
}

/// Classify whether `name` is a Go universe-block predeclared identifier (Go 1.21+).
#[inline]
pub(super) fn builtin_status(name: IdentSlice<'_>) -> BuiltinStatus {
    match name.0 {
        "any" | "append" | "bool" | "byte" | "cap" | "clear" | "close" | "comparable"
        | "complex" | "complex128" | "complex64" | "copy" | "delete" | "error" | "false"
        | "float32" | "float64" | "imag" | "int" | "int16" | "int32" | "int64" | "int8"
        | "iota" | "len" | "make" | "max" | "min" | "new" | "nil" | "panic" | "print"
        | "println" | "real" | "recover" | "rune" | "string" | "true" | "uint" | "uint16"
        | "uint32" | "uint64" | "uint8" | "uintptr" => BuiltinStatus::Builtin,
        _ => BuiltinStatus::User,
    }
}

/// Whether a composite literal type is syntactically known to be a map, slice, or array.
pub(super) fn composite_has_expr_keys(lit: TsNode<'_>, tables: &GoGrammarTables) -> Flag {
    let TsChild::Present(ty) = schemas::child_of(lit, tables.fields.ty) else {
        return Flag::Raised;
    };
    let Some(&MappedNode::Known(kind)) = tables.node_by_id.get(usize::from(ty.kind_id())) else {
        return Flag::Lowered;
    };
    if matches!(
        kind,
        Node::MapType | Node::SliceType | Node::ArrayType | Node::ImplicitLengthArrayType
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Enqueue every non-comment named child of `node` in source order onto `work`.
pub(super) fn push_children<'tree>(
    node: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let comment_id = tables.comment_kind_id.0;
    let start = work.len();
    cursor.reset(node);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named() && child.kind_id() != comment_id {
                work.push(VisitAction::Visit(child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = work.get_mut(start..) {
        pushed.reverse();
    }
}

/// Enqueue only the type expressions of a `parameter_list` in source order onto `work`.
pub(super) fn push_param_list_types<'tree>(
    list: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(list);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named()
                && matches!(
                    go_scope::kind_of(child, tables),
                    MappedNode::Known(
                        Node::ParameterDeclaration | Node::VariadicParameterDeclaration
                    )
                )
                && let TsChild::Present(ty) = schemas::child_of(child, tables.fields.ty)
            {
                work.push(VisitAction::Visit(ty));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = work.get_mut(start..) {
        pushed.reverse();
    }
}

/// Enqueue constraint types of a `type_parameter_list` in source order onto `work`.
pub(super) fn push_type_param_constraints<'tree>(
    list: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(list);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named()
                && go_scope::kind_of(child, tables)
                    == MappedNode::Known(Node::TypeParameterDeclaration)
                && let TsChild::Present(ty) = schemas::child_of(child, tables.fields.ty)
            {
                work.push(VisitAction::Visit(ty));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = work.get_mut(start..) {
        pushed.reverse();
    }
}

/// Enqueue composite literal elements where keyed elements carry expression keys (map/slice/array).
pub(super) fn push_expr_key_literal_body<'tree>(
    body: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(body);
    if cursor.goto_first_child() {
        loop {
            let elem = cursor.node();
            if elem.is_named() {
                if go_scope::kind_of(elem, tables) == MappedNode::Known(Node::KeyedElement) {
                    if let TsChild::Present(key) = schemas::child_of(elem, tables.fields.key) {
                        work.push(VisitAction::Visit(key));
                    }
                    if let TsChild::Present(val) = schemas::child_of(elem, tables.fields.value) {
                        work.push(VisitAction::Visit(val));
                    }
                } else {
                    work.push(VisitAction::Visit(elem));
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = work.get_mut(start..) {
        pushed.reverse();
    }
}

/// Enqueue one composite literal element for a struct literal, skipping bare field labels.
fn push_struct_literal_elem<'tree>(
    elem: TsNode<'tree>,
    tables: &GoGrammarTables,
    work: &mut Vec<VisitAction<'tree>>,
) {
    if go_scope::kind_of(elem, tables) != MappedNode::Known(Node::KeyedElement) {
        work.push(VisitAction::Visit(elem));
        return;
    }
    if let TsChild::Present(key) = schemas::child_of(elem, tables.fields.key) {
        let bare_field_label = go_scope::kind_of(key, tables)
            == MappedNode::Known(Node::LiteralElement)
            && key.named_child(0_u32).is_some_and(|inner| {
                go_scope::kind_of(inner, tables) == MappedNode::Known(Node::Identifier)
            });
        if !bare_field_label {
            work.push(VisitAction::Visit(key));
        }
    }
    if let TsChild::Present(val) = schemas::child_of(elem, tables.fields.value) {
        work.push(VisitAction::Visit(val));
    }
}

/// Enqueue composite literal elements, skipping struct field labels in `S{Field: val}`.
pub(super) fn push_struct_literal_body<'tree>(
    body: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    cursor.reset(body);
    if !cursor.goto_first_child() {
        return;
    }
    let start = work.len();
    loop {
        let elem = cursor.node();
        if elem.is_named() {
            push_struct_literal_elem(elem, tables, work);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    if let Some(pushed) = work.get_mut(start..) {
        pushed.reverse();
    }
}
