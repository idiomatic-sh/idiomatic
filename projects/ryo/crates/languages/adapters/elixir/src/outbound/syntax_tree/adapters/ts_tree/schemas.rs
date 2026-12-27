//! Pure grammar-table builders, operator extraction, UTF-8 decoding, and comment scanning.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, PARSER_RETAIN_BYTES};
use super::types::{
    ExGrammarTables, ExNode, ExRootNodeId, ExSourceText, ExTreeStorage, ParserSlot,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use rustc_hash::FxHashMap;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, OperatorTag, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, KindBits, Offset};
use std::borrow::Cow;
use strum::IntoEnumIterator as _;
use tree_sitter::{Language, Node as TsNode, Parser, Tree, TreeCursor};

/// Construct empty worker-local parser and scratch storage.
pub(super) const fn new_storage() -> ExTreeStorage {
    ExTreeStorage {
        parser: ParserSlot::Uninitialized,
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Obtain or lazily initialize the reusable `tree-sitter-elixir` parser inside worker storage.
pub(super) fn ensure_parser<'s>(
    storage: &'s mut ExTreeStorage,
    language: &Language,
) -> Result<&'s mut Parser, WalkError> {
    if matches!(storage.parser, ParserSlot::Uninitialized) {
        let mut parser = Parser::new();
        if parser.set_language(language).is_err() {
            return Err(WalkError::Library);
        }
        storage.parser = ParserSlot::Ready(parser);
    }
    match &mut storage.parser {
        ParserSlot::Ready(parser) => Ok(parser),
        ParserSlot::Uninitialized => Err(WalkError::Library),
    }
}

/// Reset parser and bounded scratch buffers between files so worker memory stays capped.
pub(super) fn reset_storage(storage: &mut ExTreeStorage, source_bytes: usize) {
    if source_bytes > PARSER_RETAIN_BYTES {
        storage.parser = ParserSlot::Uninitialized;
    } else if let ParserSlot::Ready(parser) = &mut storage.parser {
        parser.reset();
    } else {
        // Parser was not initialized.
    }
    storage.comments.clear();
    if storage.comments.capacity() > COMMENTS_RETAIN_CAP {
        storage.comments.shrink_to(COMMENTS_RETAIN_CAP);
    }
    storage.diagnostics.clear();
    if storage.diagnostics.capacity() > DIAGNOSTICS_RETAIN_CAP {
        storage.diagnostics.shrink_to(DIAGNOSTICS_RETAIN_CAP);
    }
}

/// Downgrade a populated worker-local comments buffer to an immutable `'ast` slice.
#[inline]
pub(super) fn freeze_comments(buf: &mut Vec<RawComment>) -> &[RawComment] {
    buf.as_slice()
}

/// Decode raw file bytes into UTF-8 (borrowing zero-copy when valid UTF-8).
pub(super) fn readable(source: ByteSlice<'_>) -> Cow<'_, str> {
    String::from_utf8_lossy(<&[u8]>::from(source))
}

/// Convert a `usize` byte offset into a saturating `Offset`.
pub(super) fn to_offset(byte_pos: usize) -> Offset {
    Offset::from(u32::try_from(byte_pos).unwrap_or(u32::MAX))
}

/// Half-open UTF-8 byte span of `raw`, returning `0..source_len` on the root node in O(1).
#[inline]
pub(super) fn node_span(raw: TsNode<'_>, root_id: ExRootNodeId, source_len: Offset) -> ByteSpan {
    if raw.id() == root_id.0 {
        return ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        };
    }
    ByteSpan {
        start: to_offset(raw.start_byte()),
        end: to_offset(raw.end_byte()),
    }
}

/// Cursor-backed collector appending direct AST children with exact O(1) `SiblingEdges`.
pub(super) struct ExChildCollector<'ast, 'a> {
    /// Precomputed grammar lookup tables.
    tables: &'a ExGrammarTables,
    /// Borrowed reusable `tree-sitter` cursor.
    cursor: &'a mut TreeCursor<'ast>,
}

