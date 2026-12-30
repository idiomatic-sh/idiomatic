//! Canonical structural expression key (`ExpressionKey`) and purity (`ExpressionPure`) over `FlatNode`.

use super::super::constants::{
    EMPTY_TEXT, EXPR_KEY_NODE_OPEN, FIELD_KEY_KEY, FIELD_KEY_LEFT, FIELD_KEY_OPERAND,
    FIELD_KEY_OPERATOR, FIELD_KEY_QUOTED_END, FIELD_KEY_QUOTED_START, FIELD_KEY_RIGHT,
    FIELD_KEY_TARGET, FIELD_KEY_VALUE, NODE_KEY_ACCESS_CALL, NODE_KEY_AFTER_BLOCK, NODE_KEY_ALIAS,
    NODE_KEY_ANONYMOUS_FUNCTION, NODE_KEY_ARGUMENTS, NODE_KEY_ATOM, NODE_KEY_BINARY_OPERATOR,
    NODE_KEY_BITSTRING, NODE_KEY_BLOCK, NODE_KEY_BODY, NODE_KEY_BOOLEAN, NODE_KEY_CALL,
    NODE_KEY_CATCH_BLOCK, NODE_KEY_CHAR, NODE_KEY_CHARLIST, NODE_KEY_DO_BLOCK, NODE_KEY_DOT,
    NODE_KEY_ELSE_BLOCK, NODE_KEY_ESCAPE_SEQUENCE, NODE_KEY_FLOAT, NODE_KEY_IDENTIFIER,
    NODE_KEY_INTEGER, NODE_KEY_INTERPOLATION, NODE_KEY_KEYWORD, NODE_KEY_KEYWORDS, NODE_KEY_LIST,
    NODE_KEY_MAP, NODE_KEY_MAP_CONTENT, NODE_KEY_NIL, NODE_KEY_OPERATOR_IDENTIFIER, NODE_KEY_PAIR,
    NODE_KEY_QUOTED_ATOM, NODE_KEY_QUOTED_CONTENT, NODE_KEY_QUOTED_KEYWORD, NODE_KEY_RESCUE_BLOCK,
    NODE_KEY_SIGIL, NODE_KEY_SIGIL_MODIFIERS, NODE_KEY_SIGIL_NAME, NODE_KEY_SOURCE,
    NODE_KEY_STAB_CLAUSE, NODE_KEY_STRING, NODE_KEY_STRUCT, NODE_KEY_TUPLE,
    NODE_KEY_UNARY_OPERATOR,
};
use super::super::schemas;
use super::super::types::{ExFactMiss, ExKeyBuffer, ExKeyLabel, ExNode, ExSourceText, NodeSlot};
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Count of direct AST children inside a parenthesized `Block` wrapper.
enum SingleChild {
    /// Zero direct AST children.
    Empty,
    /// Exactly one direct AST child.
    One(ExNode),
    /// Two or more direct AST children.
    Many,
}

/// Count direct AST children of `node`, returning `One(child)` when exactly one exists.
fn single_ast_child(nodes: &[FlatNode<ElixirNodeKind, ElixirField>], node: ExNode) -> SingleChild {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return SingleChild::Empty;
    };
    let first = node.0.saturating_add(1_u32);
    if first >= u32::from(flat.subtree_end()) {
        return SingleChild::Empty;
    }
    let Some(&cflat) = nodes.get(schemas::u32_to_usize(first)) else {
        return SingleChild::Empty;
    };
    if cflat.subtree_end() == flat.subtree_end() {
        SingleChild::One(ExNode(first))
    } else {
        SingleChild::Many
    }
}

