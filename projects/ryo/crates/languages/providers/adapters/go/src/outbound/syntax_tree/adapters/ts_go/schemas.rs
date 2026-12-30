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
use ryo_parser::{FlatNode, NO_NODE, SiblingPosition};
use ryo_parser_go::{
    GoField, GoFlag, GoNodeKind, GoOperator, GoParseSummary, GoTokenKind, GoWhitespacePresence,
};

/// Parser-side Go node kind schema projected into this provider's [`Node`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoNodeSchema(pub(super) GoNodeKind);

/// Parser-side Go field schema projected into this provider's [`Role`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoFieldSchema(pub(super) GoField);

/// Parser-side Go token schema projected into this provider's [`Token`] vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GoTokenSchema(pub(super) GoTokenKind);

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

/// Exhaustive compile-time projection from all 106 [`GoNodeKind`] variants to [`Node`].
macro_rules! map_go_node_kind {
    ($kind:expr) => {
        match $kind {
            GoNodeKind::ArgumentList => Node::ArgumentList,
            GoNodeKind::ArrayType => Node::ArrayType,
            GoNodeKind::AssignmentStatement => Node::AssignmentStatement,
            GoNodeKind::BinaryExpression => Node::BinaryExpression,
            GoNodeKind::BlankIdentifier => Node::BlankIdentifier,
            GoNodeKind::Block => Node::Block,
            GoNodeKind::BreakStatement => Node::BreakStatement,
            GoNodeKind::CallExpression => Node::CallExpression,
            GoNodeKind::ChannelType => Node::ChannelType,
            GoNodeKind::CommunicationCase => Node::CommunicationCase,
            GoNodeKind::CompositeLiteral => Node::CompositeLiteral,
            GoNodeKind::ConstDeclaration => Node::ConstDeclaration,
            GoNodeKind::ConstSpec => Node::ConstSpec,
            GoNodeKind::ContinueStatement => Node::ContinueStatement,
            GoNodeKind::DecStatement => Node::DecStatement,
            GoNodeKind::DefaultCase => Node::DefaultCase,
            GoNodeKind::DeferStatement => Node::DeferStatement,
            GoNodeKind::Dot => Node::Dot,
            GoNodeKind::EmptyStatement => Node::EmptyStatement,
            GoNodeKind::EscapeSequence => Node::EscapeSequence,
            GoNodeKind::ExpressionCase => Node::ExpressionCase,
            GoNodeKind::ExpressionList => Node::ExpressionList,
            GoNodeKind::ExpressionStatement => Node::ExpressionStatement,
            GoNodeKind::ExpressionSwitchStatement => Node::ExpressionSwitchStatement,
            GoNodeKind::FallthroughStatement => Node::FallthroughStatement,
            GoNodeKind::False => Node::False,
            GoNodeKind::FieldDeclaration => Node::FieldDeclaration,
            GoNodeKind::FieldDeclarationList => Node::FieldDeclarationList,
            GoNodeKind::FieldIdentifier => Node::FieldIdentifier,
            GoNodeKind::FloatLiteral => Node::FloatLiteral,
            GoNodeKind::ForClause => Node::ForClause,
            GoNodeKind::ForStatement => Node::ForStatement,
            GoNodeKind::FuncLiteral => Node::FuncLiteral,
            GoNodeKind::FunctionDeclaration => Node::FunctionDeclaration,
            GoNodeKind::FunctionType => Node::FunctionType,
            GoNodeKind::GenericType => Node::GenericType,
            GoNodeKind::GoStatement => Node::GoStatement,
            GoNodeKind::GotoStatement => Node::GotoStatement,
            GoNodeKind::Identifier => Node::Identifier,
            GoNodeKind::IfStatement => Node::IfStatement,
            GoNodeKind::ImaginaryLiteral => Node::ImaginaryLiteral,
            GoNodeKind::ImplicitLengthArrayType => Node::ImplicitLengthArrayType,
            GoNodeKind::ImportDeclaration => Node::ImportDeclaration,
            GoNodeKind::ImportSpec => Node::ImportSpec,
            GoNodeKind::ImportSpecList => Node::ImportSpecList,
            GoNodeKind::IncStatement => Node::IncStatement,
            GoNodeKind::IndexExpression => Node::IndexExpression,
            GoNodeKind::IntLiteral => Node::IntLiteral,
            GoNodeKind::InterfaceType => Node::InterfaceType,
            GoNodeKind::InterpretedStringLiteral => Node::InterpretedStringLiteral,
            GoNodeKind::InterpretedStringLiteralContent => Node::InterpretedStringLiteralContent,
            GoNodeKind::Iota => Node::Iota,
            GoNodeKind::KeyedElement => Node::KeyedElement,
            GoNodeKind::LabelName => Node::LabelName,
            GoNodeKind::LabeledStatement => Node::LabeledStatement,
            GoNodeKind::LiteralElement => Node::LiteralElement,
            GoNodeKind::LiteralValue => Node::LiteralValue,
            GoNodeKind::MapType => Node::MapType,
            GoNodeKind::MethodDeclaration => Node::MethodDeclaration,
            GoNodeKind::MethodElem => Node::MethodElem,
            GoNodeKind::NegatedType => Node::NegatedType,
            GoNodeKind::Nil => Node::Nil,
            GoNodeKind::PackageClause => Node::PackageClause,
            GoNodeKind::PackageIdentifier => Node::PackageIdentifier,
            GoNodeKind::ParameterDeclaration => Node::ParameterDeclaration,
            GoNodeKind::ParameterList => Node::ParameterList,
            GoNodeKind::ParenthesizedExpression => Node::ParenthesizedExpression,
            GoNodeKind::ParenthesizedType => Node::ParenthesizedType,
            GoNodeKind::PointerType => Node::PointerType,
            GoNodeKind::QualifiedType => Node::QualifiedType,
            GoNodeKind::RangeClause => Node::RangeClause,
            GoNodeKind::RawStringLiteral => Node::RawStringLiteral,
            GoNodeKind::RawStringLiteralContent => Node::RawStringLiteralContent,
            GoNodeKind::ReceiveStatement => Node::ReceiveStatement,
            GoNodeKind::ReturnStatement => Node::ReturnStatement,
            GoNodeKind::RuneLiteral => Node::RuneLiteral,
            GoNodeKind::SelectStatement => Node::SelectStatement,
            GoNodeKind::SelectorExpression => Node::SelectorExpression,
            GoNodeKind::SendStatement => Node::SendStatement,
            GoNodeKind::ShortVarDeclaration => Node::ShortVarDeclaration,
            GoNodeKind::SliceExpression => Node::SliceExpression,
            GoNodeKind::SliceType => Node::SliceType,
            GoNodeKind::SourceFile => Node::SourceFile,
            GoNodeKind::StatementList => Node::StatementList,
            GoNodeKind::StructType => Node::StructType,
            GoNodeKind::True => Node::True,
            GoNodeKind::TypeAlias => Node::TypeAlias,
            GoNodeKind::TypeArguments => Node::TypeArguments,
            GoNodeKind::TypeAssertionExpression => Node::TypeAssertionExpression,
            GoNodeKind::TypeCase => Node::TypeCase,
            GoNodeKind::TypeConstraint => Node::TypeConstraint,
            GoNodeKind::TypeConversionExpression => Node::TypeConversionExpression,
            GoNodeKind::TypeDeclaration => Node::TypeDeclaration,
            GoNodeKind::TypeElem => Node::TypeElem,
            GoNodeKind::TypeIdentifier => Node::TypeIdentifier,
            GoNodeKind::TypeInstantiationExpression => Node::TypeInstantiationExpression,
            GoNodeKind::TypeParameterDeclaration => Node::TypeParameterDeclaration,
            GoNodeKind::TypeParameterList => Node::TypeParameterList,
            GoNodeKind::TypeSpec => Node::TypeSpec,
            GoNodeKind::TypeSwitchStatement => Node::TypeSwitchStatement,
            GoNodeKind::UnaryExpression => Node::UnaryExpression,
            GoNodeKind::VarDeclaration => Node::VarDeclaration,
            GoNodeKind::VarSpec => Node::VarSpec,
            GoNodeKind::VarSpecList => Node::VarSpecList,
            GoNodeKind::VariadicArgument => Node::VariadicArgument,
            GoNodeKind::VariadicParameterDeclaration => Node::VariadicParameterDeclaration,
        }
    };
}