impl<'ast, 'a> ExChildCollector<'ast, 'a> {
    /// Bind a reusable cursor and grammar tables for direct AST child enumeration.
    #[inline]
    pub(super) const fn new(tables: &'a ExGrammarTables, cursor: &'a mut TreeCursor<'ast>) -> Self {
        Self { tables, cursor }
    }

    /// Push direct AST children of `node` with exact O(1) `SiblingEdges`.
    #[inline]
    pub(super) fn push_ast_children(&mut self, node: ExNode<'ast>, out: &mut Vec<ExNode<'ast>>) {
        if self.tables.is_leaf(node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let start = out.len();
        self.cursor.reset(node.raw);
        let child_count = node.raw.child_count();
        if child_count > 0_usize && self.cursor.goto_first_child() {
            for idx in 0_usize..child_count {
                if idx > 0_usize && !self.cursor.goto_next_sibling() {
                    break;
                }
                let child = self.cursor.node();
                if self.tables.is_ast(child.kind_id()) == Flag::Raised {
                    let field_code = self
                        .cursor
                        .field_id()
                        .map_or(FieldCode::NO_FIELD, |raw_id| {
                            self.tables.field_code(raw_id.get())
                        });
                    out.push(ExNode {
                        raw: child,
                        field_code,
                        edges: SiblingEdges::Both,
                    });
                }
            }
        }
        if let Some(slice) = out.get_mut(start..) {
            match slice {
                [] => {}
                [sole] => sole.edges = SiblingEdges::Neither,
                [first, .., last] => {
                    first.edges = SiblingEdges::NoPrev;
                    last.edges = SiblingEdges::NoNext;
                }
            }
        }
    }
}

/// Borrow the source slice spanned by `raw`.
pub(super) fn node_text<'ast>(raw: TsNode<'_>, source: ExSourceText<'ast>) -> &'ast str {
    if let Some(slice) = source.0.get(raw.start_byte()..raw.end_byte()) {
        return slice;
    }
    ""
}

/// Classification of one named `tree-sitter-elixir` symbol.
enum ExNamedMapping {
    /// Concrete AST production.
    Ast(Node),
    /// Named lexical trivia (`comment`).
    Trivia(Token),
    /// Hidden or unmapped symbol.
    Other,
}

/// Map a `tree-sitter-elixir` named symbol spelling to its `Node` variant or trivia `Token`.
fn map_named_node(name: &str, node_by_kebab: &FxHashMap<&'static str, Node>) -> ExNamedMapping {
    if name == "comment" {
        return ExNamedMapping::Trivia(Token::Comment);
    }
    let kebab = name.replace('_', "-");
    if let Some(&node) = node_by_kebab.get(kebab.as_str()) {
        ExNamedMapping::Ast(node)
    } else {
        ExNamedMapping::Other
    }
}

/// Map an unnamed `tree-sitter-elixir` token spelling to its `Token` variant.
fn map_unnamed_token(spelling: &str) -> Token {
    match spelling {
        "do" => Token::KwDo,
        "end" => Token::KwEnd,
        "fn" => Token::KwFn,
        "after" => Token::KwAfter,
        "catch" => Token::KwCatch,
        "else" => Token::KwElse,
        "rescue" => Token::KwRescue,
        "true" => Token::KwTrue,
        "false" => Token::KwFalse,
        "nil" => Token::KwNil,
        "|>" => Token::OpPipe,
        "=" => Token::OpMatch,
        "==" => Token::OpEq,
        "!=" => Token::OpNeq,
        "===" => Token::OpStrictEq,
        "!==" => Token::OpStrictNeq,
        "=~" => Token::OpRegexMatch,
        "<" => Token::OpLt,
        ">" => Token::OpGt,
        "<=" => Token::OpLe,
        ">=" => Token::OpGe,
        "&&" => Token::OpAnd,
        "||" => Token::OpOr,
        "&&&" => Token::OpBitAnd,
        "|||" => Token::OpBitOr,
        "^^^" => Token::OpBitXor,
        "~~~" => Token::OpBitNot,
        "and" => Token::OpKwAnd,
        "or" => Token::OpKwOr,
        "not" => Token::OpKwNot,
        "!" => Token::OpBang,
        "in" => Token::OpIn,
        "not in" => Token::OpNotIn,
        "+" => Token::OpPlus,
        "-" => Token::OpMinus,
        "*" => Token::OpStar,
        "/" => Token::OpSlash,
        "**" => Token::OpPower,
        "++" => Token::OpPlusPlus,
        "--" => Token::OpMinusMinus,
        "+++" => Token::OpPlus3,
        "---" => Token::OpMinus3,
        "<>" => Token::OpConcat,
        ".." => Token::OpRange,
        "//" => Token::OpStep,
        "<-" => Token::OpLeftArrow,
        "->" => Token::OpArrow,
        "=>" => Token::OpFatArrow,
        "\\\\" => Token::OpDefault,
        "when" => Token::OpWhen,
        "::" => Token::OpDoubleColon,
        "|" => Token::OpBar,
        "&" => Token::OpAmp,
        "@" => Token::OpAt,
        "^" => Token::OpCaret,
        "." => Token::OpDot,
        "<<<" => Token::OpArrowL3,
        ">>>" => Token::OpArrowR3,
        "<<~" => Token::OpArrowLTilde,
        "~>>" => Token::OpArrowRTilde,
        "<~" => Token::OpLtTilde,
        "~>" => Token::OpTildeGt,
        "<~>" => Token::OpLtTildeGt,
        "<|>" => Token::OpChoice,
        "(" => Token::LParen,
        ")" => Token::RParen,
        "[" => Token::LBracket,
        "]" => Token::RBracket,
        "{" => Token::LBrace,
        "}" => Token::RBrace,
        "<<" => Token::LBitstring,
        ">>" => Token::RBitstring,
        "#{" => Token::InterpStart,
        "%" => Token::Percent,
        "~" => Token::Tilde,
        "," => Token::Comma,
        ";" => Token::Semicolon,
        ":" => Token::Colon,
        "\"" | "\"\"\"" => Token::DoubleQuote,
        "'" | "'''" => Token::SingleQuote,
        _ => Token::PunctLex,
    }
}

/// Whether `node` is guaranteed to have zero child AST productions in `tree-sitter-elixir`.
const fn node_is_leaf(node: Node) -> Flag {
    if matches!(
        node,
        Node::Alias
            | Node::Atom
            | Node::Boolean
            | Node::Char
            | Node::EscapeSequence
            | Node::Float
            | Node::Identifier
            | Node::Integer
            | Node::Keyword
            | Node::Nil
            | Node::OperatorIdentifier
            | Node::QuotedContent
            | Node::SigilModifiers
            | Node::SigilName
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
fn leaf_token_for_node(node: Node, unknown: KindBits) -> KindBits {
    let pairs: &[(Node, Token)] = &[
        (Node::Identifier, Token::IdentifierLex),
        (Node::Alias, Token::AliasLex),
        (Node::Atom, Token::AtomLex),
        (Node::Keyword, Token::KeywordLex),
        (Node::Integer, Token::IntegerLex),
        (Node::Float, Token::FloatLex),
        (Node::Char, Token::CharLex),
        (Node::Boolean, Token::BooleanLex),
        (Node::Nil, Token::NilLex),
        (Node::OperatorIdentifier, Token::OperatorIdentifierLex),
        (Node::QuotedContent, Token::QuotedContentLex),
        (Node::EscapeSequence, Token::EscapeSequenceLex),
        (Node::SigilName, Token::SigilNameLex),
        (Node::SigilModifiers, Token::SigilModifiersLex),
    ];
    for &(target, token) in pairs {
        if target == node {
            return syntax_types::kind_bits(Kind::Token(token));
        }
    }
    unknown
}

/// Build the O(1) kind and field translation tables once from `tree_sitter_elixir::LANGUAGE`.
pub(super) fn build_tables(language: &Language) -> ExGrammarTables {
    let node_by_kebab: FxHashMap<&'static str, Node> = Node::iter()
        .map(|node| (<&'static str>::from(node), node))
        .collect();
    let symbol_count = language.node_kind_count();
    let unknown_kind = syntax_types::kind_bits(Kind::Token(Token::ErrorLex));
    let mut kinds = vec![unknown_kind; symbol_count];
    let mut is_ast_node = vec![Flag::Lowered; symbol_count];
    let mut is_leaf_node = vec![Flag::Lowered; symbol_count];
    let mut leaf_token_kind = vec![unknown_kind; symbol_count];
    let mut is_trivia = vec![Flag::Lowered; symbol_count];

    for sym_idx in 0_usize..symbol_count {
        let Ok(sym_id) = u16::try_from(sym_idx) else {
            break;
        };
        let Some(name) = language.node_kind_for_id(sym_id) else {
            continue;
        };
        if language.node_kind_is_named(sym_id) {
            match map_named_node(name, &node_by_kebab) {
                ExNamedMapping::Ast(node) => {
                    if let Some(slot) = kinds.get_mut(sym_idx) {
                        *slot = syntax_types::kind_bits(Kind::Node(node));
                    }
                    if let Some(slot) = is_ast_node.get_mut(sym_idx) {
                        *slot = Flag::Raised;
                    }
                    if let Some(slot) = is_leaf_node.get_mut(sym_idx) {
                        *slot = node_is_leaf(node);
                    }
                    if let Some(slot) = leaf_token_kind.get_mut(sym_idx) {
                        *slot = leaf_token_for_node(node, unknown_kind);
                    }
                }
                ExNamedMapping::Trivia(tok) => {
                    if let Some(slot) = kinds.get_mut(sym_idx) {
                        *slot = syntax_types::kind_bits(Kind::Token(tok));
                    }
                    if let Some(slot) = is_trivia.get_mut(sym_idx) {
                        *slot = Flag::Raised;
                    }
                }
                ExNamedMapping::Other => {}
            }
        } else {
            let tok = map_unnamed_token(name);
            if let Some(slot) = kinds.get_mut(sym_idx) {
                *slot = syntax_types::kind_bits(Kind::Token(tok));
            }
        }
    }

    let ts_field_count = language.field_count();
    let mut fields = vec![FieldCode::NO_FIELD; ts_field_count + 1_usize];
    let mut ts_field_ids = vec![0_u16; Field::iter().count()];
    for field in Field::iter() {
        if field == Field::None {
            continue;
        }
        let kebab: &'static str = field.into();
        let snake = kebab.replace('-', "_");
        if let Some(ts_id) = language.field_id_for_name(&snake) {
            let raw_id = ts_id.get();
            let code = FieldCode::from(field);
            if let Some(slot) = fields.get_mut(usize::from(raw_id)) {
                *slot = code;
            }
            if let Some(slot) = ts_field_ids.get_mut(usize::from(code.0)) {
                *slot = raw_id;
            }
        }
    }

    ExGrammarTables {
        kinds: kinds.into_boxed_slice(),
        is_ast_node: is_ast_node.into_boxed_slice(),
        is_leaf_node: is_leaf_node.into_boxed_slice(),
        leaf_token_kind: leaf_token_kind.into_boxed_slice(),
        is_trivia: is_trivia.into_boxed_slice(),
        fields: fields.into_boxed_slice(),
        ts_field_ids: ts_field_ids.into_boxed_slice(),
        unknown_kind,
    }
}

/// Result of direct operator lookup on an Elixir production.
#[derive(Clone, Copy)]
pub(super) enum ExOperatorLookup<'ast> {
    /// Production has no direct operator child.
    Absent,
    /// Production owns this direct operator node with its field code.
    Found(TsNode<'ast>, FieldCode),
}

/// Resolve the direct operator token of a `binary_operator`, `unary_operator`, `dot`, or `stab_clause`.
pub(super) fn operator_child<'ast>(
    raw: TsNode<'ast>,
    tables: &ExGrammarTables,
) -> ExOperatorLookup<'ast> {
    if matches!(
        raw.kind(),
        "binary_operator" | "unary_operator" | "dot" | "stab_clause"
    ) {
        let op_id = tables.ts_field_id_for(Field::Operator);
        if let Some(child) = raw.child_by_field_id(op_id) {
            return ExOperatorLookup::Found(child, FieldCode::from(Field::Operator));
        }
    }
    ExOperatorLookup::Absent
}

/// Optional operator vocabulary tag for `NodeFacts::tag`.
pub(super) fn operator_tag(raw: TsNode<'_>, tables: &ExGrammarTables) -> OperatorTag {
    match operator_child(raw, tables) {
        ExOperatorLookup::Absent => OperatorTag::Absent,
        ExOperatorLookup::Found(child, _) => OperatorTag::Kind(tables.kind_bits(child.kind_id())),
    }
}

/// Direct operator token descriptor for `SyntaxTreeServicePort::operator`.
pub(super) fn node_operator(raw: TsNode<'_>, tables: &ExGrammarTables) -> NodeOperator {
    match operator_child(raw, tables) {
        ExOperatorLookup::Absent => NodeOperator::Absent,
        ExOperatorLookup::Found(child, field) => NodeOperator::Present {
            kind: tables.kind_bits(child.kind_id()),
            field,
            span: ByteSpan {
                start: to_offset(child.start_byte()),
                end: to_offset(child.end_byte()),
            },
        },
    }
}

/// Explicit stack for single-pass preorder node traversal.
struct ExNodeStack<'ast> {
    /// Pending nodes in reverse execution order.
    stack: Vec<TsNode<'ast>>,
}

impl<'ast> ExNodeStack<'ast> {
    /// Push all direct children of `node` onto `self.stack` in reverse order.
    fn push_all_children(&mut self, node: TsNode<'ast>) {
        let base = self.stack.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            self.stack.push(child);
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }

    /// Push error-bearing direct children of `node` onto `self.stack` in reverse order.
    fn push_error_children(&mut self, node: TsNode<'ast>) {
        let base = self.stack.len();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            if child.has_error() || child.is_error() || child.is_missing() {
                self.stack.push(child);
            }
        }
        if let Some(pushed) = self.stack.get_mut(base..) {
            pushed.reverse();
        }
    }
}

/// Collect all `# ...` Elixir comments in byte order into `out` with leading `#` stripped from `body`.
pub(super) fn collect_comments_into(
    tree: &Tree,
    source: ExSourceText<'_>,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    let mut walk = ExNodeStack {
        stack: vec![tree.root_node()],
    };
    while let Some(node) = walk.stack.pop() {
        if node.kind() == "comment" {
            let start = node.start_byte();
            let end = node.end_byte();
            let text = node_text(node, source);
            let body_start = if text.starts_with('#') {
                start + 1_usize
            } else {
                start
            };
            out.push(RawComment {
                span: ByteSpan {
                    start: to_offset(start),
                    end: to_offset(end),
                },
                body: ByteSpan {
                    start: to_offset(body_start),
                    end: to_offset(end),
                },
            });
            continue;
        }
        walk.push_all_children(node);
    }
}

/// Collect syntax error spans from a `tree-sitter` tree when `root_node().has_error()`.
pub(super) fn collect_syntax_errors(tree: &Tree, out: &mut Vec<ByteSpan>) {
    let root = tree.root_node();
    if !root.has_error() {
        return;
    }
    let mut walk = ExNodeStack { stack: vec![root] };
    while let Some(node) = walk.stack.pop() {
        if node.is_error() || node.is_missing() {
            out.push(ByteSpan {
                start: to_offset(node.start_byte()),
                end: to_offset(node.end_byte()),
            });
            continue;
        }
        if !node.has_error() {
            continue;
        }
        walk.push_error_children(node);
    }
}
