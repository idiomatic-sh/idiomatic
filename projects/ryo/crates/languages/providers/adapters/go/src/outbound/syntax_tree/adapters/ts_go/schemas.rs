//! Exhaustive `ryo_parser_go` -> `ryo_go` vocabulary projections and flat-node query helpers.

use super::types::{BindingNodeAction, GoNode, NodeSlot, SingleMatch, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FieldChild, KindMask, NodeFacts, OperatorTag, SiblingEdges,
};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use ryo_parser::tree::errors::SiblingPosition;
use ryo_parser::tree::schema::NO_NODE;
use ryo_parser::tree::types::FlatNode;
use ryo_parser_go::{
    Field, LexFlag, NodeKind, Operator, ParseSummary, Token as ParserToken, WhitespacePresence,
};

/// Parser-side Go node kind schema projected into this provider's [`Node`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoNodeSchema(pub(super) NodeKind);

/// Parser-side Go field schema projected into this provider's [`Role`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoFieldSchema(pub(super) Field);

/// Parser-side Go token schema projected into this provider's [`Token`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoTokenSchema(pub(super) ParserToken);

impl From<GoNodeSchema> for Node {
    #[inline]
    fn from(schema: GoNodeSchema) -> Self {
        go_node_to_node(schema.0)
    }
}

impl From<GoFieldSchema> for Role {
    #[inline]
    fn from(schema: GoFieldSchema) -> Self {
        go_field_to_role(schema.0)
    }
}

impl From<GoTokenSchema> for Token {
    #[inline]
    fn from(schema: GoTokenSchema) -> Self {
        go_token_to_token(schema.0)
    }
}

/// Convert a `u32` preorder index or byte offset into `usize` without `as` or lossy fallbacks.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    match usize::try_from(value) {
        Ok(wide) => wide,
        Err(_) => usize::MAX,
    }
}

/// Convert a `usize` arena node index into a valid non-sentinel `u32` (`< NO_NODE`), failing loudly on overflow.
#[inline]
pub(super) fn try_node_index(value: usize) -> Result<u32, WalkError> {
    let Ok(idx) = u32::try_from(value) else {
        return Err(WalkError::Library);
    };
    if idx == NO_NODE {
        return Err(WalkError::Library);
    }
    Ok(idx)
}