/// Map an [`ElixirNodeKind`] to its canonical `snake_case` key label.
const fn node_key_label(kind: ElixirNodeKind) -> ExKeyLabel {
    ExKeyLabel(match kind {
        ElixirNodeKind::Source => NODE_KEY_SOURCE,
        ElixirNodeKind::AccessCall => NODE_KEY_ACCESS_CALL,
        ElixirNodeKind::AfterBlock => NODE_KEY_AFTER_BLOCK,
        ElixirNodeKind::Alias => NODE_KEY_ALIAS,
        ElixirNodeKind::AnonymousFunction => NODE_KEY_ANONYMOUS_FUNCTION,
        ElixirNodeKind::Arguments => NODE_KEY_ARGUMENTS,
        ElixirNodeKind::Atom => NODE_KEY_ATOM,
        ElixirNodeKind::BinaryOperator => NODE_KEY_BINARY_OPERATOR,
        ElixirNodeKind::Bitstring => NODE_KEY_BITSTRING,
        ElixirNodeKind::Block => NODE_KEY_BLOCK,
        ElixirNodeKind::Body => NODE_KEY_BODY,
        ElixirNodeKind::Boolean => NODE_KEY_BOOLEAN,
        ElixirNodeKind::Call => NODE_KEY_CALL,
        ElixirNodeKind::CatchBlock => NODE_KEY_CATCH_BLOCK,
        ElixirNodeKind::Char => NODE_KEY_CHAR,
        ElixirNodeKind::Charlist => NODE_KEY_CHARLIST,
        ElixirNodeKind::DoBlock => NODE_KEY_DO_BLOCK,
        ElixirNodeKind::Dot => NODE_KEY_DOT,
        ElixirNodeKind::ElseBlock => NODE_KEY_ELSE_BLOCK,
        ElixirNodeKind::EscapeSequence => NODE_KEY_ESCAPE_SEQUENCE,
        ElixirNodeKind::Float => NODE_KEY_FLOAT,
        ElixirNodeKind::Identifier => NODE_KEY_IDENTIFIER,
        ElixirNodeKind::Integer => NODE_KEY_INTEGER,
        ElixirNodeKind::Interpolation => NODE_KEY_INTERPOLATION,
        ElixirNodeKind::Keyword => NODE_KEY_KEYWORD,
        ElixirNodeKind::Keywords => NODE_KEY_KEYWORDS,
        ElixirNodeKind::List => NODE_KEY_LIST,
        ElixirNodeKind::Map => NODE_KEY_MAP,
        ElixirNodeKind::MapContent => NODE_KEY_MAP_CONTENT,
        ElixirNodeKind::Nil => NODE_KEY_NIL,
        ElixirNodeKind::OperatorIdentifier => NODE_KEY_OPERATOR_IDENTIFIER,
        ElixirNodeKind::Pair => NODE_KEY_PAIR,
        ElixirNodeKind::QuotedAtom => NODE_KEY_QUOTED_ATOM,
        ElixirNodeKind::QuotedContent => NODE_KEY_QUOTED_CONTENT,
        ElixirNodeKind::QuotedKeyword => NODE_KEY_QUOTED_KEYWORD,
        ElixirNodeKind::RescueBlock => NODE_KEY_RESCUE_BLOCK,
        ElixirNodeKind::Sigil => NODE_KEY_SIGIL,
        ElixirNodeKind::SigilModifiers => NODE_KEY_SIGIL_MODIFIERS,
        ElixirNodeKind::SigilName => NODE_KEY_SIGIL_NAME,
        ElixirNodeKind::StabClause => NODE_KEY_STAB_CLAUSE,
        ElixirNodeKind::String => NODE_KEY_STRING,
        ElixirNodeKind::Struct => NODE_KEY_STRUCT,
        ElixirNodeKind::Tuple => NODE_KEY_TUPLE,
        ElixirNodeKind::UnaryOperator => NODE_KEY_UNARY_OPERATOR,
    })
}

/// Map an [`ElixirField`] to its canonical `snake_case` field name, or `""`.
const fn field_key_label(field: ElixirField) -> ExKeyLabel {
    ExKeyLabel(match field {
        ElixirField::None => EMPTY_TEXT,
        ElixirField::Key => FIELD_KEY_KEY,
        ElixirField::Left => FIELD_KEY_LEFT,
        ElixirField::Operand => FIELD_KEY_OPERAND,
        ElixirField::Operator => FIELD_KEY_OPERATOR,
        ElixirField::QuotedEnd => FIELD_KEY_QUOTED_END,
        ElixirField::QuotedStart => FIELD_KEY_QUOTED_START,
        ElixirField::Right => FIELD_KEY_RIGHT,
        ElixirField::Target => FIELD_KEY_TARGET,
        ElixirField::Value => FIELD_KEY_VALUE,
    })
}

/// One pending work item for single-worklist canonical Elixir key serialization.
enum CanonicalStep {
    /// Serialize an AST node.
    Node(ExNode),
    /// Advance through direct AST children `[next, end)` in forward grammar order.
    Children {
        /// Next direct child handle to serialize.
        next: ExNode,
        /// Exclusive subtree-end sentinel for the enclosing parent.
        end: ExNode,
    },
    /// Emit the closing `)` of a compound `N(...)` node.
    CloseParen,
}

/// Iterative serializer producing canonical Elixir expression keys over `&[FlatNode]`.
struct CanonicalKeyWriter<'ast, 'out> {
    /// Flat preorder AST nodes.
    nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Parallel 1-to-1 operator tags.
    operators: &'ast [ElixirOperator],
    /// Borrowed UTF-8 source text.
    source: ExSourceText<'ast>,
    /// Output canonical key buffer.
    out: &'out mut ExKeyBuffer,
    /// Explicit traversal stack.
    stack: Vec<CanonicalStep>,
}

