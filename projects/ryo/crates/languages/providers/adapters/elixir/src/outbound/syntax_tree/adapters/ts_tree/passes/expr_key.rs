//! Canonical structural expression key (`ExpressionKey`) and purity (`ExpressionPure`) over `FlatNode`.

use super::super::schemas;
use super::super::types::{ExFactMiss, ExKeyBuffer, ExNode, ExSourceText, NodeSlot};
use core::cell::RefCell;
use core::fmt::{Arguments, Write as _};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Maximum retained capacity for the per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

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
const fn node_key_label(kind: ElixirNodeKind) -> &'static str {
    match kind {
        ElixirNodeKind::Source => "source",
        ElixirNodeKind::AccessCall => "access_call",
        ElixirNodeKind::AfterBlock => "after_block",
        ElixirNodeKind::Alias => "alias",
        ElixirNodeKind::AnonymousFunction => "anonymous_function",
        ElixirNodeKind::Arguments => "arguments",
        ElixirNodeKind::Atom => "atom",
        ElixirNodeKind::BinaryOperator => "binary_operator",
        ElixirNodeKind::Bitstring => "bitstring",
        ElixirNodeKind::Block => "block",
        ElixirNodeKind::Body => "body",
        ElixirNodeKind::Boolean => "boolean",
        ElixirNodeKind::Call => "call",
        ElixirNodeKind::CatchBlock => "catch_block",
        ElixirNodeKind::Char => "char",
        ElixirNodeKind::Charlist => "charlist",
        ElixirNodeKind::DoBlock => "do_block",
        ElixirNodeKind::Dot => "dot",
        ElixirNodeKind::ElseBlock => "else_block",
        ElixirNodeKind::EscapeSequence => "escape_sequence",
        ElixirNodeKind::Float => "float",
        ElixirNodeKind::Identifier => "identifier",
        ElixirNodeKind::Integer => "integer",
        ElixirNodeKind::Interpolation => "interpolation",
        ElixirNodeKind::Keyword => "keyword",
        ElixirNodeKind::Keywords => "keywords",
        ElixirNodeKind::List => "list",
        ElixirNodeKind::Map => "map",
        ElixirNodeKind::MapContent => "map_content",
        ElixirNodeKind::Nil => "nil",
        ElixirNodeKind::OperatorIdentifier => "operator_identifier",
        ElixirNodeKind::Pair => "pair",
        ElixirNodeKind::QuotedAtom => "quoted_atom",
        ElixirNodeKind::QuotedContent => "quoted_content",
        ElixirNodeKind::QuotedKeyword => "quoted_keyword",
        ElixirNodeKind::RescueBlock => "rescue_block",
        ElixirNodeKind::Sigil => "sigil",
        ElixirNodeKind::SigilModifiers => "sigil_modifiers",
        ElixirNodeKind::SigilName => "sigil_name",
        ElixirNodeKind::StabClause => "stab_clause",
        ElixirNodeKind::String => "string",
        ElixirNodeKind::Struct => "struct",
        ElixirNodeKind::Tuple => "tuple",
        ElixirNodeKind::UnaryOperator => "unary_operator",
    }
}

/// Map an [`ElixirField`] to its canonical `snake_case` field name, or `""`.
const fn field_key_label(field: ElixirField) -> &'static str {
    match field {
        ElixirField::None => "",
        ElixirField::Key => "key",
        ElixirField::Left => "left",
        ElixirField::Operand => "operand",
        ElixirField::Operator => "operator",
        ElixirField::QuotedEnd => "quoted_end",
        ElixirField::QuotedStart => "quoted_start",
        ElixirField::Right => "right",
        ElixirField::Target => "target",
        ElixirField::Value => "value",
    }
}

/// One pending work item for iterative canonical Elixir key serialization.
enum CanonicalStep {
    /// Serialize an AST node.
    Node(ExNode),
    /// Emit a comma and optional field-name prefix before an AST child.
    AstChildPrefix {
        /// Optional grammar field name, empty when unnamed.
        field_name: &'static str,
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
    out: &'out mut String,
    /// Explicit traversal stack.
    stack: Vec<CanonicalStep>,
}

impl CanonicalKeyWriter<'_, '_> {
    /// Append formatted text into `self.out` (infallible on `String`).
    fn append_fmt(&mut self, args: Arguments<'_>) {
        let ok = self.out.write_fmt(args).is_ok();
        debug_assert!(ok, "String fmt::Write never fails");
    }

