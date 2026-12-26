//! Lazy pure Go lexical scope and binding resolution pass backed by `LexicalScopeServicePort`.

use super::super::constants::{
    BLANK_IDENT, FIELD_ALIAS, FIELD_BODY, FIELD_KEY, FIELD_LEFT, FIELD_NAME, FIELD_OPERAND,
    FIELD_OPERATOR, FIELD_PACKAGE, FIELD_PARAMETERS, FIELD_PATH, FIELD_RECEIVER, FIELD_RESULT,
    FIELD_RIGHT, FIELD_TYPE, FIELD_TYPE_PARAMETERS, FIELD_VALUE, OP_ASSIGN, OP_DEFINE,
    UNIVERSE_PREDECLARED,
};
use super::super::schemas;
use super::super::types::{
    GoBindingKind, GoBindingPlan, GoGrammarTables, GoNode, IdentSlice, MappedNode, ScopeEvent,
    SourceText,
};
use super::literals;
use crate::domain::nodes::types::Node;
use core::num::NonZeroUsize;
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use tree_sitter::Node as TsNode;

/// Pure Go lexical scope and binding walker emitting a replayable `GoBindingPlan`.
struct BindingWalker<'ast> {
    /// Borrowed Go source text.
    source: SourceText<'ast>,
    /// BOM byte offset shift.
    bom: Offset,
    /// Precomputed grammar lookup tables.
    tables: &'ast GoGrammarTables,
    /// Stack of names declared in each active lexical scope (bottom is package scope).
    scope_names: Vec<HashSet<Cow<'ast, str>>>,
    /// Ordered lexical scope events to replay into `LexicalScopeServicePort`.
    events: Vec<ScopeEvent<'ast>>,
    /// O(1) declaration anchor span -> canonical `GoNode` table.
    anchors: HashMap<ByteSpan, GoNode<'ast>>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: HashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: u32,
}

/// Collect pure Go lexical scope events and O(1) declaration anchors lazily.
pub(in super::super) fn collect_binding_plan<'ast>(
    root: TsNode<'ast>,
    source: SourceText<'ast>,
    bom: Offset,
    tables: &'ast GoGrammarTables,
) -> GoBindingPlan<'ast> {
    let mut scope_spans = HashSet::new();
    scope_spans.extend([schemas::node_span(root, bom)]);
    let mut walker = BindingWalker {
        source,
        bom,
        tables,
        scope_names: vec![HashSet::new()],
        events: Vec::new(),
        anchors: HashMap::new(),
        scope_spans,
        synth_scope: 0_u32,
    };
    walker.hoist_file_declarations(root);
    walker.visit_children(root);
    GoBindingPlan {
        events: walker.events,
        anchors: walker.anchors,
    }
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors<'tree>(
    target: TsNode<'tree>,
    tables: &GoGrammarTables,
    ancestors: &mut Vec<GoNode<'tree>>,
) {
    let start = ancestors.len();
    let comment_id = tables.comment_kind_id.0;
    let mut cursor = target.parent();
    while let Some(parent) = cursor {
        if parent.is_named() && parent.kind_id() != comment_id {
            ancestors.push(GoNode {
                inner: parent,
                field: resolve_field_code(parent, tables),
            });
        }
        cursor = parent.parent();
    }
    if let Some(pushed) = ancestors.get_mut(start..) {
        pushed.reverse();
    }
}

/// Resolve the incoming grammar `FieldCode` of `ts_node` relative to its parent.
fn resolve_field_code(ts_node: TsNode<'_>, tables: &GoGrammarTables) -> FieldCode {
    let Some(parent) = ts_node.parent() else {
        return FieldCode::NO_FIELD;
    };
    let mut cursor = parent.walk();
    if cursor
        .goto_first_child_for_byte(ts_node.start_byte())
        .is_some()
    {
        loop {
            let child = cursor.node();
            if child.id() == ts_node.id() {
                return cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
                    tables
                        .field_by_ts_id
                        .get(NonZeroUsize::from(fid).get())
                        .copied()
                        .unwrap_or(FieldCode::NO_FIELD)
                });
            }
            if child.start_byte() > ts_node.start_byte() || !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    FieldCode::NO_FIELD
}