/// Map a standalone [`GoNodeKind`] exhaustively onto this provider's [`Node`] vocabulary.
#[inline]
pub(super) const fn go_node_to_node(kind: GoNodeKind) -> Node {
    map_go_node_kind!(kind)
}

/// Map a standalone [`GoField`] exhaustively onto this provider's [`Role`] vocabulary.
#[inline]
pub(super) const fn go_field_to_role(field: GoField) -> Role {
    match field {
        GoField::None => Role::None,
        GoField::Alias => Role::Alias,
        GoField::Alternative => Role::Alternative,
        GoField::Arguments => Role::Arguments,
        GoField::Body => Role::Body,
        GoField::Capacity => Role::Capacity,
        GoField::Channel => Role::Channel,
        GoField::Communication => Role::Communication,
        GoField::Condition => Role::Condition,
        GoField::Consequence => Role::Consequence,
        GoField::Element => Role::Element,
        GoField::End => Role::End,
        GoField::Field => Role::Field,
        GoField::Function => Role::Function,
        GoField::Index => Role::Index,
        GoField::Initializer => Role::Initializer,
        GoField::Key => Role::Key,
        GoField::Label => Role::Label,
        GoField::Left => Role::Left,
        GoField::Length => Role::Length,
        GoField::Name => Role::Name,
        GoField::Operand => Role::Operand,
        GoField::Operator => Role::Operator,
        GoField::Package => Role::Package,
        GoField::Parameters => Role::Parameters,
        GoField::Path => Role::Path,
        GoField::Receiver => Role::Receiver,
        GoField::Result => Role::Result,
        GoField::Right => Role::Right,
        GoField::Start => Role::Start,
        GoField::Tag => Role::Tag,
        GoField::Type => Role::Type,
        GoField::TypeArguments => Role::TypeArguments,
        GoField::TypeParameters => Role::TypeParameters,
        GoField::Update => Role::Update,
        GoField::Value => Role::Value,
    }
}