/// Exhaustive compile-time projection from all 106 [`NodeKind`] variants to [`Node`].
macro_rules! map_go_node_kind {
    ($kind:expr) => {
        match $kind {
            NodeKind::ArgumentList => Node::ArgumentList,
            NodeKind::ArrayType => Node::ArrayType,
            NodeKind::AssignmentStatement => Node::AssignmentStatement,
            NodeKind::BinaryExpression => Node::BinaryExpression,
            NodeKind::BlankIdentifier => Node::BlankIdentifier,
            NodeKind::Block => Node::Block,
            NodeKind::BreakStatement => Node::BreakStatement,
            NodeKind::CallExpression => Node::CallExpression,
            NodeKind::ChannelType => Node::ChannelType,
            NodeKind::CommunicationCase => Node::CommunicationCase,
            NodeKind::CompositeLiteral => Node::CompositeLiteral,
            NodeKind::ConstDeclaration => Node::ConstDeclaration,
            NodeKind::ConstSpec => Node::ConstSpec,
            NodeKind::ContinueStatement => Node::ContinueStatement,
            NodeKind::DecStatement => Node::DecStatement,
            NodeKind::DefaultCase => Node::DefaultCase,
            NodeKind::DeferStatement => Node::DeferStatement,
            NodeKind::Dot => Node::Dot,
            NodeKind::EmptyStatement => Node::EmptyStatement,
            NodeKind::EscapeSequence => Node::EscapeSequence,
            NodeKind::ExpressionCase => Node::ExpressionCase,
            NodeKind::ExpressionList => Node::ExpressionList,
            NodeKind::ExpressionStatement => Node::ExpressionStatement,
            NodeKind::ExpressionSwitchStatement => Node::ExpressionSwitchStatement,
            NodeKind::FallthroughStatement => Node::FallthroughStatement,
            NodeKind::False => Node::False,
            NodeKind::FieldDeclaration => Node::FieldDeclaration,
            NodeKind::FieldDeclarationList => Node::FieldDeclarationList,
            NodeKind::FieldIdentifier => Node::FieldIdentifier,
            NodeKind::FloatLiteral => Node::FloatLiteral,
            NodeKind::ForClause => Node::ForClause,
            NodeKind::ForStatement => Node::ForStatement,
            NodeKind::FuncLiteral => Node::FuncLiteral,
            NodeKind::FunctionDeclaration => Node::FunctionDeclaration,
            NodeKind::FunctionType => Node::FunctionType,
            NodeKind::GenericType => Node::GenericType,
            NodeKind::GoStatement => Node::GoStatement,
            NodeKind::GotoStatement => Node::GotoStatement,
            NodeKind::Identifier => Node::Identifier,
            NodeKind::IfStatement => Node::IfStatement,
            NodeKind::ImaginaryLiteral => Node::ImaginaryLiteral,
            NodeKind::ImplicitLengthArrayType => Node::ImplicitLengthArrayType,
            NodeKind::ImportDeclaration => Node::ImportDeclaration,
            NodeKind::ImportSpec => Node::ImportSpec,
            NodeKind::ImportSpecList => Node::ImportSpecList,
            NodeKind::IncStatement => Node::IncStatement,
            NodeKind::IndexExpression => Node::IndexExpression,
            NodeKind::IntLiteral => Node::IntLiteral,
            NodeKind::InterfaceType => Node::InterfaceType,
            NodeKind::InterpretedStringLiteral => Node::InterpretedStringLiteral,
            NodeKind::InterpretedStringLiteralContent => Node::InterpretedStringLiteralContent,
            NodeKind::Iota => Node::Iota,
            NodeKind::KeyedElement => Node::KeyedElement,
            NodeKind::LabelName => Node::LabelName,
            NodeKind::LabeledStatement => Node::LabeledStatement,
            NodeKind::LiteralElement => Node::LiteralElement,
            NodeKind::LiteralValue => Node::LiteralValue,
            NodeKind::MapType => Node::MapType,
            NodeKind::MethodDeclaration => Node::MethodDeclaration,
            NodeKind::MethodElem => Node::MethodElem,
            NodeKind::NegatedType => Node::NegatedType,
            NodeKind::Nil => Node::Nil,
            NodeKind::PackageClause => Node::PackageClause,
            NodeKind::PackageIdentifier => Node::PackageIdentifier,
            NodeKind::ParameterDeclaration => Node::ParameterDeclaration,
            NodeKind::ParameterList => Node::ParameterList,
            NodeKind::ParenthesizedExpression => Node::ParenthesizedExpression,
            NodeKind::ParenthesizedType => Node::ParenthesizedType,
            NodeKind::PointerType => Node::PointerType,
            NodeKind::QualifiedType => Node::QualifiedType,
            NodeKind::RangeClause => Node::RangeClause,
            NodeKind::RawStringLiteral => Node::RawStringLiteral,
            NodeKind::RawStringLiteralContent => Node::RawStringLiteralContent,
            NodeKind::ReceiveStatement => Node::ReceiveStatement,
            NodeKind::ReturnStatement => Node::ReturnStatement,
            NodeKind::RuneLiteral => Node::RuneLiteral,
            NodeKind::SelectStatement => Node::SelectStatement,
            NodeKind::SelectorExpression => Node::SelectorExpression,
            NodeKind::SendStatement => Node::SendStatement,
            NodeKind::ShortVarDeclaration => Node::ShortVarDeclaration,
            NodeKind::SliceExpression => Node::SliceExpression,
            NodeKind::SliceType => Node::SliceType,
            NodeKind::SourceFile => Node::SourceFile,
            NodeKind::StatementList => Node::StatementList,
            NodeKind::StructType => Node::StructType,
            NodeKind::True => Node::True,
            NodeKind::TypeAlias => Node::TypeAlias,
            NodeKind::TypeArguments => Node::TypeArguments,
            NodeKind::TypeAssertionExpression => Node::TypeAssertionExpression,
            NodeKind::TypeCase => Node::TypeCase,
            NodeKind::TypeConstraint => Node::TypeConstraint,
            NodeKind::TypeConversionExpression => Node::TypeConversionExpression,
            NodeKind::TypeDeclaration => Node::TypeDeclaration,
            NodeKind::TypeElem => Node::TypeElem,
            NodeKind::TypeIdentifier => Node::TypeIdentifier,
            NodeKind::TypeInstantiationExpression => Node::TypeInstantiationExpression,
            NodeKind::TypeParameterDeclaration => Node::TypeParameterDeclaration,
            NodeKind::TypeParameterList => Node::TypeParameterList,
            NodeKind::TypeSpec => Node::TypeSpec,
            NodeKind::TypeSwitchStatement => Node::TypeSwitchStatement,
            NodeKind::UnaryExpression => Node::UnaryExpression,
            NodeKind::VarDeclaration => Node::VarDeclaration,
            NodeKind::VarSpec => Node::VarSpec,
            NodeKind::VarSpecList => Node::VarSpecList,
            NodeKind::VariadicArgument => Node::VariadicArgument,
            NodeKind::VariadicParameterDeclaration => Node::VariadicParameterDeclaration,
        }
    };
}

