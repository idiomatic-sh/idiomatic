//! Canonical structural expression and pattern key (`SyntaxProperty::ExpressionKey`) for Haskell.

use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, KeyBuffer, SourceText};
use crate::domain::labels::types::Field;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use tree_sitter::Node as TsNode;

/// One pending work item for iterative canonical Haskell key serialization.
enum CanonicalStep<'a> {
    /// Serialize an AST node (unwrapping redundant `parens` wrappers iteratively).
    Node(TsNode<'a>),
    /// Emit a comma and optional field-name prefix before an AST child.
    AstChildPrefix {
        /// Optional grammar field name, empty when unnamed.
        field_name: &'static str,
    },
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Iterative serializer writing a canonical structural key for a Haskell AST subtree.
struct CanonicalWriter<'ast, 't> {
    /// Source text for leaf node slices.
    source: SourceText<'ast>,
    /// Precomputed grammar tables.
    tables: &'t GrammarTables,
    /// `tree-sitter` field id for `expression`.
    expr_id: u16,
    /// `tree-sitter` field id for `pattern`.
    pat_id: u16,
    /// Destination key buffer.
    out: KeyBuffer,
    /// Explicit serialization worklist.
    stack: Vec<CanonicalStep<'ast>>,
}

impl<'ast> CanonicalWriter<'ast, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Push serialization steps for AST children of `node` onto `self.stack` in source pop order.
    fn push_ast_child_steps(&mut self, node: TsNode<'ast>) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            for _ in 0_usize..node.child_count() {
                let child = cursor.node();
                if schemas::is_ast(self.tables, child.kind_id()) == Flag::Raised {
                    let field_name = cursor.field_name().unwrap_or("");
                    self.stack
                        .push(CanonicalStep::AstChildPrefix { field_name });
                    self.stack.push(CanonicalStep::Node(child));
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Drain `self.stack` into `self.out`, ignoring comments, spacing, and outer `parens`.
    fn write_all(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.0.push(')'),
                CanonicalStep::AstChildPrefix { field_name } => {
                    self.out.0.push(',');
                    if !field_name.is_empty() {
                        self.out.0.push_str(field_name);
                        self.out.0.push('=');
                    }
                }
                CanonicalStep::Node(node) => {
                    if node.kind() == "parens"
                        && let Some(inner) = node
                            .child_by_field_id(self.expr_id)
                            .or_else(|| node.child_by_field_id(self.pat_id))
                    {
                        self.stack.push(CanonicalStep::Node(inner));
                        continue;
                    }
                    let kind_id = node.kind_id();
                    if schemas::is_leaf(self.tables, kind_id) == Flag::Raised {
                        let text = schemas::node_text(node, self.source);
                        self.append_fmt(format_args!("L({}:{}:{text})", node.kind(), text.len()));
                        continue;
                    }
                    self.out.0.push_str("N(");
                    self.out.0.push_str(node.kind());
                    self.push_ast_child_steps(node);
                }
            }
        }
    }
}

/// Compute `SyntaxProperty::ExpressionKey` for any Haskell AST node.
pub(super) fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    if schemas::is_ast(tables, node.kind_id()) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    let mut writer = CanonicalWriter {
        source,
        tables,
        expr_id: schemas::ts_field_id_for(tables, Field::Expression),
        pat_id: schemas::ts_field_id_for(tables, Field::Pattern),
        out: KeyBuffer(String::with_capacity(64_usize)),
        stack: Vec::with_capacity(32_usize),
    };
    writer.stack.push(CanonicalStep::Node(node));
    writer.write_all();
    Ok(SyntaxValue::Text(writer.out.0.into()))
}
