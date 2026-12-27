//! Canonical structural expression and pattern key (`SyntaxProperty::ExpressionKey`) for Haskell.

use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, KeyBuffer, SourceText};
use crate::domain::labels::types::Field;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use tree_sitter::Node as TsNode;

/// Append formatted text into `out` (infallible on `String`).
fn append_fmt(out: &mut KeyBuffer, args: Arguments<'_>) {
    if let Err(err) = out.0.write_fmt(args) {
        debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
    }
}

/// Unwrap redundant parenthesized wrappers (`parens` holding a single expression/pattern).
fn strip_parens<'ast>(mut node: TsNode<'ast>, tables: &GrammarTables) -> TsNode<'ast> {
    let expr_id = schemas::ts_field_id_for(tables, Field::Expression);
    let pat_id = schemas::ts_field_id_for(tables, Field::Pattern);
    while node.kind() == "parens" {
        if let Some(inner) = node.child_by_field_id(expr_id) {
            node = inner;
        } else if let Some(inner) = node.child_by_field_id(pat_id) {
            node = inner;
        } else {
            break;
        }
    }
    node
}

/// One pending work item for iterative canonical Haskell key serialization.
enum CanonicalStep<'a> {
    /// Serialize an AST node.
    Node(TsNode<'a>),
    /// Emit a comma and optional field-name prefix before an AST child.
    AstChildPrefix {
        /// Optional grammar field name, empty when unnamed.
        field_name: &'static str,
    },
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Push serialization steps for AST children of `stripped` onto `stack` in reverse order.
fn push_ast_child_steps<'a>(
    stripped: TsNode<'a>,
    tables: &GrammarTables,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut children = Vec::new();
    let mut cursor = stripped.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
                children.push((child, cursor.field_name().unwrap_or("")));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    stack.push(CanonicalStep::CloseParen);
    for (child, field_name) in children.into_iter().rev() {
        stack.push(CanonicalStep::Node(child));
        stack.push(CanonicalStep::AstChildPrefix { field_name });
    }
}

/// Write a canonical structural representation of `root`, ignoring comments, spacing, and outer parens.
fn write_canonical(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    out: &mut KeyBuffer,
) {
    let mut stack = vec![CanonicalStep::Node(root)];
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::CloseParen => out.0.push(')'),
            CanonicalStep::AstChildPrefix { field_name } => {
                out.0.push(',');
                if !field_name.is_empty() {
                    out.0.push_str(field_name);
                    out.0.push('=');
                }
            }
            CanonicalStep::Node(node) => {
                let stripped = strip_parens(node, tables);
                let kind_id = stripped.kind_id();
                if schemas::is_leaf(tables, kind_id) == Flag::Raised {
                    let text = schemas::node_text(stripped, source);
                    append_fmt(
                        out,
                        format_args!("L({}:{}:{text})", stripped.kind(), text.len()),
                    );
                    continue;
                }
                out.0.push_str("N(");
                out.0.push_str(stripped.kind());
                push_ast_child_steps(stripped, tables, &mut stack);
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
    let mut buf = KeyBuffer(String::new());
    write_canonical(node, source, tables, &mut buf);
    Ok(SyntaxValue::Text(buf.0.into()))
}