/// Map a standalone [`NodeKind`] exhaustively onto this provider's [`Node`] vocabulary.
#[inline]
pub(super) const fn go_node_to_node(kind: NodeKind) -> Node {
    map_go_node_kind!(kind)
}

/// Map a standalone [`Field`] exhaustively onto this provider's [`Role`] vocabulary.
#[inline]
pub(super) const fn go_field_to_role(field: Field) -> Role {
    match field {
        Field::None => Role::None,
        Field::Alias => Role::Alias,
        Field::Alternative => Role::Alternative,
        Field::Arguments => Role::Arguments,
        Field::Body => Role::Body,
        Field::Capacity => Role::Capacity,
        Field::Channel => Role::Channel,
        Field::Communication => Role::Communication,
        Field::Condition => Role::Condition,
        Field::Consequence => Role::Consequence,
        Field::Element => Role::Element,
        Field::End => Role::End,
        Field::Field => Role::Field,
        Field::Function => Role::Function,
        Field::Index => Role::Index,
        Field::Initializer => Role::Initializer,
        Field::Key => Role::Key,
        Field::Label => Role::Label,
        Field::Left => Role::Left,
        Field::Length => Role::Length,
        Field::Name => Role::Name,
        Field::Operand => Role::Operand,
        Field::Operator => Role::Operator,
        Field::Package => Role::Package,
        Field::Parameters => Role::Parameters,
        Field::Path => Role::Path,
        Field::Receiver => Role::Receiver,
        Field::Result => Role::Result,
        Field::Right => Role::Right,
        Field::Start => Role::Start,
        Field::Tag => Role::Tag,
        Field::Type => Role::Type,
        Field::TypeArguments => Role::TypeArguments,
        Field::TypeParameters => Role::TypeParameters,
        Field::Update => Role::Update,
        Field::Value => Role::Value,
    }
}

