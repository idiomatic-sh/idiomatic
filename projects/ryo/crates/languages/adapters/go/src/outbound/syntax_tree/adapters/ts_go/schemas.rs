//! Pure-Rust Go vocabulary encoding, flat-node helpers, and checked coordinate conversions.

use super::types::{
    BindingNodeAction, DecodedNodeKind, FlatGoNode, GoNode, LexKind, NodeSlot, OpLookup, SourceText,
};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, OperatorTag};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};

/// Checked coordinate conversion failure when a byte offset plus BOM exceeds `u32::MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OffsetOverflow;

/// Convert a `u32` preorder index or byte offset into `usize` without `as`.
#[inline]
pub(super) fn u32_to_usize(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// Convert a `usize` index or length into `u32` saturating at `u32::MAX` without `as`.
#[inline]
pub(super) fn usize_to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Encode a Go AST [`Node`] into a compact 1-byte raw discriminant (`0..Node::COUNT`).
#[inline]
pub(super) fn encode_node(node: Node) -> u8 {
    let bits = u16::from(syntax_types::kind_bits(Kind::Node(node)));
    u8::try_from(bits).unwrap_or(u8::MAX)
}

/// Decode a compact 1-byte raw discriminant back to its Go AST [`Node`].
#[inline]
pub(super) fn decode_node(raw: u8) -> DecodedNodeKind {
    match Node::from_repr(u16::from(raw)) {
        Some(node) => DecodedNodeKind::Known(node),
        None => DecodedNodeKind::Unknown,
    }
}

/// Convert a packed 1-byte `Node` tag directly to its Ryo [`KindBits`].
#[inline]
pub(super) fn flat_kind_bits(raw: u8) -> KindBits {
    match decode_node(raw) {
        DecodedNodeKind::Known(node) => syntax_types::kind_bits(Kind::Node(node)),
        DecodedNodeKind::Unknown => syntax_types::kind_bits(Kind::Extra(Extra::Error)),
    }
}

/// Encode a Go structural [`Role`] into a compact 1-byte raw discriminant (`0..Role::COUNT`).
#[inline]
pub(super) fn encode_role(role: Role) -> u8 {
    let code = FieldCode::from(role).0;
    u8::try_from(code).unwrap_or(0_u8)
}

/// Decode a compact 1-byte raw role discriminant directly to [`FieldCode`].
#[inline]
pub(super) fn flat_field_code(raw: u8) -> FieldCode {
    FieldCode(u16::from(raw))
}

/// Encode an optional operator [`Token`] into a compact 1-byte raw tag (`0` = absent).
#[inline]
pub(super) fn encode_op(tok: Token) -> u8 {
    let base = u16::from(syntax_types::kind_bits(Kind::Token(Token::Comment)));
    let code = u16::from(syntax_types::kind_bits(Kind::Token(tok)));
    let offset = code.saturating_sub(base).saturating_add(1_u16);
    u8::try_from(offset).unwrap_or(0_u8)
}

/// Decode a compact 1-byte operator raw tag back to [`OpLookup`].
#[inline]
pub(super) fn decode_op(raw: u8) -> OpLookup {
    if raw == 0_u8 {
        return OpLookup::Absent;
    }
    let idx = u16::from(raw.saturating_sub(1_u8));
    match Token::from_repr(idx) {
        Some(tok) => OpLookup::Present(tok),
        None => OpLookup::Absent,
    }
}

/// Resolve the Ryo [`OperatorTag`] carried by a [`FlatGoNode`] in O(1).
#[inline]
pub(super) fn flat_operator_tag(flat: FlatGoNode) -> OperatorTag {
    if flat.op_raw == 0_u8 {
        return OperatorTag::Absent;
    }
    let DecodedNodeKind::Known(node) = decode_node(flat.kind_raw) else {
        return OperatorTag::Absent;
    };
    if node == Node::ReceiveStatement {
        return OperatorTag::Absent;
    }
    match decode_op(flat.op_raw) {
        OpLookup::Present(tok) => OperatorTag::Kind(syntax_types::kind_bits(Kind::Token(tok))),
        OpLookup::Absent => OperatorTag::Absent,
    }
}

/// Map a lexical token kind to its vocabulary [`Token`], if it is a direct anonymous token.
#[inline]
pub(super) const fn lex_to_token(kind: LexKind) -> OpLookup {
    match kind {
        LexKind::Add => OpLookup::Present(Token::Add),
        LexKind::Sub => OpLookup::Present(Token::Sub),
        LexKind::Mul => OpLookup::Present(Token::Mul),
        LexKind::Quo => OpLookup::Present(Token::Quo),
        LexKind::Rem => OpLookup::Present(Token::Rem),
        LexKind::And => OpLookup::Present(Token::And),
        LexKind::Or => OpLookup::Present(Token::Or),
        LexKind::Xor => OpLookup::Present(Token::Xor),
        LexKind::Shl => OpLookup::Present(Token::Shl),
        LexKind::Shr => OpLookup::Present(Token::Shr),
        LexKind::AndNot => OpLookup::Present(Token::AndNot),
        LexKind::AddAssign => OpLookup::Present(Token::AddAssign),
        LexKind::SubAssign => OpLookup::Present(Token::SubAssign),
        LexKind::MulAssign => OpLookup::Present(Token::MulAssign),
        LexKind::QuoAssign => OpLookup::Present(Token::QuoAssign),
        LexKind::RemAssign => OpLookup::Present(Token::RemAssign),
        LexKind::AndAssign => OpLookup::Present(Token::AndAssign),
        LexKind::OrAssign => OpLookup::Present(Token::OrAssign),
        LexKind::XorAssign => OpLookup::Present(Token::XorAssign),
        LexKind::ShlAssign => OpLookup::Present(Token::ShlAssign),
        LexKind::ShrAssign => OpLookup::Present(Token::ShrAssign),
        LexKind::AndNotAssign => OpLookup::Present(Token::AndNotAssign),
        LexKind::Land => OpLookup::Present(Token::Land),
        LexKind::Lor => OpLookup::Present(Token::Lor),
        LexKind::Arrow => OpLookup::Present(Token::Arrow),
        LexKind::Inc => OpLookup::Present(Token::Inc),
        LexKind::Dec => OpLookup::Present(Token::Dec),
        LexKind::Eql => OpLookup::Present(Token::Eql),
        LexKind::Lss => OpLookup::Present(Token::Lss),
        LexKind::Gtr => OpLookup::Present(Token::Gtr),
        LexKind::Assign => OpLookup::Present(Token::Assign),
        LexKind::Not => OpLookup::Present(Token::Not),
        LexKind::Neq => OpLookup::Present(Token::Neq),
        LexKind::Leq => OpLookup::Present(Token::Leq),
        LexKind::Geq => OpLookup::Present(Token::Geq),
        LexKind::Define => OpLookup::Present(Token::Define),
        LexKind::Ellipsis => OpLookup::Present(Token::Ellipsis),
        LexKind::Lparen => OpLookup::Present(Token::Lparen),
        LexKind::Lbrack => OpLookup::Present(Token::Lbrack),
        LexKind::Lbrace => OpLookup::Present(Token::Lbrace),
        LexKind::Comma => OpLookup::Present(Token::Comma),
        LexKind::Period => OpLookup::Present(Token::Period),
        LexKind::Rparen => OpLookup::Present(Token::Rparen),
        LexKind::Rbrack => OpLookup::Present(Token::Rbrack),
        LexKind::Rbrace => OpLookup::Present(Token::Rbrace),
        LexKind::Semi => OpLookup::Present(Token::Semicolon),
        LexKind::Colon => OpLookup::Present(Token::Colon),
        LexKind::Tilde => OpLookup::Present(Token::Tilde),
        LexKind::KwBreak => OpLookup::Present(Token::Break),
        LexKind::KwCase => OpLookup::Present(Token::Case),
        LexKind::KwChan => OpLookup::Present(Token::Chan),
        LexKind::KwConst => OpLookup::Present(Token::Const),
        LexKind::KwContinue => OpLookup::Present(Token::Continue),
        LexKind::KwDefault => OpLookup::Present(Token::Default),
        LexKind::KwDefer => OpLookup::Present(Token::Defer),
        LexKind::KwElse => OpLookup::Present(Token::Else),
        LexKind::KwFallthrough => OpLookup::Present(Token::Fallthrough),
        LexKind::KwFor => OpLookup::Present(Token::For),
        LexKind::KwFunc => OpLookup::Present(Token::Func),
        LexKind::KwGo => OpLookup::Present(Token::Go),
        LexKind::KwGoto => OpLookup::Present(Token::Goto),
        LexKind::KwIf => OpLookup::Present(Token::If),
        LexKind::KwImport => OpLookup::Present(Token::Import),
        LexKind::KwInterface => OpLookup::Present(Token::Interface),
        LexKind::KwMap => OpLookup::Present(Token::Map),
        LexKind::KwPackage => OpLookup::Present(Token::Package),
        LexKind::KwRange => OpLookup::Present(Token::Range),
        LexKind::KwReturn => OpLookup::Present(Token::Return),
        LexKind::KwSelect => OpLookup::Present(Token::Select),
        LexKind::KwStruct => OpLookup::Present(Token::Struct),
        LexKind::KwSwitch => OpLookup::Present(Token::Switch),
        LexKind::KwType => OpLookup::Present(Token::Type),
        LexKind::KwVar => OpLookup::Present(Token::Var),
        LexKind::Eof
        | LexKind::AsiSemi
        | LexKind::Ident
        | LexKind::IntLit
        | LexKind::FloatLit
        | LexKind::ImagLit
        | LexKind::RuneLit
        | LexKind::StringLit
        | LexKind::RawStringLit => OpLookup::Absent,
    }
}

/// Whether `node` is guaranteed to have zero direct named child productions.
pub(super) const fn is_leaf_node(node: Node) -> Flag {
    if matches!(
        node,
        Node::BlankIdentifier
            | Node::Dot
            | Node::EmptyStatement
            | Node::EscapeSequence
            | Node::FallthroughStatement
            | Node::False
            | Node::FieldIdentifier
            | Node::FloatLiteral
            | Node::Identifier
            | Node::ImaginaryLiteral
            | Node::IntLiteral
            | Node::InterpretedStringLiteralContent
            | Node::Iota
            | Node::LabelName
            | Node::Nil
            | Node::PackageIdentifier
            | Node::RawStringLiteralContent
            | Node::RuneLiteral
            | Node::True
            | Node::TypeIdentifier
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether the packed `FlatGoNode` kind is guaranteed leaf.
#[inline]
pub(super) fn flat_is_leaf(raw: u8) -> Flag {
    match decode_node(raw) {
        DecodedNodeKind::Known(node) => is_leaf_node(node),
        DecodedNodeKind::Unknown => Flag::Raised,
    }
}

/// Precompute the binding-walk action for Go declaration and expression productions.
const fn binding_decl_or_expr_action(node: Node) -> BindingNodeAction {
    if matches!(node, Node::SelectorExpression) {
        return BindingNodeAction::Selector;
    }
    if matches!(node, Node::ParenthesizedExpression) {
        return BindingNodeAction::Paren;
    }
    if matches!(node, Node::QualifiedType) {
        return BindingNodeAction::QualifiedType;
    }
    if matches!(node, Node::ShortVarDeclaration) {
        return BindingNodeAction::ShortVar;
    }
    if matches!(node, Node::RangeClause | Node::ReceiveStatement) {
        return BindingNodeAction::RangeOrReceive;
    }
    if matches!(node, Node::AssignmentStatement) {
        return BindingNodeAction::Assign;
    }
    if matches!(node, Node::IncStatement | Node::DecStatement) {
        return BindingNodeAction::IncDec;
    }
    if matches!(node, Node::VarSpec) {
        return BindingNodeAction::VarSpec;
    }
    if matches!(node, Node::ConstSpec) {
        return BindingNodeAction::ConstSpec;
    }
    if matches!(node, Node::TypeSpec | Node::TypeAlias) {
        return BindingNodeAction::TypeSpec;
    }
    if matches!(node, Node::CompositeLiteral) {
        return BindingNodeAction::CompositeLiteral;
    }
    if matches!(node, Node::FieldDeclaration) {
        return BindingNodeAction::FieldDecl;
    }
    BindingNodeAction::Children
}

/// Precompute the O(1) binding-walk dispatch action for a concrete Go [`Node`].
#[inline]
pub(super) const fn binding_action_of(node: Node) -> BindingNodeAction {
    if matches!(node, Node::Identifier) {
        return BindingNodeAction::Ident;
    }
    if matches!(node, Node::TypeIdentifier) {
        return BindingNodeAction::TypeIdent;
    }
    if matches!(is_leaf_node(node), Flag::Raised)
        || matches!(
            node,
            Node::InterpretedStringLiteral
                | Node::RawStringLiteral
                | Node::ImportDeclaration
                | Node::PackageClause
                | Node::BreakStatement
                | Node::ContinueStatement
                | Node::GotoStatement
        )
    {
        return BindingNodeAction::Skip;
    }
    if matches!(
        node,
        Node::FunctionDeclaration | Node::MethodDeclaration | Node::FuncLiteral
    ) {
        return BindingNodeAction::Callable;
    }
    if matches!(
        node,
        Node::Block
            | Node::IfStatement
            | Node::ForStatement
            | Node::ExpressionSwitchStatement
            | Node::SelectStatement
            | Node::ExpressionCase
            | Node::TypeCase
            | Node::DefaultCase
            | Node::CommunicationCase
    ) {
        return BindingNodeAction::BlockScope;
    }
    if matches!(node, Node::TypeSwitchStatement) {
        return BindingNodeAction::TypeSwitch;
    }
    binding_decl_or_expr_action(node)
}

/// Borrow source text slice covered by `flat`.
#[inline]
pub(super) fn flat_text(flat: FlatGoNode, source: SourceText<'_>) -> &str {
    let Some(text) = source
        .0
        .get(u32_to_usize(flat.start)..u32_to_usize(flat.end))
    else {
        return "";
    };
    text
}

/// Look up the first direct child of `parent` whose field matches `role`.
#[inline]
pub(super) fn child_by_role(nodes: &[FlatGoNode], parent: GoNode, role: Role) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let target = encode_role(role);
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < pflat.subtree_end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.field_raw == target {
            return NodeSlot::Present(GoNode(idx));
        }
        idx = cflat.subtree_end;
    }
    NodeSlot::Absent
}

/// Look up the first direct child of `parent` regardless of field role.
#[inline]
pub(super) fn first_child(nodes: &[FlatGoNode], parent: GoNode) -> NodeSlot {
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return NodeSlot::Absent;
    };
    let child_idx = parent.0.saturating_add(1_u32);
    if child_idx < pflat.subtree_end {
        NodeSlot::Present(GoNode(child_idx))
    } else {
        NodeSlot::Absent
    }
}

