//! Canonical structural expression and command key (`SyntaxProperty::ExpressionKey`) for Bash.

use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, KeyBuffer, SourceText};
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

/// Unwrap redundant parenthesized expression wrappers around a single inner AST child.
fn strip_parens(mut node: TsNode<'_>) -> TsNode<'_> {
    while node.kind() == "parenthesized_expression" && node.named_child_count() == 1_usize {
        if let Some(inner) = node.named_child(0_u32) {
            node = inner;
        } else {
            break;
        }
    }
    node
}

/// One pending work item for iterative canonical Bash key serialization.
enum CanonicalStep<'a> {
    /// Serialize an AST node.
    Node(TsNode<'a>),
    /// Emit a named field prefix before the next AST child.
    AstChildPrefix {
        /// Optional grammar field name, empty when unnamed.
        field_name: &'static str,
    },
    /// Emit a non-trivia leaf token child.
    Token(TsNode<'a>),
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Push serialization steps for every child of `stripped` onto `stack` in reverse order.
fn push_node_children<'a>(
    stripped: TsNode<'a>,
    tables: &GrammarTables,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut children = Vec::new();
    let mut cursor = stripped.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            let child_kind_id = child.kind_id();
            if schemas::is_ast(tables, child_kind_id) == Flag::Raised {
                children.push((child, cursor.field_name().unwrap_or("")));
            } else if schemas::is_trivia(tables, child_kind_id) == Flag::Lowered {
                children.push((child, ""));
            } else {
                // Skip comments and trivia.
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    stack.push(CanonicalStep::CloseParen);
    for (child, field_name) in children.into_iter().rev() {
        if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
            stack.push(CanonicalStep::Node(child));
            stack.push(CanonicalStep::AstChildPrefix { field_name });
        } else {
            stack.push(CanonicalStep::Token(child));
        }
    }
}

/// Write a canonical structural representation of `root`, ignoring comments and whitespace.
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
            CanonicalStep::Token(child) => {
                let text = schemas::node_text(child, source);
                append_fmt(out, format_args!(",T({}:{text})", text.len()));
            }
            CanonicalStep::Node(node) => {
                let stripped = strip_parens(node);
                let kind_id = stripped.kind_id();
                if schemas::is_leaf(tables, kind_id) == Flag::Raised
                    || stripped.child_count() == 0_usize
                {
                    let text = schemas::node_text(stripped, source);
                    append_fmt(
                        out,
                        format_args!("L({}:{}:{text})", stripped.kind(), text.len()),
                    );
                    continue;
                }
                out.0.push_str("N(");
                out.0.push_str(stripped.kind());
                push_node_children(stripped, tables, &mut stack);
            }
        }
    }
}

/// Compute `SyntaxProperty::ExpressionKey` for any Bash AST node.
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