/// Map a standalone [`GoTokenKind`] exhaustively onto this provider's [`Token`] vocabulary.
#[inline]
pub(super) const fn go_token_to_token(tok: GoTokenKind) -> Token {
    match tok {
        GoTokenKind::Comment => Token::Comment,
        GoTokenKind::Add => Token::Add,
        GoTokenKind::Sub => Token::Sub,
        GoTokenKind::Mul => Token::Mul,
        GoTokenKind::Quo => Token::Quo,
        GoTokenKind::Rem => Token::Rem,
        GoTokenKind::And => Token::And,
        GoTokenKind::Or => Token::Or,
        GoTokenKind::Xor => Token::Xor,
        GoTokenKind::Shl => Token::Shl,
        GoTokenKind::Shr => Token::Shr,
        GoTokenKind::AndNot => Token::AndNot,
        GoTokenKind::AddAssign => Token::AddAssign,
        GoTokenKind::SubAssign => Token::SubAssign,
        GoTokenKind::MulAssign => Token::MulAssign,
        GoTokenKind::QuoAssign => Token::QuoAssign,
        GoTokenKind::RemAssign => Token::RemAssign,
        GoTokenKind::AndAssign => Token::AndAssign,
        GoTokenKind::OrAssign => Token::OrAssign,
        GoTokenKind::XorAssign => Token::XorAssign,
        GoTokenKind::ShlAssign => Token::ShlAssign,
        GoTokenKind::ShrAssign => Token::ShrAssign,
        GoTokenKind::AndNotAssign => Token::AndNotAssign,
        GoTokenKind::Land => Token::Land,
        GoTokenKind::Lor => Token::Lor,
        GoTokenKind::Arrow => Token::Arrow,
        GoTokenKind::Inc => Token::Inc,
        GoTokenKind::Dec => Token::Dec,
        GoTokenKind::Eql => Token::Eql,
        GoTokenKind::Lss => Token::Lss,
        GoTokenKind::Gtr => Token::Gtr,
        GoTokenKind::Assign => Token::Assign,
        GoTokenKind::Not => Token::Not,
        GoTokenKind::Neq => Token::Neq,
        GoTokenKind::Leq => Token::Leq,
        GoTokenKind::Geq => Token::Geq,
        GoTokenKind::Define => Token::Define,
        GoTokenKind::Ellipsis => Token::Ellipsis,
        GoTokenKind::Lparen => Token::Lparen,
        GoTokenKind::Lbrack => Token::Lbrack,
        GoTokenKind::Lbrace => Token::Lbrace,
        GoTokenKind::Comma => Token::Comma,
        GoTokenKind::Period => Token::Period,
        GoTokenKind::Rparen => Token::Rparen,
        GoTokenKind::Rbrack => Token::Rbrack,
        GoTokenKind::Rbrace => Token::Rbrace,
        GoTokenKind::Semicolon => Token::Semicolon,
        GoTokenKind::Colon => Token::Colon,
        GoTokenKind::Tilde => Token::Tilde,
        GoTokenKind::DoubleQuote => Token::DoubleQuote,
        GoTokenKind::Backtick => Token::Backtick,
        GoTokenKind::Break => Token::Break,
        GoTokenKind::Case => Token::Case,
        GoTokenKind::Chan => Token::Chan,
        GoTokenKind::Const => Token::Const,
        GoTokenKind::Continue => Token::Continue,
        GoTokenKind::Default => Token::Default,
        GoTokenKind::Defer => Token::Defer,
        GoTokenKind::Else => Token::Else,
        GoTokenKind::Fallthrough => Token::Fallthrough,
        GoTokenKind::For => Token::For,
        GoTokenKind::Func => Token::Func,
        GoTokenKind::Go => Token::Go,
        GoTokenKind::Goto => Token::Goto,
        GoTokenKind::If => Token::If,
        GoTokenKind::Import => Token::Import,
        GoTokenKind::Interface => Token::Interface,
        GoTokenKind::Map => Token::Map,
        GoTokenKind::Package => Token::Package,
        GoTokenKind::Range => Token::Range,
        GoTokenKind::Return => Token::Return,
        GoTokenKind::Select => Token::Select,
        GoTokenKind::Struct => Token::Struct,
        GoTokenKind::Switch => Token::Switch,
        GoTokenKind::Type => Token::Type,
        GoTokenKind::Var => Token::Var,
    }
}