/// Resolve concrete `Node` kind in O(1).
#[inline]
fn kind_of(node: TsNode<'_>, tables: &GoGrammarTables) -> MappedNode {
    match tables.node_by_id.get(usize::from(node.kind_id())) {
        Some(&mapped) => mapped,
        None => MappedNode::NotNode,
    }
}

/// Borrow source text for `node`.
#[inline]
fn text_of<'a>(node: TsNode<'_>, source: SourceText<'a>) -> IdentSlice<'a> {
    IdentSlice(
        source
            .0
            .get(node.start_byte()..node.end_byte())
            .unwrap_or_default(),
    )
}

/// Classify whether `name` is a Go universe-block predeclared identifier.
fn builtin_status(name: IdentSlice<'_>) -> BuiltinStatus {
    if UNIVERSE_PREDECLARED.binary_search(&name.0).is_ok() {
        BuiltinStatus::Builtin
    } else {
        BuiltinStatus::User
    }
}

/// Whether a composite literal type is syntactically known to be a map, slice, or array.
fn composite_has_expr_keys(lit: TsNode<'_>, tables: &GoGrammarTables) -> Flag {
    let Some(ty) = lit.child_by_field_name(FIELD_TYPE) else {
        return Flag::Raised;
    };
    let MappedNode::Known(kind) = kind_of(ty, tables) else {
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

impl<'tree> BindingWalker<'tree> {
    /// Enter a child lexical scope for `node`.
    fn enter_scope(&mut self, node: TsNode<'tree>) {
        let raw_span = schemas::node_span(node, self.bom);
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = self.synth_scope.saturating_add(1_u32);
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope)),
                end: Offset::from(u32::MAX),
            }
        };
        self.scope_names.push(HashSet::new());
        self.events.push(ScopeEvent::PushScope(scope_span));
    }

    /// Exit the active child lexical scope.
    fn exit_scope(&mut self) {
        let popped = self.scope_names.pop();
        debug_assert!(popped.is_some(), "matching lexical scope frame");
        self.events.push(ScopeEvent::PopScope);
    }

    /// Whether the walker is currently inside a nested scope below the file package scope.
    #[inline]
    fn in_nested_scope(&self) -> Flag {
        if self.scope_names.len() > 1 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Record `node`'s owning scope when no same-span child or existing scope owns that span.
    fn record_scope(&mut self, node: TsNode<'tree>) {
        if has_same_span_child(node) == Flag::Raised {
            return;
        }
        let span = schemas::node_span(node, self.bom);
        if !self.scope_spans.contains(&span) {
            self.events.push(ScopeEvent::RecordNodeScope(span));
        }
    }

    /// Declare a symbol in the active lexical scope and register its O(1) declaration anchor.
    fn declare(
        &mut self,
        ident: TsNode<'tree>,
        anchor: TsNode<'tree>,
        name: IdentSlice<'tree>,
        kind: GoBindingKind,
    ) {
        self.declare_name(ident, anchor, Cow::Borrowed(name.0), kind);
    }

    /// Declare a borrowed or owned symbol name in the active lexical scope.
    fn declare_name(
        &mut self,
        ident: TsNode<'tree>,
        anchor: TsNode<'tree>,
        name: Cow<'tree, str>,
        kind: GoBindingKind,
    ) {
        if name.is_empty() || name.as_ref() == BLANK_IDENT {
            return;
        }
        let decl_span = schemas::node_span(ident, self.bom);
        let node_span = schemas::node_span(anchor, self.bom);
        let is_primary = self
            .scope_names
            .last_mut()
            .is_some_and(|frame| frame.insert(name.clone()));
        self.events.push(ScopeEvent::Declare {
            name,
            kind,
            decl_span,
            node_span,
        });
        if is_primary {
            self.anchors.extend([(
                node_span,
                GoNode {
                    inner: anchor,
                    field: resolve_field_code(anchor, self.tables),
                },
            )]);
        }
    }

    /// Record a reference occurrence (`Read`, `Write`, `ReadWrite`, or `Type`) on `node`.
    fn record_use(&mut self, node: TsNode<'tree>, access: BindingAccess) {
        let name = text_of(node, self.source);
        if name.0.is_empty() || name.0 == BLANK_IDENT {
            return;
        }
        self.events.push(ScopeEvent::RecordRef {
            name,
            span: schemas::node_span(node, self.bom),
            access,
            builtin: builtin_status(name),
        });
    }

    /// Hoist top-level package declarations (Go package-block declarations are mutually visible).
    fn hoist_file_declarations(&mut self, root: TsNode<'tree>) {
        let mut cursor = root.walk();
        for child in root.named_children(&mut cursor) {
            let MappedNode::Known(kind) = kind_of(child, self.tables) else {
                continue;
            };
            if kind == Node::ImportDeclaration {
                self.hoist_import_decl(child);
            } else if kind == Node::FunctionDeclaration {
                if let Some(name) = child.child_by_field_name(FIELD_NAME) {
                    self.declare(name, child, text_of(name, self.source), GoBindingKind::Function);
                }
            } else if kind == Node::VarDeclaration {
                self.hoist_value_decl(child, GoBindingKind::Var);
            } else if kind == Node::ConstDeclaration {
                self.hoist_value_decl(child, GoBindingKind::Const);
            } else if kind == Node::TypeDeclaration {
                self.hoist_type_decl(child);
            } else {
                // Other top-level nodes do not hoist package bindings.
            }
        }
    }

    /// Hoist package imports into file scope.
    fn hoist_import_decl(&mut self, decl: TsNode<'tree>) {
        let mut cursor = decl.walk();
        for child in decl.named_children(&mut cursor) {
            let MappedNode::Known(kind) = kind_of(child, self.tables) else {
                continue;
            };
            if kind == Node::ImportSpec {
                self.hoist_import_spec(child);
            } else if kind == Node::ImportSpecList {
                let mut list_cursor = child.walk();
                for spec in child.named_children(&mut list_cursor) {
                    if kind_of(spec, self.tables) == MappedNode::Known(Node::ImportSpec) {
                        self.hoist_import_spec(spec);
                    }
                }
            } else {
                // Non-spec child.
            }
        }
    }

    /// Hoist one `import_spec` binding into file scope.
    fn hoist_import_spec(&mut self, spec: TsNode<'tree>) {
        if let Some(name_node) = spec.child_by_field_name(FIELD_NAME) {
            let MappedNode::Known(name_kind) = kind_of(name_node, self.tables) else {
                return;
            };
            if !matches!(name_kind, Node::BlankIdentifier | Node::Dot) {
                self.declare(
                    name_node,
                    spec,
                    text_of(name_node, self.source),
                    GoBindingKind::Import,
                );
            }
            return;
        }
        let Some(path_node) = spec.child_by_field_name(FIELD_PATH) else {
            return;
        };
        let MappedNode::Known(path_kind) = kind_of(path_node, self.tables) else {
            return;
        };
        if let Ok(decoded) = literals::decode_go_string(path_kind, text_of(path_node, self.source))
        {
            let trimmed = decoded.0.trim_end_matches('/');
            let last = trimmed.rsplit('/').next().unwrap_or(trimmed);
            self.declare_name(
                path_node,
                spec,
                Cow::Owned(last.to_owned()),
                GoBindingKind::Import,
            );
        }
    }

    /// Hoist top-level `var` or `const` specs.
    fn hoist_value_decl(&mut self, decl: TsNode<'tree>, kind: GoBindingKind) {
        let mut stack = vec![decl];
        while let Some(curr) = stack.pop() {
            let MappedNode::Known(node_kind) = kind_of(curr, self.tables) else {
                continue;
            };
            if matches!(node_kind, Node::VarSpec | Node::ConstSpec) {
                let mut cursor = curr.walk();
                for name in curr.children_by_field_name(FIELD_NAME, &mut cursor) {
                    self.declare(name, curr, text_of(name, self.source), kind);
                }
                continue;
            }
            if matches!(
                node_kind,
                Node::VarDeclaration | Node::VarSpecList | Node::ConstDeclaration
            ) {
                let mut cursor = curr.walk();
                for child in curr.named_children(&mut cursor) {
                    stack.push(child);
                }
            }
        }
    }

    /// Hoist top-level `type` declarations.
    fn hoist_type_decl(&mut self, decl: TsNode<'tree>) {
        let mut cursor = decl.walk();
        for child in decl.named_children(&mut cursor) {
            if matches!(
                kind_of(child, self.tables),
                MappedNode::Known(Node::TypeSpec | Node::TypeAlias)
            ) && let Some(name) = child.child_by_field_name(FIELD_NAME)
            {
                self.declare(name, child, text_of(name, self.source), GoBindingKind::Type);
            }
        }
    }

    /// Visit every named child of `node` in source order.
    fn visit_children(&mut self, node: TsNode<'tree>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
    }

    /// Declare parameter names in `list` with category `kind` and visit their types.
    fn visit_param_list(&mut self, list: TsNode<'tree>, kind: GoBindingKind) {
        let mut cursor = list.walk();
        for child in list.named_children(&mut cursor) {
            if matches!(
                kind_of(child, self.tables),
                MappedNode::Known(
                    Node::ParameterDeclaration | Node::VariadicParameterDeclaration
                )
            ) {
                if let Some(ty) = child.child_by_field_name(FIELD_TYPE) {
                    self.visit(ty);
                }
                let mut name_cursor = child.walk();
                for name in child.children_by_field_name(FIELD_NAME, &mut name_cursor) {
                    self.declare(name, child, text_of(name, self.source), kind);
                }
            }
        }
    }

    /// Declare type parameter identifiers in a generic `type_parameter_list`.
    fn visit_type_param_list(&mut self, list: TsNode<'tree>) {
        let mut cursor = list.walk();
        for child in list.named_children(&mut cursor) {
            if kind_of(child, self.tables) == MappedNode::Known(Node::TypeParameterDeclaration) {
                let mut name_cursor = child.walk();
                for name in child.children_by_field_name(FIELD_NAME, &mut name_cursor) {
                    self.declare(name, child, text_of(name, self.source), GoBindingKind::Type);
                }
                if let Some(ty) = child.child_by_field_name(FIELD_TYPE) {
                    self.visit(ty);
                }
            }
        }
    }

    /// Handle `lhs := rhs` (Go declares if not yet in innermost scope, else writes).
    fn bind_short_var_lhs(&mut self, lhs: TsNode<'tree>, anchor: TsNode<'tree>) {
        let mut cursor = lhs.walk();
        for item in lhs.named_children(&mut cursor) {
            if kind_of(item, self.tables) != MappedNode::Known(Node::Identifier) {
                self.visit(item);
                continue;
            }
            let name = text_of(item, self.source);
            if name.0 == BLANK_IDENT {
                continue;
            }
            let in_current_scope = self
                .scope_names
                .last()
                .is_some_and(|frame| frame.contains(name.0));
            if in_current_scope {
                self.record_use(item, BindingAccess::Write);
            } else {
                self.declare(item, anchor, name, GoBindingKind::Var);
            }
        }
    }

    /// Visit an assignment target expression (`x = 1`, `x += 1`, `a[i] = 1`, `s.f = 1`, `*p = 1`).
    fn visit_assign_target(&mut self, target: TsNode<'tree>, access: BindingAccess) {
        let MappedNode::Known(kind) = kind_of(target, self.tables) else {
            return;
        };
        if kind == Node::Identifier {
            self.record_use(target, access);
        } else if kind == Node::ParenthesizedExpression {
            if let Some(inner) = target.named_child(0) {
                self.visit_assign_target(inner, access);
            }
        } else {
            self.visit(target);
        }
    }

    /// Visit a function, method, or closure declaration inside its own lexical scope.
    fn visit_callable(&mut self, node: TsNode<'tree>) {
        self.enter_scope(node);
        if let Some(recv) = node.child_by_field_name(FIELD_RECEIVER) {
            self.visit_param_list(recv, GoBindingKind::Receiver);
        }
        if let Some(tparams) = node.child_by_field_name(FIELD_TYPE_PARAMETERS) {
            self.visit_type_param_list(tparams);
        }
        if let Some(params) = node.child_by_field_name(FIELD_PARAMETERS) {
            self.visit_param_list(params, GoBindingKind::Parameter);
        }
        if let Some(result) = node.child_by_field_name(FIELD_RESULT) {
            if kind_of(result, self.tables) == MappedNode::Known(Node::ParameterList) {
                self.visit_param_list(result, GoBindingKind::Result);
            } else {
                self.visit(result);
            }
        }
        if let Some(body) = node.child_by_field_name(FIELD_BODY) {
            self.visit(body);
        }
        self.exit_scope();
    }

    /// Visit an assignment statement (`=` vs compound `+=`, `-=`, etc.).
    fn visit_assignment(&mut self, node: TsNode<'tree>) {
        let access = match node.child_by_field_name(FIELD_OPERATOR) {
            Some(op_node) if text_of(op_node, self.source).0 == OP_ASSIGN => BindingAccess::Write,
            Some(_) | None => BindingAccess::ReadWrite,
        };
        if let Some(rhs) = node.child_by_field_name(FIELD_RIGHT) {
            self.visit(rhs);
        }
        if let Some(lhs) = node.child_by_field_name(FIELD_LEFT) {
            let mut cursor = lhs.walk();
            for item in lhs.named_children(&mut cursor) {
                self.visit_assign_target(item, access);
            }
        }
    }

    /// Visit local `var`, `const`, `type`, `range`, `receive`, or short-var declarations.
    fn visit_decl_or_stmt(&mut self, node: TsNode<'tree>, kind: Node) {
        if kind == Node::ShortVarDeclaration {
            if let Some(rhs) = node.child_by_field_name(FIELD_RIGHT) {
                self.visit(rhs);
            }
            if let Some(lhs) = node.child_by_field_name(FIELD_LEFT) {
                self.bind_short_var_lhs(lhs, node);
            }
        } else if matches!(kind, Node::RangeClause | Node::ReceiveStatement) {
            if let Some(rhs) = node.child_by_field_name(FIELD_RIGHT) {
                self.visit(rhs);
            }
            if let Some(lhs) = node.child_by_field_name(FIELD_LEFT) {
                if has_define_token(node) == Flag::Raised {
                    self.bind_short_var_lhs(lhs, node);
                } else {
                    let mut cursor = lhs.walk();
                    for item in lhs.named_children(&mut cursor) {
                        self.visit_assign_target(item, BindingAccess::Write);
                    }
                }
            }
        } else if kind == Node::AssignmentStatement {
            self.visit_assignment(node);
        } else if matches!(kind, Node::IncStatement | Node::DecStatement) {
            if let Some(operand) = node.named_child(0) {
                self.visit_assign_target(operand, BindingAccess::ReadWrite);
            }
        } else if matches!(kind, Node::VarSpec | Node::ConstSpec) {
            self.visit_local_value_spec(node, kind);
        } else if matches!(kind, Node::TypeSpec | Node::TypeAlias) {
            self.visit_local_type_spec(node);
        } else if kind == Node::CompositeLiteral {
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
            let expr_keys = composite_has_expr_keys(node, self.tables);
            if let Some(body) = node.child_by_field_name(FIELD_BODY) {
                self.visit_literal_value(body, expr_keys);
            }
        } else if kind == Node::FieldDeclaration {
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
        } else if !matches!(kind, Node::ImportDeclaration | Node::PackageClause) {
            self.visit_children(node);
        } else {
            // Imports and package clause carry no executable uses.
        }
    }

    /// Visit a `var_spec` or `const_spec` and declare local bindings when nested inside a scope.
    fn visit_local_value_spec(&mut self, node: TsNode<'tree>, kind: Node) {
        if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
            self.visit(ty);
        }
        if let Some(val) = node.child_by_field_name(FIELD_VALUE) {
            self.visit(val);
        }
        if self.in_nested_scope() == Flag::Raised {
            let bind_kind = if kind == Node::VarSpec {
                GoBindingKind::Var
            } else {
                GoBindingKind::Const
            };
            let mut cursor = node.walk();
            for name in node.children_by_field_name(FIELD_NAME, &mut cursor) {
                self.declare(name, node, text_of(name, self.source), bind_kind);
            }
        }
    }

    /// Visit a `type_spec` or `type_alias` and declare local type bindings when nested.
    fn visit_local_type_spec(&mut self, node: TsNode<'tree>) {
        if let Some(tparams) = node.child_by_field_name(FIELD_TYPE_PARAMETERS) {
            self.enter_scope(node);
            self.visit_type_param_list(tparams);
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
            self.exit_scope();
        } else {
            self.record_scope(node);
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
        }
        if self.in_nested_scope() == Flag::Raised
            && let Some(name) = node.child_by_field_name(FIELD_NAME)
        {
            self.declare(name, node, text_of(name, self.source), GoBindingKind::Type);
        }
    }

    /// Visit a Go AST node recursively, recording scopes and identifier occurrences.
    fn visit(&mut self, node: TsNode<'tree>) {
        let MappedNode::Known(kind) = kind_of(node, self.tables) else {
            return;
        };
        if matches!(
            kind,
            Node::FunctionDeclaration | Node::MethodDeclaration | Node::FuncLiteral
        ) {
            self.visit_callable(node);
            return;
        }
        if matches!(
            kind,
            Node::Block
                | Node::IfStatement
                | Node::ForStatement
                | Node::ExpressionSwitchStatement
                | Node::TypeSwitchStatement
                | Node::SelectStatement
                | Node::ExpressionCase
                | Node::TypeCase
                | Node::DefaultCase
                | Node::CommunicationCase
        ) {
            self.enter_scope(node);
            if kind == Node::TypeSwitchStatement
                && let Some(alias) = node.child_by_field_name(FIELD_ALIAS)
            {
                self.declare(alias, node, text_of(alias, self.source), GoBindingKind::Var);
            }
            self.visit_children(node);
            self.exit_scope();
            return;
        }
        if !matches!(kind, Node::TypeSpec | Node::TypeAlias) {
            self.record_scope(node);
        }

        if kind == Node::Identifier {
            self.record_use(node, BindingAccess::Read);
        } else if kind == Node::TypeIdentifier {
            self.record_use(node, BindingAccess::Type);
        } else if kind == Node::SelectorExpression {
            if let Some(operand) = node.child_by_field_name(FIELD_OPERAND) {
                self.visit(operand);
            }
        } else if kind == Node::QualifiedType {
            if let Some(pkg) = node.child_by_field_name(FIELD_PACKAGE) {
                self.record_use(pkg, BindingAccess::Read);
            }
        } else {
            self.visit_decl_or_stmt(node, kind);
        }
    }

    /// Visit composite literal elements, skipping struct field labels in `S{Field: val}`.
    fn visit_literal_value(&mut self, body: TsNode<'tree>, expr_keys: Flag) {
        let mut cursor = body.walk();
        for elem in body.named_children(&mut cursor) {
            if kind_of(elem, self.tables) == MappedNode::Known(Node::KeyedElement) {
                if let Some(key) = elem.child_by_field_name(FIELD_KEY) {
                    let bare_field_label = expr_keys == Flag::Lowered
                        && kind_of(key, self.tables) == MappedNode::Known(Node::LiteralElement)
                        && key.named_child(0).is_some_and(|inner| {
                            kind_of(inner, self.tables) == MappedNode::Known(Node::Identifier)
                        });
                    if !bare_field_label {
                        self.visit(key);
                    }
                }
                if let Some(val) = elem.child_by_field_name(FIELD_VALUE) {
                    self.visit(val);
                }
            } else {
                self.visit(elem);
            }
        }
    }
}

/// Whether `node` has a named child sharing its exact byte span.
fn has_same_span_child(node: TsNode<'_>) -> Flag {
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

/// Whether `range_clause` or `receive_statement` contains the `:=` token.
fn has_define_token(node: TsNode<'_>) -> Flag {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if !child.is_named() && child.kind() == OP_DEFINE {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
