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

/// Count concrete AST children of a `block` node, returning `One(child)` when exactly one exists.
fn single_ast_child<'ast>(node: TsNode<'ast>, tables: &ExGrammarTables) -> SingleChild<'ast> {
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
    found
}

/// Unwrap redundant parenthesized single-expression `block` wrappers `(expr)`.
fn strip_parens<'ast>(mut node: TsNode<'ast>, tables: &ExGrammarTables) -> TsNode<'ast> {
    while node.kind() == "block" {
        if let SingleChild::One(inner) = single_ast_child(node, tables)
            && inner.kind() != "stab_clause"
        {
            node = inner;
        } else {
            break;
        }
    }
    node
}

/// One pending work item for iterative canonical Elixir key serialization.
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
    tables: &ExGrammarTables,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut children = Vec::new();
    let mut cursor = stripped.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised {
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
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    out: &mut ExKeyBuffer,
) {
    let op_id = tables.ts_field_id_for(Field::Operator);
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
                if tables.is_leaf(kind_id) == Flag::Raised {
                    let text = schemas::node_text(stripped, source);
                    append_fmt(
                        out,
                        format_args!("L({}:{}:{text})", stripped.kind(), text.len()),
                    );
                    continue;
                }
                out.0.push_str("N(");
                out.0.push_str(stripped.kind());
                if matches!(stripped.kind(), "binary_operator" | "unary_operator")
                    && let Some(op_node) = stripped.child_by_field_id(op_id)
                {
                    let op_text = schemas::node_text(op_node, source);
                    append_fmt(out, format_args!(",op={}:{op_text}", op_text.len()));
                }
                push_ast_child_steps(stripped, tables, &mut stack);
            }
        }
    }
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
    let mut buf = ExKeyBuffer(String::new());
    write_canonical(node, source, tables, &mut buf);
    Ok(SyntaxValue::Text(buf.0.into()))
}

/// Push AST children of `node` onto `stack` for iterative purity checking.
fn push_pure_ast_children<'a>(
    node: TsNode<'a>,
    tables: &ExGrammarTables,
    stack: &mut Vec<TsNode<'a>>,
) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised {
                stack.push(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Check iteratively whether an Elixir expression subtree is syntactically side-effect-free.
fn is_pure_node(root: TsNode<'_>, source: ExSourceText<'_>, tables: &ExGrammarTables) -> Flag {
    let op_id = tables.ts_field_id_for(Field::Operator);
    let operand_id = tables.ts_field_id_for(Field::Operand);
    let left_id = tables.ts_field_id_for(Field::Left);
    let right_id = tables.ts_field_id_for(Field::Right);
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        match node.kind() {
            "integer"
            | "float"
            | "char"
            | "boolean"
            | "nil"
            | "atom"
            | "alias"
            | "identifier"
            | "keyword"
            | "quoted_content"
            | "escape_sequence"
            | "sigil_name"
            | "sigil_modifiers"
            | "operator_identifier" => {}
            "string" | "charlist" | "quoted_atom" | "quoted_keyword" | "sigil" | "list"
            | "tuple" | "map" | "map_content" | "keywords" | "pair" | "bitstring" | "struct"
            | "block" | "interpolation" => {
                push_pure_ast_children(node, tables, &mut stack);
            }
            "unary_operator" => {
                let Some(op_node) = node.child_by_field_id(op_id) else {
                    return Flag::Lowered;
                };
                if !matches!(
                    schemas::node_text(op_node, source),
                    "!" | "not" | "+" | "-" | "~~~" | "^" | "@"
                ) {
                    return Flag::Lowered;
                }
                let Some(operand) = node.child_by_field_id(operand_id) else {
                    return Flag::Lowered;
                };
                stack.push(operand);
            }
            "binary_operator" => {
                let Some(op_node) = node.child_by_field_id(op_id) else {
                    return Flag::Lowered;
                };
                if matches!(
                    schemas::node_text(op_node, source),
                    "=" | "<-" | "|>" | "when"
                ) {
                    return Flag::Lowered;
                }
                let (Some(left), Some(right)) = (
                    node.child_by_field_id(left_id),
                    node.child_by_field_id(right_id),
                ) else {
                    return Flag::Lowered;
                };
                stack.push(right);
                stack.push(left);
            }
            _ => return Flag::Lowered,
        }
    }
    Flag::Raised
}

/// Syntactic expression purity in Elixir (`1` for pure side-effect-free expressions, `0` otherwise).
pub(super) fn expression_pure(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    if tables.is_ast(node.kind_id()) == Flag::Lowered {
        return Err(ExFactMiss::Inapplicable);
    }
    let val = i64::from(is_pure_node(node, source, tables) == Flag::Raised);
    Ok(SyntaxValue::Number(val.into()))
}
