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

/// Write a canonical structural representation of `node`, ignoring comments, spacing, and outer parens.
fn write_canonical(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    out: &mut KeyBuffer,
) {
    let stripped = strip_parens(node, tables);
    let kind_id = stripped.kind_id();
    if schemas::is_leaf(tables, kind_id) == Flag::Raised {
        let text = schemas::node_text(stripped, source);
        append_fmt(
            out,
            format_args!("L({}:{}:{text})", stripped.kind(), text.len()),
        );
        return;
    }
    out.0.push_str("N(");
    out.0.push_str(stripped.kind());
    let mut cursor = stripped.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_kind_id = child.kind_id();
            if schemas::is_ast(tables, child_kind_id) == Flag::Raised {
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

/// Compute `SyntaxProperty::ExpressionKey` for any Haskell AST node.
pub(super) fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    if schemas::is_ast(tables, node.kind_id()) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    let mut buf = KeyBuffer::default();
    write_canonical(node, source, tables, &mut buf);
    Ok(SyntaxValue::Text(buf.0.into()))
}