/// Convert a [`GoNodeKind`] directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(kind: GoNodeKind) -> KindBits {
    syntax_types::kind_bits(Kind::Node(Node::from(GoNodeSchema(kind))))
}

/// Convert a [`GoField`] directly to its Ryo [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(field: GoField) -> FieldCode {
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
pub(super) fn flat_operator_tag(kind: GoNodeKind, op: GoOperator) -> OperatorTag {
    if kind == GoNodeKind::ReceiveStatement {
        return OperatorTag::Absent;
    }
    match op {
        GoOperator::Token(tok) => OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(
            Token::from(GoTokenSchema(tok)),
        ))),
        GoOperator::None => OperatorTag::Absent,
    }
}

/// Build [`NodeFacts`] for a fetched flat Go AST node at preorder index `idx`.
#[inline]
pub(super) fn flat_node_facts(
    operators: &[GoOperator],
    idx: usize,
    flat: FlatNode<GoNodeKind, GoField>,
) -> NodeFacts {
    let op = match operators.get(idx) {
        Some(&found) => found,
        None => GoOperator::None,
    };
    NodeFacts {
        kind: flat_kind_bits(flat.kind()),
        field: flat_field_code(flat.field()),
        tag: flat_operator_tag(flat.kind(), op),
        span: flat_span(flat),
    }
}