impl CanonicalKeyWriter<'_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        let ok = self.out.0.write_fmt(args).is_ok();
        debug_assert!(ok, "String fmt::Write never fails");
    }

    /// Drain `self.stack`, writing a canonical structural representation ignoring comments and parens.
    fn write_canonical(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.0.push(')'),
                CanonicalStep::Children { next, end } => {
                    let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(next.0)) else {
                        continue;
                    };
                    self.out.0.push(',');
                    let field_name = field_key_label(cflat.field());
                    if !field_name.0.is_empty() {
                        self.out.0.push_str(field_name.0);
                        self.out.0.push('=');
                    }
                    let next_sibling = u32::from(cflat.subtree_end());
                    if next_sibling < end.0 {
                        self.stack.push(CanonicalStep::Children {
                            next: ExNode(next_sibling),
                            end,
                        });
                    }
                    self.stack.push(CanonicalStep::Node(next));
                }
                CanonicalStep::Node(node) => {
                    let Some(&flat) = self.nodes.get(schemas::u32_to_usize(node.0)) else {
                        continue;
                    };
                    let kind = flat.kind();
                    if kind == ElixirNodeKind::Block
                        && let SingleChild::One(inner) = single_ast_child(self.nodes, node)
                        && let Some(&inner_flat) = self.nodes.get(schemas::u32_to_usize(inner.0))
                        && inner_flat.kind() != ElixirNodeKind::StabClause
                    {
                        self.stack.push(CanonicalStep::Node(inner));
                        continue;
                    }
                    let label = node_key_label(kind);
                    if schemas::flat_is_leaf(kind) == Flag::Raised {
                        let text = schemas::flat_text(flat, self.source);
                        self.append_fmt(format_args!("L({}:{}:{text})", label.0, text.len()));
                        continue;
                    }
                    self.out.0.push_str(EXPR_KEY_NODE_OPEN);
                    self.out.0.push_str(label.0);
                    if matches!(
                        kind,
                        ElixirNodeKind::BinaryOperator | ElixirNodeKind::UnaryOperator
                    ) {
                        let op = schemas::node_op(self.operators, node);
                        if op != ElixirOperator::None {
                            let op_text = <&str>::from(op.spelling());
                            self.append_fmt(format_args!(",op={}:{op_text}", op_text.len()));
                        }
                    }
                    self.stack.push(CanonicalStep::CloseParen);
                    let first = node.0.saturating_add(1_u32);
                    let subtree_end = u32::from(flat.subtree_end());
                    if first < subtree_end {
                        self.stack.push(CanonicalStep::Children {
                            next: ExNode(first),
                            end: ExNode(subtree_end),
                        });
                    }
                }
            }
        }
    }
}

/// Write `SyntaxProperty::ExpressionKey` directly into a reusable `ExKeyBuffer`, returning `Raised` when present.
pub(in super::super) fn write_expression_key(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'_>,
    out: &mut ExKeyBuffer,
) -> Flag {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return Flag::Lowered;
    }
    out.0.clear();
    let mut writer = CanonicalKeyWriter {
        nodes,
        operators,
        source,
        out,
        stack: vec![CanonicalStep::Node(node)],
    };
    writer.write_canonical();
    Flag::Raised
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Elixir AST node.
pub(super) fn expression_key(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'_>,
) -> Result<SyntaxValue, ExFactMiss> {
    let mut out = ExKeyBuffer(String::new());
    if write_expression_key(nodes, operators, node, source, &mut out) == Flag::Lowered {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Text(out.0.into()))
}

/// One pending work item for single-worklist syntactic purity checking.
enum PurityStep {
    /// Inspect an AST node for purity.
    Node(ExNode),
    /// Advance through direct AST children `[next, end)` of a pure container node.
    Children {
        /// Next direct child handle to inspect.
        next: ExNode,
        /// Exclusive subtree-end sentinel for the enclosing parent.
        end: ExNode,
    },
}

/// Single-worklist Elixir expression purity evaluator over `&[FlatNode]`.
struct PurityChecker<'ast> {
    /// Flat preorder AST nodes.
    nodes: &'ast [FlatNode<ElixirNodeKind, ElixirField>],
    /// Parallel 1-to-1 operator tags.
    operators: &'ast [ElixirOperator],
    /// Explicit traversal stack.
    stack: Vec<PurityStep>,
}