/// Find the unique direct child of `parent` with matching `field` code.
#[inline]
pub(super) fn find_field_child(
    nodes: &[FlatGoNode],
    parent: GoNode,
    field: FieldCode,
) -> FieldChild<GoNode> {
    let Ok(target) = u8::try_from(field.0) else {
        return FieldChild::Absent;
    };
    let Some(&pflat) = nodes.get(u32_to_usize(parent.0)) else {
        return FieldChild::Absent;
    };
    let mut found = super::types::SingleMatch::Absent;
    let mut idx = parent.0.saturating_add(1_u32);
    while idx < pflat.subtree_end {
        let Some(&cflat) = nodes.get(u32_to_usize(idx)) else {
            break;
        };
        if cflat.field_raw == target {
            match found {
                super::types::SingleMatch::Absent => {
                    found = super::types::SingleMatch::Single(GoNode(idx));
                }
                super::types::SingleMatch::Single(_) => return FieldChild::Multiple,
            }
        }
        idx = cflat.subtree_end;
    }
    match found {
        super::types::SingleMatch::Absent => FieldChild::Absent,
        super::types::SingleMatch::Single(node) => FieldChild::Single(node),
    }
}

/// Validate that the complete original source length (including BOM) fits within `Offset`.
#[inline]
pub(super) fn validate_source_len(total_bytes: usize) -> Result<Offset, WalkError> {
    match u32::try_from(total_bytes) {
        Ok(len) => Ok(Offset::from(len)),
        Err(_) => Err(WalkError::Library),
    }
}