/// Materialize the Ryo [`KindMask`] from a [`GoParseSummary`]'s 128-bit token mask.
pub(super) fn build_token_mask(summary: GoParseSummary) -> KindMask {
    let mut mask = KindMask::EMPTY;
    if summary.whitespace == GoWhitespacePresence::Present {
        mask.extend([syntax_types::kind_bits(Kind::Extra(Extra::Whitespace))]);
    }
    let mut remaining = u128::from(summary.tokens);
    while remaining != 0_u128 {
        let shift = remaining.trailing_zeros();
        if let Ok(idx) = usize::try_from(shift)
            && let Some(&go_tok) = GoTokenKind::ALL.get(idx)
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
pub(super) const fn flat_is_leaf(kind: GoNodeKind) -> Flag {
    match kind.is_leaf() {
        GoFlag::Yes => Flag::Raised,
        GoFlag::No => Flag::Lowered,
    }
}

/// Precompute the binding-walk action for Go declaration and expression productions.
const fn binding_decl_or_expr_action(kind: GoNodeKind) -> BindingNodeAction {
    if matches!(kind, GoNodeKind::SelectorExpression) {
        return BindingNodeAction::Selector;
    }
    if matches!(kind, GoNodeKind::ParenthesizedExpression) {
        return BindingNodeAction::Paren;
    }
    if matches!(kind, GoNodeKind::QualifiedType) {
        return BindingNodeAction::QualifiedType;
    }
    if matches!(kind, GoNodeKind::ShortVarDeclaration) {
        return BindingNodeAction::ShortVar;
    }
    if matches!(kind, GoNodeKind::RangeClause | GoNodeKind::ReceiveStatement) {
        return BindingNodeAction::RangeOrReceive;
    }
    if matches!(kind, GoNodeKind::AssignmentStatement) {
        return BindingNodeAction::Assign;
    }
    if matches!(kind, GoNodeKind::IncStatement | GoNodeKind::DecStatement) {
        return BindingNodeAction::IncDec;
    }
    if matches!(kind, GoNodeKind::VarSpec) {
        return BindingNodeAction::VarSpec;
    }
    if matches!(kind, GoNodeKind::ConstSpec) {
        return BindingNodeAction::ConstSpec;
    }
    if matches!(kind, GoNodeKind::TypeSpec | GoNodeKind::TypeAlias) {
        return BindingNodeAction::TypeSpec;
    }
    if matches!(kind, GoNodeKind::CompositeLiteral) {
        return BindingNodeAction::CompositeLiteral;
    }
    if matches!(kind, GoNodeKind::FieldDeclaration) {
        return BindingNodeAction::FieldDecl;
    }
    BindingNodeAction::Children
}

/// Precompute the O(1) binding-walk dispatch action for a concrete [`GoNodeKind`].
#[inline]
pub(super) const fn binding_action_of(kind: GoNodeKind) -> BindingNodeAction {
    if matches!(kind, GoNodeKind::Identifier) {
        return BindingNodeAction::Ident;
    }
    if matches!(kind, GoNodeKind::TypeIdentifier) {
        return BindingNodeAction::TypeIdent;
    }
    if matches!(kind.is_leaf(), GoFlag::Yes)
        || matches!(
            kind,
            GoNodeKind::InterpretedStringLiteral
                | GoNodeKind::RawStringLiteral
                | GoNodeKind::ImportDeclaration
                | GoNodeKind::PackageClause
                | GoNodeKind::BreakStatement
                | GoNodeKind::ContinueStatement
                | GoNodeKind::GotoStatement
        )
    {
        return BindingNodeAction::Skip;
    }
    if matches!(
        kind,
        GoNodeKind::FunctionDeclaration | GoNodeKind::MethodDeclaration | GoNodeKind::FuncLiteral
    ) {
        return BindingNodeAction::Callable;
    }
    if matches!(
        kind,
        GoNodeKind::Block
            | GoNodeKind::IfStatement
            | GoNodeKind::ForStatement
            | GoNodeKind::ExpressionSwitchStatement
            | GoNodeKind::SelectStatement
            | GoNodeKind::ExpressionCase
            | GoNodeKind::TypeCase
            | GoNodeKind::DefaultCase
            | GoNodeKind::CommunicationCase
    ) {
        return BindingNodeAction::BlockScope;
    }
    if matches!(kind, GoNodeKind::TypeSwitchStatement) {
        return BindingNodeAction::TypeSwitch;
    }
    binding_decl_or_expr_action(kind)
}

/// Borrow source text slice covered by `flat`.
#[inline]
pub(super) fn flat_text(flat: FlatNode<GoNodeKind, GoField>, source: SourceText<'_>) -> &str {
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
    parent: GoNode,
    field: GoField,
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
pub(super) fn first_child(nodes: &[FlatNode<GoNodeKind, GoField>], parent: GoNode) -> NodeSlot {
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
    nodes: &[FlatNode<GoNodeKind, GoField>],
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
pub(super) fn flat_span(flat: FlatNode<GoNodeKind, GoField>) -> ByteSpan {
    ByteSpan {
        start: Offset::from(u32::from(flat.start())),
        end: Offset::from(u32::from(flat.end())),
    }
}

/// Resolve a `GoNode` handle to its validated flat node, failing loudly on out-of-bounds indices.
#[inline]
pub(super) fn require_node(
    nodes: &[FlatNode<GoNodeKind, GoField>],
    node: GoNode,
    root_node: FlatNode<GoNodeKind, GoField>,
) -> FlatNode<GoNodeKind, GoField> {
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
pub(super) fn node_span(nodes: &[FlatNode<GoNodeKind, GoField>], node: GoNode) -> ByteSpan {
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
