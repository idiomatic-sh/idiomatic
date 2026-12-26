//! Lazy scope-aware Go `SyntaxProperty::QualifiedName` resolution pass.

use super::super::constants::{
    BLANK_IDENT, FIELD_ALIAS, FIELD_BODY, FIELD_FIELD, FIELD_LEFT, FIELD_NAME, FIELD_OPERAND,
    FIELD_PACKAGE, FIELD_PARAMETERS, FIELD_PATH, FIELD_RECEIVER, FIELD_RESULT, FIELD_RIGHT,
    FIELD_TYPE, FIELD_TYPE_PARAMETERS, FIELD_VALUE, OP_DEFINE,
};
use super::super::schemas;
use super::super::types::{
    GoGrammarTables, IdentName, IdentSlice, ImportPath, MappedNode, QualifiedTable, QualifiedText,
    SourceText, SpanKey,
};
use super::literals;
use crate::domain::nodes::types::Node;
use ryo_language::{Flag, Offset};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node as TsNode;

/// Lexical scope walker resolving import-qualified Go `selector_expression` and `qualified_type` nodes.
struct QualifiedWalker<'a> {
    /// Borrowed Go source text.
    source: SourceText<'a>,
    /// BOM byte offset shift.
    bom: Offset,
    /// Precomputed grammar lookup tables.
    tables: &'a GoGrammarTables,
    /// File-level imported package local name -> canonical import path.
    imports: HashMap<IdentName, ImportPath>,
    /// Lexical shadowing stack of locally declared names (excluding file imports).
    scopes: Vec<HashSet<IdentName>>,
    /// Output table mapping node span -> resolved qualified name.
    out: HashMap<SpanKey, QualifiedText>,
}

/// Outcome of resolving a Go package identifier in the active lexical scope.
enum ResolvedPackage<'a> {
    /// Unshadowed imported package path.
    Found(IdentSlice<'a>),
    /// Shadowed by a local binding or not an imported package.
    Absent,
}

/// Collect import-resolved Go qualified names for `selector_expression` and `qualified_type` nodes.
pub(in super::super) fn collect_qualified_names(
    root: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    tables: &GoGrammarTables,
) -> QualifiedTable {
    let mut imports = HashMap::new();
    let mut file_decls = HashSet::new();
    collect_file_imports_and_decls(root, source, tables, &mut imports, &mut file_decls);
    if imports.is_empty() {
        return QualifiedTable::default();
    }
    let mut walker = QualifiedWalker {
        source,
        bom,
        tables,
        imports,
        scopes: vec![file_decls],
        out: HashMap::new(),
    };
    walker.visit_children(root);
    QualifiedTable { by_span: walker.out }
}

/// Resolve the concrete `Node` kind of `node`.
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

