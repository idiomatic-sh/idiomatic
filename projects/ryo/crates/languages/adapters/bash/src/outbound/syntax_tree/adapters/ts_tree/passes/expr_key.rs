//! Canonical structural expression and command key (`SyntaxProperty::ExpressionKey`) for Bash.

use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, KeyBuffer, SourceText};
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use tree_sitter::Node as TsNode;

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

/// Stateful iterative writer building a canonical structural `ExpressionKey` for Bash.
struct CanonicalWriter<'ast, 'a> {
    /// Source text for leaf/token spelling slices.
    source: SourceText<'ast>,
    /// Precomputed grammar tables.
    tables: &'a GrammarTables,
    /// Output canonical key buffer.
    out: KeyBuffer,
    /// Explicit worklist stack.
    stack: Vec<CanonicalStep<'ast>>,
}

impl<'ast, 'a> CanonicalWriter<'ast, 'a> {
    /// Construct a pre-sized writer ready to serialize one Bash AST node.
    fn new(source: SourceText<'ast>, tables: &'a GrammarTables) -> Self {
        Self {
            source,
            tables,
            out: KeyBuffer(String::with_capacity(64_usize)),
            stack: Vec::with_capacity(32_usize),
        }
    }

    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        if let Err(err) = self.out.0.write_fmt(args) {
            debug_assert!(!err.to_string().is_empty(), "String fmt::Write never fails");
        }
    }

    /// Push serialization steps for every child of `node` onto `self.stack` in reverse order.
    fn push_node_children(&mut self, node: TsNode<'ast>) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            let count = node.child_count();
            for idx in 0_usize..count {
                if idx > 0_usize && !cursor.goto_next_sibling() {
                    break;
                }
                let child = cursor.node();
                let child_kind_id = child.kind_id();
                if schemas::is_ast(self.tables, child_kind_id) == Flag::Raised {
                    let field_name = cursor.field_name().unwrap_or("");
                    self.stack
                        .push(CanonicalStep::AstChildPrefix { field_name });
                    self.stack.push(CanonicalStep::Node(child));
                } else if schemas::is_trivia(self.tables, child_kind_id) == Flag::Lowered {
                    self.stack.push(CanonicalStep::Token(child));
                } else {
                    // Skip comments and trivia.
                }
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Write a canonical structural representation of `root`, ignoring comments and whitespace.
    fn write_canonical(&mut self, root: TsNode<'ast>) {
        self.stack.push(CanonicalStep::Node(root));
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
                CanonicalStep::Token(child) => {
                    let text = schemas::node_text(child, self.source);
                    self.append_fmt(format_args!(",T({}:{text})", text.len()));
                }
                CanonicalStep::Node(node) => {
                    if node.kind() == "parenthesized_expression"
                        && node.named_child_count() == 1_usize
                        && let Some(inner) = node.named_child(0_u32)
                    {
                        self.stack.push(CanonicalStep::Node(inner));
                        continue;
                    }
                    let kind_id = node.kind_id();
                    if schemas::is_leaf(self.tables, kind_id) == Flag::Raised
                        || node.child_count() == 0_usize
                    {
                        let text = schemas::node_text(node, self.source);
                        self.append_fmt(format_args!("L({}:{}:{text})", node.kind(), text.len()));
                        continue;
                    }
                    self.out.0.push_str("N(");
                    self.out.0.push_str(node.kind());
                    self.push_node_children(node);
                }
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
    let mut writer = CanonicalWriter::new(source, tables);
    writer.write_canonical(node);
    Ok(SyntaxValue::Text(writer.out.0.into()))
}