/// Map a standalone [`Token`] exhaustively onto this provider's [`Token`] vocabulary.
#[inline]
pub(super) const fn go_token_to_token(tok: ParserToken) -> Token {
    match tok {
        ParserToken::Comment => Token::Comment,
        ParserToken::Add => Token::Add,
        ParserToken::Sub => Token::Sub,
        ParserToken::Mul => Token::Mul,
        ParserToken::Quo => Token::Quo,
        ParserToken::Rem => Token::Rem,
        ParserToken::And => Token::And,
        ParserToken::Or => Token::Or,
        ParserToken::Xor => Token::Xor,
        ParserToken::Shl => Token::Shl,
        ParserToken::Shr => Token::Shr,
        ParserToken::AndNot => Token::AndNot,
        ParserToken::AddAssign => Token::AddAssign,
        ParserToken::SubAssign => Token::SubAssign,
        ParserToken::MulAssign => Token::MulAssign,
        ParserToken::QuoAssign => Token::QuoAssign,
        ParserToken::RemAssign => Token::RemAssign,
        ParserToken::AndAssign => Token::AndAssign,
        ParserToken::OrAssign => Token::OrAssign,
        ParserToken::XorAssign => Token::XorAssign,
        ParserToken::ShlAssign => Token::ShlAssign,
        ParserToken::ShrAssign => Token::ShrAssign,
        ParserToken::AndNotAssign => Token::AndNotAssign,
        ParserToken::Land => Token::Land,
        ParserToken::Lor => Token::Lor,
        ParserToken::Arrow => Token::Arrow,
        ParserToken::Inc => Token::Inc,
        ParserToken::Dec => Token::Dec,
        ParserToken::Eql => Token::Eql,
        ParserToken::Lss => Token::Lss,
        ParserToken::Gtr => Token::Gtr,
        ParserToken::Assign => Token::Assign,
        ParserToken::Not => Token::Not,
        ParserToken::Neq => Token::Neq,
        ParserToken::Leq => Token::Leq,
        ParserToken::Geq => Token::Geq,
        ParserToken::Define => Token::Define,
        ParserToken::Ellipsis => Token::Ellipsis,
        ParserToken::Lparen => Token::Lparen,
        ParserToken::Lbrack => Token::Lbrack,
        ParserToken::Lbrace => Token::Lbrace,
        ParserToken::Comma => Token::Comma,
        ParserToken::Period => Token::Period,
        ParserToken::Rparen => Token::Rparen,
        ParserToken::Rbrack => Token::Rbrack,
        ParserToken::Rbrace => Token::Rbrace,
        ParserToken::Semicolon => Token::Semicolon,
        ParserToken::Colon => Token::Colon,
        ParserToken::Tilde => Token::Tilde,
        ParserToken::DoubleQuote => Token::DoubleQuote,
        ParserToken::Backtick => Token::Backtick,
        ParserToken::Break => Token::Break,
        ParserToken::Case => Token::Case,
        ParserToken::Chan => Token::Chan,
        ParserToken::Const => Token::Const,
        ParserToken::Continue => Token::Continue,
        ParserToken::Default => Token::Default,
        ParserToken::Defer => Token::Defer,
        ParserToken::Else => Token::Else,
        ParserToken::Fallthrough => Token::Fallthrough,
        ParserToken::For => Token::For,
        ParserToken::Func => Token::Func,
        ParserToken::Go => Token::Go,
        ParserToken::Goto => Token::Goto,
        ParserToken::If => Token::If,
        ParserToken::Import => Token::Import,
        ParserToken::Interface => Token::Interface,
        ParserToken::Map => Token::Map,
        ParserToken::Package => Token::Package,
        ParserToken::Range => Token::Range,
        ParserToken::Return => Token::Return,
        ParserToken::Select => Token::Select,
        ParserToken::Struct => Token::Struct,
        ParserToken::Switch => Token::Switch,
        ParserToken::Type => Token::Type,
        ParserToken::Var => Token::Var,
    }
}

/// Convert a [`NodeKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: NodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(Node::from(GoNodeSchema(kind))))
}

/// Convert a [`Field`] directly to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: Field) -> FieldCode {
    FieldCode::from(Role::from(GoFieldSchema(field)))
}

/// Map a [`SiblingPosition`] directly to [`SiblingEdges`].
#[inline]
pub(super) const fn sibling_edges_of(pos: SiblingPosition) -> SiblingEdges {
    match pos {
        SiblingPosition::Only => SiblingEdges::Neither,
        SiblingPosition::First => SiblingEdges::NoPrev,
        SiblingPosition::Middle => SiblingEdges::Both,
        SiblingPosition::Last => SiblingEdges::NoNext,
    }
}

/// Resolve the Ryo [`OperatorTag`] carried by a flat Go node in O(1).
#[inline]
pub(super) fn flat_operator_tag(kind: NodeKind, op: Operator) -> OperatorTag {
    if kind == NodeKind::ReceiveStatement {
        return OperatorTag::Absent;
    }
    match op {
        Operator::Token(tok) => OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::from(GoTokenSchema(tok)),
        ))),
        Operator::None => OperatorTag::Absent,
    }
}

/// Build [`NodeFacts`] for a fetched flat Go AST node at preorder index `idx`.
#[inline]
pub(super) fn flat_node_facts(
    operators: &[Operator],
    idx: usize,
    flat: FlatNode<NodeKind, Field>,
) -> NodeFacts {
    let op = match operators.get(idx) {
        Some(&found) => found,
        None => Operator::None,
    };
    NodeFacts {
        kind: flat_kind_bits(flat.kind()),
        field: flat_field_code(flat.field()),
        tag: flat_operator_tag(flat.kind(), op),
        span: flat_span(flat),
    }
}