impl PurityChecker<'_> {
    /// Check purity of a unary operator node and push its operand.
    fn step_unary(&mut self, cur: ExNode) -> Flag {
        let op = schemas::node_op(self.operators, cur);
        if !matches!(
            op,
            ElixirOperator::Bang
                | ElixirOperator::KwNot
                | ElixirOperator::Plus
                | ElixirOperator::Minus
                | ElixirOperator::BitNot
                | ElixirOperator::Caret
                | ElixirOperator::At
        ) {
            return Flag::Lowered;
        }
        let NodeSlot::Present(operand) =
            schemas::child_by_field(self.nodes, cur, ElixirField::Operand)
        else {
            return Flag::Lowered;
        };
        self.stack.push(PurityStep::Node(operand));
        Flag::Raised
    }

    /// Check purity of a binary operator node and push its operands.
    fn step_binary(&mut self, cur: ExNode) -> Flag {
        let op = schemas::node_op(self.operators, cur);
        if matches!(
            op,
            ElixirOperator::None
                | ElixirOperator::Match
                | ElixirOperator::LeftArrow
                | ElixirOperator::Pipe
                | ElixirOperator::When
        ) {
            return Flag::Lowered;
        }
        let (NodeSlot::Present(left), NodeSlot::Present(right)) = (
            schemas::child_by_field(self.nodes, cur, ElixirField::Left),
            schemas::child_by_field(self.nodes, cur, ElixirField::Right),
        ) else {
            return Flag::Lowered;
        };
        self.stack.push(PurityStep::Node(right));
        self.stack.push(PurityStep::Node(left));
        Flag::Raised
    }

    /// Check one expression node for syntactic purity, enqueuing children onto `self.stack`.
    fn step_node(&mut self, cur: ExNode) -> Flag {
        let Some(&flat) = self.nodes.get(schemas::u32_to_usize(cur.0)) else {
            return Flag::Lowered;
        };
        match flat.kind() {
            ElixirNodeKind::Integer
            | ElixirNodeKind::Float
            | ElixirNodeKind::Char
            | ElixirNodeKind::Boolean
            | ElixirNodeKind::Nil
            | ElixirNodeKind::Atom
            | ElixirNodeKind::Alias
            | ElixirNodeKind::Identifier
            | ElixirNodeKind::Keyword
            | ElixirNodeKind::QuotedContent
            | ElixirNodeKind::EscapeSequence
            | ElixirNodeKind::SigilName
            | ElixirNodeKind::SigilModifiers
            | ElixirNodeKind::OperatorIdentifier => Flag::Raised,
            ElixirNodeKind::String
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::Sigil
            | ElixirNodeKind::List
            | ElixirNodeKind::Tuple
            | ElixirNodeKind::Map
            | ElixirNodeKind::MapContent
            | ElixirNodeKind::Keywords
            | ElixirNodeKind::Pair
            | ElixirNodeKind::Bitstring
            | ElixirNodeKind::Struct
            | ElixirNodeKind::Block
            | ElixirNodeKind::Interpolation => {
                let first = cur.0.saturating_add(1_u32);
                let subtree_end = u32::from(flat.subtree_end());
                if first < subtree_end {
                    self.stack.push(PurityStep::Children {
                        next: ExNode(first),
                        end: ExNode(subtree_end),
                    });
                }
                Flag::Raised
            }
            ElixirNodeKind::UnaryOperator => self.step_unary(cur),
            ElixirNodeKind::BinaryOperator => self.step_binary(cur),
            ElixirNodeKind::Source
            | ElixirNodeKind::AccessCall
            | ElixirNodeKind::AfterBlock
            | ElixirNodeKind::AnonymousFunction
            | ElixirNodeKind::Arguments
            | ElixirNodeKind::Body
            | ElixirNodeKind::Call
            | ElixirNodeKind::CatchBlock
            | ElixirNodeKind::DoBlock
            | ElixirNodeKind::Dot
            | ElixirNodeKind::ElseBlock
            | ElixirNodeKind::RescueBlock
            | ElixirNodeKind::StabClause => Flag::Lowered,
        }
    }

    /// Evaluate syntactic purity of every pending item on `self.stack`.
    fn run(&mut self) -> Flag {
        while let Some(step) = self.stack.pop() {
            match step {
                PurityStep::Children { next, end } => {
                    let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(next.0)) else {
                        continue;
                    };
                    let next_sibling = u32::from(cflat.subtree_end());
                    if next_sibling < end.0 {
                        self.stack.push(PurityStep::Children {
                            next: ExNode(next_sibling),
                            end,
                        });
                    }
                    self.stack.push(PurityStep::Node(next));
                }
                PurityStep::Node(cur) => {
                    if self.step_node(cur) == Flag::Lowered {
                        return Flag::Lowered;
                    }
                }
            }
        }
        Flag::Raised
    }
}

/// Syntactic expression purity in Elixir (`1` for pure side-effect-free expressions, `0` otherwise).
pub(super) fn expression_pure(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
) -> Result<SyntaxValue, ExFactMiss> {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return Err(ExFactMiss::Inapplicable);
    }
    let mut checker = PurityChecker {
        nodes,
        operators,
        stack: vec![PurityStep::Node(node)],
    };
    let pure = checker.run();
    Ok(SyntaxValue::Number(i64::from(pure == Flag::Raised).into()))
}
