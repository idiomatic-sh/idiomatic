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

/// Count concrete AST children of a `block` node, returning `One(child)` when exactly one exists.
fn single_ast_child<'ast>(node: TsNode<'ast>, tables: &ExGrammarTables) -> SingleChild<'ast> {
    let mut found = SingleChild::Empty;
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if tables.is_ast(child.kind_id()) == Flag::Raised {
            found = match found {
                SingleChild::Empty => SingleChild::One(child),
                SingleChild::One(_) | SingleChild::Many => SingleChild::Many,
            };
            if matches!(found, SingleChild::Many) {
                break;
            }
        }
    }
    found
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

/// Iterative serializer producing canonical Elixir expression keys.
struct CanonicalKeyWriter<'ast, 'a> {
    /// Borrowed UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Precomputed grammar tables.
    tables: &'a ExGrammarTables,
    /// Output canonical key buffer.
    out: ExKeyBuffer,
    /// Explicit traversal stack.
    stack: Vec<CanonicalStep<'ast>>,
}

impl<'ast> CanonicalKeyWriter<'ast, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        let ok = self.out.0.write_fmt(args).is_ok();
        debug_assert!(ok, "String fmt::Write never fails");
    }

    /// Push serialization steps for AST children of `node` onto `self.stack` in reverse order.
    fn push_ast_child_steps(&mut self, node: TsNode<'ast>) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let mut cursor = node.walk();
        let child_count = node.child_count();
        if child_count > 0_usize && cursor.goto_first_child() {
            for idx in 0_usize..child_count {
                if idx > 0_usize && !cursor.goto_next_sibling() {
                    break;
                }
                let child = cursor.node();
                if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                    let field_name = cursor.field_name().unwrap_or("");
                    self.stack
                        .push(CanonicalStep::AstChildPrefix { field_name });
                    self.stack.push(CanonicalStep::Node(child));
                }
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Drain `self.stack`, writing a canonical structural representation ignoring comments and parens.
    fn write_canonical(&mut self) {
        let op_id = self.tables.ts_field_id_for(Field::Operator);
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
                    if node.kind() == "block"
                        && let SingleChild::One(inner) = single_ast_child(node, self.tables)
                        && inner.kind() != "stab_clause"
                    {
                        self.stack.push(CanonicalStep::Node(inner));
                        continue;
                    }
                    let kind_id = node.kind_id();
                    if self.tables.is_leaf(kind_id) == Flag::Raised {
                        let text = schemas::node_text(node, self.source);
                        self.append_fmt(format_args!("L({}:{}:{text})", node.kind(), text.len()));
                        continue;
                    }
                    self.out.0.push_str("N(");
                    self.out.0.push_str(node.kind());
                    if matches!(node.kind(), "binary_operator" | "unary_operator")
                        && let Some(op_node) = node.child_by_field_id(op_id)
                    {
                        let op_text = schemas::node_text(op_node, self.source);
                        self.append_fmt(format_args!(",op={}:{op_text}", op_text.len()));
                    }
                    self.push_ast_child_steps(node);
                }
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
    let mut writer = CanonicalKeyWriter {
        source,
        tables,
        out: ExKeyBuffer(String::new()),
        stack: vec![CanonicalStep::Node(node)],
    };
    writer.write_canonical();
    Ok(SyntaxValue::Text(writer.out.0.into()))
}

/// Iterative checker testing whether an Elixir expression subtree is syntactically side-effect-free.
struct PurityChecker<'ast, 'a> {
    /// Borrowed UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Precomputed grammar tables.
    tables: &'a ExGrammarTables,
    /// Explicit worklist stack of pending sub-expressions.
    stack: Vec<TsNode<'ast>>,
}

impl<'ast> PurityChecker<'ast, '_> {
    /// Push concrete AST children of `node` onto `self.stack`.
    fn push_ast_children(&mut self, node: TsNode<'ast>) {
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                self.stack.push(child);
            }
        }
    }

    /// Check iteratively whether all nodes on `self.stack` are syntactically side-effect-free.
    fn is_pure(&mut self) -> Flag {
        let op_id = self.tables.ts_field_id_for(Field::Operator);
        let operand_id = self.tables.ts_field_id_for(Field::Operand);
        let left_id = self.tables.ts_field_id_for(Field::Left);
        let right_id = self.tables.ts_field_id_for(Field::Right);
        while let Some(node) = self.stack.pop() {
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
                | "tuple" | "map" | "map_content" | "keywords" | "pair" | "bitstring"
                | "struct" | "block" | "interpolation" => {
                    self.push_ast_children(node);
                }
                "unary_operator" => {
                    let Some(op_node) = node.child_by_field_id(op_id) else {
                        return Flag::Lowered;
                    };
                    if !matches!(
                        schemas::node_text(op_node, self.source),
                        "!" | "not" | "+" | "-" | "~~~" | "^" | "@"
                    ) {
                        return Flag::Lowered;
                    }
                    let Some(operand) = node.child_by_field_id(operand_id) else {
                        return Flag::Lowered;
                    };
                    self.stack.push(operand);
                }
                "binary_operator" => {
                    let Some(op_node) = node.child_by_field_id(op_id) else {
                        return Flag::Lowered;
                    };
                    if matches!(
                        schemas::node_text(op_node, self.source),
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
                    self.stack.push(right);
                    self.stack.push(left);
                }
                _ => return Flag::Lowered,
            }
        }
        Flag::Raised
    }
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
    let mut checker = PurityChecker {
        source,
        tables,
        stack: vec![node],
    };
    let val = i64::from(checker.is_pure() == Flag::Raised);
    Ok(SyntaxValue::Number(val.into()))
}
