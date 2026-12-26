//! Canonical structural expression and pattern key (`SyntaxProperty::ExpressionKey`) for Elixir.

use super::super::schemas;
use super::super::types::{ExFactMiss, ExGrammarTables, ExKeyBuffer, ExSourceText};
use crate::domain::labels::types::Field;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use tree_sitter::Node as TsNode;

/// Count of concrete AST children inside a parenthesized `block` wrapper.
enum SingleChild<'ast> {
    /// Zero concrete AST children.
    Empty,
    /// Exactly one concrete AST child.
    One(TsNode<'ast>),
    /// Two or more concrete AST children.
    Many,
}

/// Append formatted text into `out` (infallible on `String`).
fn append_fmt(out: &mut ExKeyBuffer, args: Arguments<'_>) {
    if let Err(err) = out.0.write_fmt(args) {
        debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
    }
}

/// Unwrap redundant parenthesized single-expression `block` wrappers `(expr)`.
fn strip_parens<'ast>(mut node: TsNode<'ast>, tables: &ExGrammarTables) -> TsNode<'ast> {
    while node.kind() == "block" {
        let mut found = SingleChild::Empty;
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if tables.is_ast(child.kind_id()) == Flag::Raised {
                    found = match found {
                        SingleChild::Empty => SingleChild::One(child),
                        SingleChild::One(_) | SingleChild::Many => SingleChild::Many,
                    };
                    if matches!(found, SingleChild::Many) {
                        break;
                    }
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if let SingleChild::One(inner) = found
            && inner.kind() != "stab_clause"
        {
            node = inner;
        } else {
            break;
        }
    }
    node
}

/// Write a canonical structural representation of `node`, ignoring comments, spacing, and outer parens.
fn write_canonical(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    out: &mut ExKeyBuffer,
) {
    let stripped = strip_parens(node, tables);
    let kind_id = stripped.kind_id();
    if tables.is_leaf(kind_id) == Flag::Raised {
        let text = schemas::node_text(stripped, source);
        append_fmt(
            out,
            format_args!("L({}:{}:{text})", stripped.kind(), text.len()),
        );
        return;
    }
    out.0.push_str("N(");
    out.0.push_str(stripped.kind());
    if matches!(stripped.kind(), "binary_operator" | "unary_operator") {
        let op_id = tables.ts_field_id_for(Field::Operator);
        if let Some(op_node) = stripped.child_by_field_id(op_id) {
            let op_text = schemas::node_text(op_node, source);
            append_fmt(out, format_args!(",op={}:{op_text}", op_text.len()));
        }
    }
    let mut cursor = stripped.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_kind_id = child.kind_id();
            if tables.is_ast(child_kind_id) == Flag::Raised {
                out.0.push(',');
                if let Some(field_name) = cursor.field_name() {
                    out.0.push_str(field_name);
                    out.0.push('=');
                }
                write_canonical(child, source, tables, out);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    out.0.push(')');
}

/// Compute `SyntaxProperty::ExpressionKey` for any Elixir AST node.
pub(super) fn expression_key(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    if tables.is_ast(node.kind_id()) == Flag::Lowered {
        return Err(ExFactMiss::Inapplicable);
    }
    let mut buf = ExKeyBuffer::default();
    write_canonical(node, source, tables, &mut buf);
    Ok(SyntaxValue::Text(buf.0.into()))
}