    /// Push serialization steps for direct AST children of `node` in reverse order.
    fn push_child_steps(&mut self, node: ExNode, subtree_end: u32) {
        self.stack.push(CanonicalStep::CloseParen);
        let base = self.stack.len();
        let mut child = node.0.saturating_add(1_u32);
        while child < subtree_end {
            let Some(&cflat) = self.nodes.get(schemas::u32_to_usize(child)) else {
                break;
            };
            let field_name = field_key_label(cflat.field());
            self.stack
                .push(CanonicalStep::AstChildPrefix { field_name });
            self.stack.push(CanonicalStep::Node(ExNode(child)));
            child = u32::from(cflat.subtree_end());
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Drain `self.stack`, writing a canonical structural representation ignoring comments and parens.
    fn write_canonical(&mut self) {
        while let Some(step) = self.stack.pop() {
            match step {
                CanonicalStep::CloseParen => self.out.push(')'),
                CanonicalStep::AstChildPrefix { field_name } => {
                    self.out.push(',');
                    if !field_name.is_empty() {
                        self.out.push_str(field_name);
                        self.out.push('=');
                    }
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
                        self.append_fmt(format_args!("L({label}:{}:{text})", text.len()));
                        continue;
                    }
                    self.out.push_str("N(");
                    self.out.push_str(label);
                    if matches!(
                        kind,
                        ElixirNodeKind::BinaryOperator | ElixirNodeKind::UnaryOperator
                    ) {
                        let op = schemas::node_op(self.operators, node);
                        if op != ElixirOperator::None {
                            let op_text = op.spelling();
                            self.append_fmt(format_args!(",op={}:{op_text}", op_text.len()));
                        }
                    }
                    self.push_child_steps(node, u32::from(flat.subtree_end()));
                }
            }
        }
    }
}

/// Zero-alloc `with_fact_bytes` path for `SyntaxProperty::ExpressionKey` using a reusable scratch buffer.
pub(in super::super) fn with_expression_key_bytes<R>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'_>,
    scratch: &RefCell<ExKeyBuffer>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return FactBytesMatch::Absent;
    }
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut slot.0)
    };
    buf.clear();
    let mut writer = CanonicalKeyWriter {
        nodes,
        operators,
        source,
        out: &mut buf,
        stack: vec![CanonicalStep::Node(node)],
    };
    writer.write_canonical();
    let outcome = FactBytesMatch::Found(inspect(buf.as_bytes()));
    if buf.capacity() > EXPR_KEY_SCRATCH_CAP {
        buf.clear();
        buf.shrink_to(EXPR_KEY_SCRATCH_CAP);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.0.capacity() {
        slot.0 = buf;
    }
    outcome
}

/// Compute `SyntaxProperty::ExpressionKey` for any flat Elixir AST node.
pub(super) fn expression_key(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'_>,
) -> Result<SyntaxValue, ExFactMiss> {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return Err(ExFactMiss::Inapplicable);
    }
    let mut out = ExKeyBuffer(String::new());
    let mut writer = CanonicalKeyWriter {
        nodes,
        operators,
        source,
        out: &mut out.0,
        stack: vec![CanonicalStep::Node(node)],
    };
    writer.write_canonical();
    Ok(SyntaxValue::Text(out.0.into()))
}

/// Push all direct child indices of `cur` onto `stack`.
fn push_direct_children(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    cur: ExNode,
    subtree_end: u32,
    stack: &mut Vec<ExNode>,
) {
    let mut child = cur.0.saturating_add(1_u32);
    while child < subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        stack.push(ExNode(child));
        child = u32::from(cflat.subtree_end());
    }
}

/// Check purity of a unary operator node and push its operand.
fn step_purity_unary(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    cur: ExNode,
    stack: &mut Vec<ExNode>,
) -> Flag {
    let op = schemas::node_op(operators, cur);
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
    let NodeSlot::Present(operand) = schemas::child_by_field(nodes, cur, ElixirField::Operand)
    else {
        return Flag::Lowered;
    };
    stack.push(operand);
    Flag::Raised
}

/// Check purity of a binary operator node and push its operands.
fn step_purity_binary(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    cur: ExNode,
    stack: &mut Vec<ExNode>,
) -> Flag {
    let op = schemas::node_op(operators, cur);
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
        schemas::child_by_field(nodes, cur, ElixirField::Left),
        schemas::child_by_field(nodes, cur, ElixirField::Right),
    ) else {
        return Flag::Lowered;
    };
    stack.push(right);
    stack.push(left);
    Flag::Raised
}

/// Check one expression node for syntactic purity, pushing child expressions onto `stack`.
fn step_purity_node(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    cur: ExNode,
    stack: &mut Vec<ExNode>,
) -> Flag {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(cur.0)) else {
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
            push_direct_children(nodes, cur, u32::from(flat.subtree_end()), stack);
            Flag::Raised
        }
        ElixirNodeKind::UnaryOperator => step_purity_unary(nodes, operators, cur, stack),
        ElixirNodeKind::BinaryOperator => step_purity_binary(nodes, operators, cur, stack),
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

/// Syntactic expression purity in Elixir (`1` for pure side-effect-free expressions, `0` otherwise).
pub(super) fn expression_pure(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
) -> Result<SyntaxValue, ExFactMiss> {
    if nodes.get(schemas::u32_to_usize(node.0)).is_none() {
        return Err(ExFactMiss::Inapplicable);
    }
    let mut stack = vec![node];
    let mut pure = Flag::Raised;
    while let Some(cur) = stack.pop() {
        if step_purity_node(nodes, operators, cur, &mut stack) == Flag::Lowered {
            pure = Flag::Lowered;
            break;
        }
    }
    Ok(SyntaxValue::Number(i64::from(pure == Flag::Raised).into()))
}
