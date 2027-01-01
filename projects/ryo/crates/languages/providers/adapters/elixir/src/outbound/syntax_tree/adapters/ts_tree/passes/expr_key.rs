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
use ryo_parser::tree::types::FlatNode;
use ryo_parser_elixir::{Field, NodeKind, Operator};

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
fn single_ast_child(nodes: &[FlatNode<NodeKind, Field>], node: ExNode) -> SingleChild {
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

/// Map an [`NodeKind`] to its canonical `snake_case` key label.
const fn node_key_label(kind: NodeKind) -> ExKeyLabel {
    ExKeyLabel(match kind {
        NodeKind::Source => NODE_KEY_SOURCE,
        NodeKind::AccessCall => NODE_KEY_ACCESS_CALL,
        NodeKind::AfterBlock => NODE_KEY_AFTER_BLOCK,
        NodeKind::Alias => NODE_KEY_ALIAS,
        NodeKind::AnonymousFunction => NODE_KEY_ANONYMOUS_FUNCTION,
        NodeKind::Arguments => NODE_KEY_ARGUMENTS,
        NodeKind::Atom => NODE_KEY_ATOM,
        NodeKind::BinaryOperator => NODE_KEY_BINARY_OPERATOR,
        NodeKind::Bitstring => NODE_KEY_BITSTRING,
        NodeKind::Block => NODE_KEY_BLOCK,
        NodeKind::Body => NODE_KEY_BODY,
        NodeKind::Boolean => NODE_KEY_BOOLEAN,
        NodeKind::Call => NODE_KEY_CALL,
        NodeKind::CatchBlock => NODE_KEY_CATCH_BLOCK,
        NodeKind::Char => NODE_KEY_CHAR,
        NodeKind::Charlist => NODE_KEY_CHARLIST,
        NodeKind::DoBlock => NODE_KEY_DO_BLOCK,
        NodeKind::Dot => NODE_KEY_DOT,
        NodeKind::ElseBlock => NODE_KEY_ELSE_BLOCK,
        NodeKind::EscapeSequence => NODE_KEY_ESCAPE_SEQUENCE,
        NodeKind::Float => NODE_KEY_FLOAT,
        NodeKind::Identifier => NODE_KEY_IDENTIFIER,
        NodeKind::Integer => NODE_KEY_INTEGER,
        NodeKind::Interpolation => NODE_KEY_INTERPOLATION,
        NodeKind::Keyword => NODE_KEY_KEYWORD,
        NodeKind::Keywords => NODE_KEY_KEYWORDS,
        NodeKind::List => NODE_KEY_LIST,
        NodeKind::Map => NODE_KEY_MAP,
        NodeKind::MapContent => NODE_KEY_MAP_CONTENT,
        NodeKind::Nil => NODE_KEY_NIL,
        NodeKind::OperatorIdentifier => NODE_KEY_OPERATOR_IDENTIFIER,
        NodeKind::Pair => NODE_KEY_PAIR,
        NodeKind::QuotedAtom => NODE_KEY_QUOTED_ATOM,
        NodeKind::QuotedContent => NODE_KEY_QUOTED_CONTENT,
        NodeKind::QuotedKeyword => NODE_KEY_QUOTED_KEYWORD,
        NodeKind::RescueBlock => NODE_KEY_RESCUE_BLOCK,
        NodeKind::Sigil => NODE_KEY_SIGIL,
        NodeKind::SigilModifiers => NODE_KEY_SIGIL_MODIFIERS,
        NodeKind::SigilName => NODE_KEY_SIGIL_NAME,
        NodeKind::StabClause => NODE_KEY_STAB_CLAUSE,
        NodeKind::String => NODE_KEY_STRING,
        NodeKind::Struct => NODE_KEY_STRUCT,
        NodeKind::Tuple => NODE_KEY_TUPLE,
        NodeKind::UnaryOperator => NODE_KEY_UNARY_OPERATOR,
    })
}

/// Map an [`Field`] to its canonical `snake_case` field name, or `""`.
const fn field_key_label(field: Field) -> ExKeyLabel {
    ExKeyLabel(match field {
        Field::None => EMPTY_TEXT,
        Field::Key => FIELD_KEY_KEY,
        Field::Left => FIELD_KEY_LEFT,
        Field::Operand => FIELD_KEY_OPERAND,
        Field::Operator => FIELD_KEY_OPERATOR,
        Field::QuotedEnd => FIELD_KEY_QUOTED_END,
        Field::QuotedStart => FIELD_KEY_QUOTED_START,
        Field::Right => FIELD_KEY_RIGHT,
        Field::Target => FIELD_KEY_TARGET,
        Field::Value => FIELD_KEY_VALUE,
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
    nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Parallel 1-to-1 operator tags.
    operators: &'ast [Operator],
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
                    if kind == NodeKind::Block
                        && let SingleChild::One(inner) = single_ast_child(self.nodes, node)
                        && let Some(&inner_flat) = self.nodes.get(schemas::u32_to_usize(inner.0))
                        && inner_flat.kind() != NodeKind::StabClause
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
                    if matches!(kind, NodeKind::BinaryOperator | NodeKind::UnaryOperator) {
                        let op = schemas::node_op(self.operators, node);
                        if op != Operator::None {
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
    nodes: &[FlatNode<NodeKind, Field>],
    operators: &[Operator],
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
    nodes: &[FlatNode<NodeKind, Field>],
    operators: &[Operator],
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
    nodes: &'ast [FlatNode<NodeKind, Field>],
    /// Parallel 1-to-1 operator tags.
    operators: &'ast [Operator],
    /// Explicit traversal stack.
    stack: Vec<PurityStep>,
}

impl PurityChecker<'_> {
    /// Check purity of a unary operator node and push its operand.
    fn step_unary(&mut self, cur: ExNode) -> Flag {
        let op = schemas::node_op(self.operators, cur);
        if !matches!(
            op,
            Operator::Bang
                | Operator::KwNot
                | Operator::Plus
                | Operator::Minus
                | Operator::BitNot
                | Operator::Caret
                | Operator::At
        ) {
            return Flag::Lowered;
        }
        let NodeSlot::Present(operand) = schemas::child_by_field(self.nodes, cur, Field::Operand)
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
            Operator::None
                | Operator::Match
                | Operator::LeftArrow
                | Operator::Pipe
                | Operator::When
        ) {
            return Flag::Lowered;
        }
        let (NodeSlot::Present(left), NodeSlot::Present(right)) = (
            schemas::child_by_field(self.nodes, cur, Field::Left),
            schemas::child_by_field(self.nodes, cur, Field::Right),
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
            NodeKind::Integer
            | NodeKind::Float
            | NodeKind::Char
            | NodeKind::Boolean
            | NodeKind::Nil
            | NodeKind::Atom
            | NodeKind::Alias
            | NodeKind::Identifier
            | NodeKind::Keyword
            | NodeKind::QuotedContent
            | NodeKind::EscapeSequence
            | NodeKind::SigilName
            | NodeKind::SigilModifiers
            | NodeKind::OperatorIdentifier => Flag::Raised,
            NodeKind::String
            | NodeKind::Charlist
            | NodeKind::QuotedAtom
            | NodeKind::QuotedKeyword
            | NodeKind::Sigil
            | NodeKind::List
            | NodeKind::Tuple
            | NodeKind::Map
            | NodeKind::MapContent
            | NodeKind::Keywords
            | NodeKind::Pair
            | NodeKind::Bitstring
            | NodeKind::Struct
            | NodeKind::Block
            | NodeKind::Interpolation => {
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
            NodeKind::UnaryOperator => self.step_unary(cur),
            NodeKind::BinaryOperator => self.step_binary(cur),
            NodeKind::Source
            | NodeKind::AccessCall
            | NodeKind::AfterBlock
            | NodeKind::AnonymousFunction
            | NodeKind::Arguments
            | NodeKind::Body
            | NodeKind::Call
            | NodeKind::CatchBlock
            | NodeKind::DoBlock
            | NodeKind::Dot
            | NodeKind::ElseBlock
            | NodeKind::RescueBlock
            | NodeKind::StabClause => Flag::Lowered,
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
    nodes: &[FlatNode<NodeKind, Field>],
    operators: &[Operator],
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