/// Derive the default local package identifier from a Go import path (e.g. `github.com/pkg/errors` -> `errors`).
fn default_import_name(import_path: IdentSlice<'_>) -> IdentSlice<'_> {
    let trimmed = import_path.0.trim_end_matches('/');
    let last = trimmed.rsplit('/').next().unwrap_or(trimmed);
    // Strip Go semantic import major-version suffix (`/v2`, `/v3`, ...).
    if is_major_version_segment(IdentSlice(last)) == Flag::Raised {
        let prefix = trimmed.rsplit_once('/').map_or(trimmed, |(head, _)| head);
        IdentSlice(prefix.rsplit('/').next().unwrap_or(prefix))
    } else {
        IdentSlice(last)
    }
}

/// Whether `segment` is a Go module major-version path suffix (`v2`, `v3`, ...).
fn is_major_version_segment(segment: IdentSlice<'_>) -> Flag {
    let Some(digits) = segment.0.strip_prefix('v') else {
        return Flag::Lowered;
    };
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Scan top-level imports and package-scope declarations once before walking function bodies.
fn collect_file_imports_and_decls(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    imports: &mut HashMap<IdentName, ImportPath>,
    file_decls: &mut HashSet<IdentName>,
) {
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        let MappedNode::Known(kind) = kind_of(child, tables) else {
            continue;
        };
        if kind == Node::ImportDeclaration {
            collect_import_decl(child, source, tables, imports);
        } else if kind == Node::FunctionDeclaration {
            if let Some(name) = child.child_by_field_name(FIELD_NAME) {
                file_decls.extend([IdentName(Box::from(text_of(name, source).0))]);
            }
        } else if matches!(kind, Node::VarDeclaration | Node::ConstDeclaration) {
            collect_value_spec_names(child, source, tables, file_decls);
        } else if kind == Node::TypeDeclaration {
            collect_type_decl_names(child, source, tables, file_decls);
        } else {
            // Other top-level items do not introduce package-level bindings.
        }
    }
}

/// Extract all named/default imports from an `import_declaration`.
fn collect_import_decl(
    decl: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    imports: &mut HashMap<IdentName, ImportPath>,
) {
    let mut cursor = decl.walk();
    for child in decl.named_children(&mut cursor) {
        let MappedNode::Known(kind) = kind_of(child, tables) else {
            continue;
        };
        if kind == Node::ImportSpec {
            record_import_spec(child, source, tables, imports);
        } else if kind == Node::ImportSpecList {
            let mut list_cursor = child.walk();
            for spec in child.named_children(&mut list_cursor) {
                if kind_of(spec, tables) == MappedNode::Known(Node::ImportSpec) {
                    record_import_spec(spec, source, tables, imports);
                }
            }
        } else {
            // Comments or other non-spec children.
        }
    }
}

/// Record one `import_spec` into `imports` unless it is a blank (`_`) or dot (`.`) import.
fn record_import_spec(
    spec: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    imports: &mut HashMap<IdentName, ImportPath>,
) {
    let Some(path_node) = spec.child_by_field_name(FIELD_PATH) else {
        return;
    };
    let MappedNode::Known(path_kind) = kind_of(path_node, tables) else {
        return;
    };
    let Ok(path_str) = literals::decode_go_string(path_kind, text_of(path_node, source)) else {
        return;
    };
    let local_name = if let Some(name_node) = spec.child_by_field_name(FIELD_NAME) {
        let MappedNode::Known(name_kind) = kind_of(name_node, tables) else {
            return;
        };
        if matches!(name_kind, Node::BlankIdentifier | Node::Dot) {
            return;
        }
        text_of(name_node, source)
    } else {
        default_import_name(IdentSlice(path_str.0.as_str()))
    };
    if !local_name.0.is_empty() && local_name.0 != BLANK_IDENT {
        drop(imports.insert(
            IdentName(Box::from(local_name.0)),
            ImportPath(path_str.0.into_boxed_str()),
        ));
    }
}

/// Collect declared names from `var_declaration` / `const_declaration` specs.
fn collect_value_spec_names(
    decl: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    target: &mut HashSet<IdentName>,
) {
    let mut stack = vec![decl];
    while let Some(curr) = stack.pop() {
        let MappedNode::Known(kind) = kind_of(curr, tables) else {
            continue;
        };
        if matches!(kind, Node::VarSpec | Node::ConstSpec) {
            let mut spec_cursor = curr.walk();
            for field in curr.children_by_field_name(FIELD_NAME, &mut spec_cursor) {
                let name = text_of(field, source);
                if name.0 != BLANK_IDENT {
                    target.extend([IdentName(Box::from(name.0))]);
                }
            }
            continue;
        }
        if matches!(
            kind,
            Node::VarDeclaration | Node::VarSpecList | Node::ConstDeclaration
        ) {
            let mut cursor = curr.walk();
            for child in curr.named_children(&mut cursor) {
                stack.push(child);
            }
        }
    }
}

/// Collect declared type names from a `type_declaration`.
fn collect_type_decl_names(
    decl: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GoGrammarTables,
    target: &mut HashSet<IdentName>,
) {
    let mut cursor = decl.walk();
    for child in decl.named_children(&mut cursor) {
        if matches!(
            kind_of(child, tables),
            MappedNode::Known(Node::TypeSpec | Node::TypeAlias)
        ) && let Some(name) = child.child_by_field_name(FIELD_NAME)
        {
            let ident = text_of(name, source);
            if ident.0 != BLANK_IDENT {
                target.extend([IdentName(Box::from(ident.0))]);
            }
        }
    }
}

impl QualifiedWalker<'_> {
    /// Resolve `ident` to an unshadowed imported package path.
    fn resolve_package(&self, ident: IdentSlice<'_>) -> ResolvedPackage<'_> {
        let key = IdentName(Box::from(ident.0));
        for scope in self.scopes.iter().rev() {
            if scope.contains(&key) {
                return ResolvedPackage::Absent;
            }
        }
        self.imports
            .get(&key)
            .map_or(ResolvedPackage::Absent, |path| {
                ResolvedPackage::Found(IdentSlice(path.0.as_ref()))
            })
    }

    /// Record a locally declared binding in the innermost lexical scope.
    fn bind_local(&mut self, ident: IdentSlice<'_>) {
        if ident.0 != BLANK_IDENT
            && !ident.0.is_empty()
            && let Some(scope) = self.scopes.last_mut()
        {
            scope.extend([IdentName(Box::from(ident.0))]);
        }
    }

    /// Visit all named children of `node` in source order.
    fn visit_children(&mut self, node: TsNode<'_>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
    }

    /// Visit parameter and result declarations inside a function signature, resolving types first.
    fn visit_param_list(&mut self, list: TsNode<'_>) {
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
                    self.bind_local(text_of(name, self.source));
                }
            }
        }
    }

    /// Record a qualified `<pkg_path>.<member>` entry for `node`.
    fn format_qualified(pkg_path: IdentSlice<'_>, member: IdentSlice<'_>) -> QualifiedText {
        let mut full = String::with_capacity(pkg_path.0.len() + 1 + member.0.len());
        full.push_str(pkg_path.0);
        full.push('.');
        full.push_str(member.0);
        QualifiedText(full.into_boxed_str())
    }

    /// Visit a function, method, or closure inside its own shadowing scope.
    fn visit_callable(&mut self, node: TsNode<'_>) {
        self.scopes.push(HashSet::new());
        if let Some(recv) = node.child_by_field_name(FIELD_RECEIVER) {
            self.visit_param_list(recv);
        }
        if let Some(tparams) = node.child_by_field_name(FIELD_TYPE_PARAMETERS) {
            self.visit_children(tparams);
        }
        if let Some(params) = node.child_by_field_name(FIELD_PARAMETERS) {
            self.visit_param_list(params);
        }
        if let Some(result) = node.child_by_field_name(FIELD_RESULT) {
            if kind_of(result, self.tables) == MappedNode::Known(Node::ParameterList) {
                self.visit_param_list(result);
            } else {
                self.visit(result);
            }
        }
        if let Some(body) = node.child_by_field_name(FIELD_BODY) {
            self.visit(body);
        }
        drop(self.scopes.pop());
    }

    /// Bind identifier targets on the left side of `:=`, `range`, or `receive` statements.
    fn bind_lhs_identifiers(&mut self, lhs: TsNode<'_>) {
        let mut cursor = lhs.walk();
        for item in lhs.named_children(&mut cursor) {
            if kind_of(item, self.tables) == MappedNode::Known(Node::Identifier) {
                self.bind_local(text_of(item, self.source));
            }
        }
    }

    /// Visit a declaration or binding-introducing statement.
    fn visit_binding_stmt(&mut self, node: TsNode<'_>, kind: Node) {
        if kind == Node::ShortVarDeclaration {
            if let Some(rhs) = node.child_by_field_name(FIELD_RIGHT) {
                self.visit(rhs);
            }
            if let Some(lhs) = node.child_by_field_name(FIELD_LEFT) {
                self.bind_lhs_identifiers(lhs);
            }
        } else if matches!(kind, Node::RangeClause | Node::ReceiveStatement) {
            if let Some(rhs) = node.child_by_field_name(FIELD_RIGHT) {
                self.visit(rhs);
            }
            if let Some(lhs) = node.child_by_field_name(FIELD_LEFT) {
                if has_define_token(node) == Flag::Raised {
                    self.bind_lhs_identifiers(lhs);
                } else {
                    self.visit(lhs);
                }
            }
        } else if matches!(kind, Node::VarSpec | Node::ConstSpec) {
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
            if let Some(val) = node.child_by_field_name(FIELD_VALUE) {
                self.visit(val);
            }
            let mut cursor = node.walk();
            for name in node.children_by_field_name(FIELD_NAME, &mut cursor) {
                self.bind_local(text_of(name, self.source));
            }
        } else if matches!(kind, Node::TypeSpec | Node::TypeAlias) {
            if let Some(ty) = node.child_by_field_name(FIELD_TYPE) {
                self.visit(ty);
            }
            if let Some(name) = node.child_by_field_name(FIELD_NAME) {
                self.bind_local(text_of(name, self.source));
            }
        } else {
            self.visit_children(node);
        }
    }

    /// Visit one Go AST node while maintaining lexical shadowing scopes.
    fn visit(&mut self, node: TsNode<'_>) {
        let MappedNode::Known(kind) = kind_of(node, self.tables) else {
            return;
        };
        if kind == Node::SelectorExpression {
            if let Some(operand) = node.child_by_field_name(FIELD_OPERAND)
                && let Some(field) = node.child_by_field_name(FIELD_FIELD)
                && kind_of(operand, self.tables) == MappedNode::Known(Node::Identifier)
                && let ResolvedPackage::Found(pkg_path) =
                    self.resolve_package(text_of(operand, self.source))
            {
                let qualified = Self::format_qualified(pkg_path, text_of(field, self.source));
                let span = SpanKey::from(schemas::node_span(node, self.bom));
                self.out.extend([(span, qualified)]);
            }
            self.visit_children(node);
        } else if kind == Node::QualifiedType {
            if let Some(pkg) = node.child_by_field_name(FIELD_PACKAGE)
                && let Some(name) = node.child_by_field_name(FIELD_NAME)
                && let ResolvedPackage::Found(pkg_path) =
                    self.resolve_package(text_of(pkg, self.source))
            {
                let qualified = Self::format_qualified(pkg_path, text_of(name, self.source));
                let span = SpanKey::from(schemas::node_span(node, self.bom));
                self.out.extend([(span, qualified)]);
            }
        } else if matches!(
            kind,
            Node::FunctionDeclaration | Node::MethodDeclaration | Node::FuncLiteral
        ) {
            self.visit_callable(node);
        } else if matches!(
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
            self.scopes.push(HashSet::new());
            if kind == Node::TypeSwitchStatement
                && let Some(alias) = node.child_by_field_name(FIELD_ALIAS)
            {
                self.bind_local(text_of(alias, self.source));
            }
            self.visit_children(node);
            drop(self.scopes.pop());
        } else if kind == Node::ImportDeclaration {
            // Imports were collected upfront.
        } else {
            self.visit_binding_stmt(node, kind);
        }
    }
}

/// Whether `range_clause` or `receive_statement` uses `:=` rather than `=`.
fn has_define_token(node: TsNode<'_>) -> Flag {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if !child.is_named() && child.kind() == OP_DEFINE {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