/// Materialize the Ryo [`KindMask`] from a [`ParseSummary`]'s 128-bit token mask.
pub(super) fn build_token_mask(summary: ParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    if summary.whitespace == WhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut remaining = u128::from(summary.tokens);
    while remaining != 0_u128 {
        let shift = remaining.trailing_zeros();
        if let Ok(idx) = usize::try_from(shift)
            && let Some(&go_tok) = ParserToken::ALL.get(idx)
        {
            mask.extend([syntax_types::kind_bits(Kind::Token(Token::from(
                GoTokenSchema(go_tok),
            )))]);
        }
        remaining &= remaining - 1_u128;
    }
    mask
}

/// Whether `kind` is guaranteed to have zero direct named child productions.
#[inline]
pub(super) const fn flat_is_leaf(kind: NodeKind) -> Flag {
    match kind.is_leaf() {
        LexFlag::Yes => Flag::Raised,
        LexFlag::No => Flag::Lowered,
    }
}

/// Precompute the binding-walk action for Go declaration and expression productions.
const fn binding_decl_or_expr_action(kind: NodeKind) -> BindingNodeAction {
    if matches!(kind, NodeKind::SelectorExpression) {
        return BindingNodeAction::Selector;
    }
    if matches!(kind, NodeKind::ParenthesizedExpression) {
        return BindingNodeAction::Paren;
    }
    if matches!(kind, NodeKind::QualifiedType) {
        return BindingNodeAction::QualifiedType;
    }
    if matches!(kind, NodeKind::ShortVarDeclaration) {
        return BindingNodeAction::ShortVar;
    }
    if matches!(kind, NodeKind::RangeClause | NodeKind::ReceiveStatement) {
        return BindingNodeAction::RangeOrReceive;
    }
    if matches!(kind, NodeKind::AssignmentStatement) {
        return BindingNodeAction::Assign;
    }
    if matches!(kind, NodeKind::IncStatement | NodeKind::DecStatement) {
        return BindingNodeAction::IncDec;
    }
    if matches!(kind, NodeKind::VarSpec) {
        return BindingNodeAction::VarSpec;
    }
    if matches!(kind, NodeKind::ConstSpec) {
        return BindingNodeAction::ConstSpec;
    }
    if matches!(kind, NodeKind::TypeSpec | NodeKind::TypeAlias) {
        return BindingNodeAction::TypeSpec;
    }
    if matches!(kind, NodeKind::CompositeLiteral) {
        return BindingNodeAction::CompositeLiteral;
    }
    if matches!(kind, NodeKind::FieldDeclaration) {
        return BindingNodeAction::FieldDecl;
    }
    BindingNodeAction::Children
}

/// Precompute the O(1) binding-walk dispatch action for a concrete [`NodeKind`].
#[inline]
pub(super) const fn binding_action_of(kind: NodeKind) -> BindingNodeAction {
    if matches!(kind, NodeKind::Identifier) {
        return BindingNodeAction::Ident;
    }
    if matches!(kind, NodeKind::TypeIdentifier) {
        return BindingNodeAction::TypeIdent;
    }
    if matches!(kind.is_leaf(), LexFlag::Yes)
        || matches!(
            kind,
            NodeKind::InterpretedStringLiteral
                | NodeKind::RawStringLiteral
                | NodeKind::ImportDeclaration
                | NodeKind::PackageClause
                | NodeKind::BreakStatement
                | NodeKind::ContinueStatement
                | NodeKind::GotoStatement
        )
    {
        return BindingNodeAction::Skip;
    }
    if matches!(
        kind,
        NodeKind::FunctionDeclaration | NodeKind::MethodDeclaration | NodeKind::FuncLiteral
    ) {
        return BindingNodeAction::Callable;
    }
    if matches!(
        kind,
        NodeKind::Block
            | NodeKind::IfStatement
            | NodeKind::ForStatement
            | NodeKind::ExpressionSwitchStatement
            | NodeKind::SelectStatement
            | NodeKind::ExpressionCase
            | NodeKind::TypeCase
            | NodeKind::DefaultCase
            | NodeKind::CommunicationCase
    ) {
        return BindingNodeAction::BlockScope;
    }
    if matches!(kind, NodeKind::TypeSwitchStatement) {
        return BindingNodeAction::TypeSwitch;
    }
    binding_decl_or_expr_action(kind)
}