/// Convert a post-BOM `usize` byte offset into a checked BOM-shifted `Offset`.
#[inline]
pub(super) fn checked_offset(byte_pos: usize, bom: Offset) -> Result<Offset, OffsetOverflow> {
    let Ok(local) = u32::try_from(byte_pos) else {
        return Err(OffsetOverflow);
    };
    match u32::from(bom).checked_add(local) {
        Some(total) => Ok(Offset::from(total)),
        None => Err(OffsetOverflow),
    }
}

/// Convert a post-BOM `usize` byte offset into a BOM-shifted `Offset` after `validate_source_len`.
#[inline]
pub(super) fn to_offset(byte_pos: usize, bom: Offset) -> Offset {
    if let Ok(offset) = checked_offset(byte_pos, bom) {
        offset
    } else {
        let max_local = usize::try_from(u32::MAX - u32::from(bom)).unwrap_or(0_usize);
        assert!(
            byte_pos <= max_local,
            "Go offset {byte_pos} plus BOM {} exceeded u32::MAX despite open_tree length check",
            u32::from(bom)
        );
        Offset::from(0_u32)
    }
}

/// Convert a `FlatGoNode` byte range into a BOM-shifted `ByteSpan`.
#[inline]
pub(super) fn flat_span(flat: FlatGoNode, bom: Offset) -> ByteSpan {
    let shift = u32::from(bom);
    ByteSpan {
        start: Offset::from(flat.start.saturating_add(shift)),
        end: Offset::from(flat.end.saturating_add(shift)),
    }
}

/// Convert a `GoNode` inside `nodes` into its BOM-shifted `ByteSpan`.
#[inline]
pub(super) fn node_span(nodes: &[FlatGoNode], node: GoNode, bom: Offset) -> ByteSpan {
    nodes.get(u32_to_usize(node.0)).map_or(
        ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
        |&flat| flat_span(flat, bom),
    )
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