/// Borrow source text slice covered by `flat`.
#[inline]
pub(super) fn flat_text(flat: FlatNode<NodeKind, Field>, source: SourceText<'_>) -> &str {
    let start = u32_to_usize(u32::from(flat.start()));
    let end = u32_to_usize(u32::from(flat.end()));
    let Some(text) = source.0.get(start..end) else {
        return "";
    };
    text
}

/// Append all direct child handles of `parent` to `out` in source order.
#[inline]
pub(super) fn collect_children(
    nodes: &[FlatNode<NodeKind, Field>],
    parent: GoNode,
    out: &mut Vec<GoNode>,
) {
    let Some(&flat) = nodes.get(u32_to_usize(parent.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let mut child = parent.0.saturating_add(1_u32);
    while child < end {
        out.push(GoNode(child));
        let Some(&cflat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        child = u32::from(cflat.subtree_end());
    }
}

/// Append direct child handles of `parent` matching `field` to `out` in source order.
#[inline]
pub(super) fn collect_field_children(
    nodes: &[FlatNode<NodeKind, Field>],
    parent: GoNode,
    field: FieldCode,
    out: &mut Vec<GoNode>,
) {
    let Some(&flat) = nodes.get(u32_to_usize(parent.0)) else {
        return;
    };
    let end = u32::from(flat.subtree_end());
    let mut child = parent.0.saturating_add(1_u32);
    while child < end {
        let Some(&cflat) = nodes.get(u32_to_usize(child)) else {
            break;
        };
        if flat_field_code(cflat.field()) == field {
            out.push(GoNode(child));
        }
        child = u32::from(cflat.subtree_end());
    }
}

/// Look up the first direct child of `parent` whose field matches `field`.
#[inline]
pub(super) fn child_by_field(
    nodes: &[FlatNode<NodeKind, Field>],
    parent: GoNode,
    field: Field,
) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let end = u32::from(pflat.subtree_end());
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.field() == field {
            return NodeSlot::Present(GoNode(idx));
        }
        idx = u32::from(cflat.subtree_end());
    }
    NodeSlot::Absent
}

/// Look up the first direct child of `parent` regardless of field role.
#[inline]
pub(super) fn first_child(nodes: &[FlatNode<NodeKind, Field>], parent: GoNode) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let child_idx = parent.0.saturating_add(1_u32);
    if child_idx < u32::from(pflat.subtree_end()) {
        NodeSlot::Present(GoNode(child_idx))
    } else {
        NodeSlot::Absent
    }
}

/// Find the unique direct child of `parent` with matching `field` code.
#[inline]
pub(super) fn find_field_child(
    nodes: &[FlatNode<NodeKind, Field>],
    parent: GoNode,
    field: FieldCode,
) -> FieldChild<GoNode> {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return FieldChild::Absent;
    };
    let end = u32::from(pflat.subtree_end());
    let mut found = SingleMatch::Absent;
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if flat_field_code(cflat.field()) == field {
            match found {
                SingleMatch::Absent => {
                    found = SingleMatch::Single(GoNode(idx));
                }
                SingleMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        idx = u32::from(cflat.subtree_end());
    }
    match found {
        SingleMatch::Absent => FieldChild::Absent,
        SingleMatch::Single(node) => FieldChild::Single(node),
    }
}

/// Convert a flat Go node's byte range into a Ryo [`ByteSpan`].
#[inline]
pub(super) fn flat_span(flat: FlatNode<NodeKind, Field>) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Resolve a `GoNode` handle to its validated flat node, failing loudly on out-of-bounds indices.
#[inline]
pub(super) fn require_node(
    nodes: &[FlatNode<NodeKind, Field>],
    node: GoNode,
    root_node: FlatNode<NodeKind, Field>,
) -> FlatNode<NodeKind, Field> {
    let idx = u32_to_usize(node.0);
    assert!(
        idx < nodes.len(),
        "invalid GoNode index {idx} out of {} flat nodes",
        nodes.len()
    );
    match nodes.get(idx) {
        Some(&flat) => flat,
        None => root_node,
    }
}

/// Convert a `GoNode` inside `nodes` into its Ryo [`ByteSpan`].
#[inline]
pub(super) fn node_span(nodes: &[FlatNode<NodeKind, Field>], node: GoNode) -> ByteSpan {
    match nodes.get(u32_to_usize(node.0)) {
        Some(&flat) => flat_span(flat),
        None => ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
