//! Pure grammar-table builders, lookup helpers, operator extraction, UTF-8 decoding, and comment scanning.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, PARSER_RETAIN_BYTES};
use super::types::{
    AstChildSink, GrammarTables, HsNode, LeafToken, NamedMapping, OperatorLookup, ParserSlot,
    RootNodeId, SourceText, TsTreeStorage,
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
use tree_sitter::{Language, Node as TsNode, Parser, Tree};

/// Wire-level byte range from `tree-sitter` converted into a core `ByteSpan`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TsRangeSpanSchema {
    /// Inclusive UTF-8 start byte offset reported by `tree-sitter`.
    pub(super) start: usize,
    /// Exclusive UTF-8 end byte offset reported by `tree-sitter`.
    pub(super) end: usize,
}

impl From<TsRangeSpanSchema> for ByteSpan {
    fn from(range: TsRangeSpanSchema) -> Self {
        Self {
            start: to_offset(range.start),
            end: to_offset(range.end),
        }
    }
}

/// Construct empty worker-local parser and scratch storage.
pub(super) const fn new_storage() -> TsTreeStorage {
    TsTreeStorage {
        parser: ParserSlot::Uninitialized,
        comments: Vec::new(),
        diagnostics: Vec::new(),
    }
}

/// Obtain or lazily initialize the reusable `tree-sitter-haskell` parser inside worker storage.
pub(super) fn ensure_parser<'s>(
    storage: &'s mut TsTreeStorage,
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
pub(super) fn reset_storage(storage: &mut TsTreeStorage, source_bytes: usize) {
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

/// Lookup `KindBits` for a `tree-sitter` `kind_id` in O(1).
pub(super) fn kind_bits(tables: &GrammarTables, kind_id: u16) -> KindBits {
    match tables.kinds.get(usize::from(kind_id)) {
        Some(&bits) => bits,
        None => tables.unknown_kind,
    }
}

/// Whether `kind_id` represents a concrete AST `Node` production.
pub(super) fn is_ast(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_ast_node.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Whether `kind_id` is a pure leaf AST production with zero child AST nodes.
pub(super) fn is_leaf(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_leaf_node.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Optional lexical `Token` kind representing a leaf AST production's own span.
pub(super) fn leaf_token(tables: &GrammarTables, kind_id: u16) -> LeafToken {
    let bits = match tables.leaf_token_kind.get(usize::from(kind_id)) {
        Some(&bits) => bits,
        None => tables.unknown_kind,
    };
    if bits == tables.unknown_kind {
        LeafToken::Absent
    } else {
        LeafToken::Present(bits)
    }
}

/// Whether `kind_id` is lexical trivia (`comment`, `haddock`, or `cpp`).
pub(super) fn is_trivia(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_trivia.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Lookup `FieldCode` for a `tree-sitter` `field_id` in O(1).
pub(super) fn field_code(tables: &GrammarTables, raw_field_id: u16) -> FieldCode {
    match tables.fields.get(usize::from(raw_field_id)) {
        Some(&code) => code,
        None => FieldCode::NO_FIELD,
    }
}

/// Lookup `tree-sitter` `field_id` for a `FieldCode` in O(1).
pub(super) fn ts_field_id(tables: &GrammarTables, field: FieldCode) -> u16 {
    match tables.ts_field_ids.get(usize::from(field.0)) {
        Some(&id) => id,
        None => 0_u16,
    }
}

/// Lookup `tree-sitter` `field_id` for a typed `Field` in O(1).
pub(super) fn ts_field_id_for(tables: &GrammarTables, field: Field) -> u16 {
    ts_field_id(tables, FieldCode::from(field))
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
pub(super) fn node_span(raw: TsNode<'_>, root_id: RootNodeId, source_len: Offset) -> ByteSpan {
    if raw.id() == root_id.0 {
        return ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        };
    }
    ByteSpan::from(TsRangeSpanSchema {
        start: raw.start_byte(),
        end: raw.end_byte(),
    })
}

/// Push direct AST children of `node` with exact O(1) `SiblingEdges` reusing `sink.cursor`.
#[inline]
pub(super) fn push_ast_children<'ast>(
    node: HsNode<'ast>,
    tables: &GrammarTables,
    sink: &mut AstChildSink<'_, 'ast>,
) {
    if is_leaf(tables, node.raw.kind_id()) == Flag::Raised {
        return;
    }
    let start = sink.out.len();
    sink.cursor.reset(node.raw);
    if sink.cursor.goto_first_child() {
        loop {
            let child = sink.cursor.node();
            if is_ast(tables, child.kind_id()) == Flag::Raised {
                let field_code = sink
                    .cursor
                    .field_id()
                    .map_or(FieldCode::NO_FIELD, |raw_id| {
                        field_code(tables, raw_id.get())
                    });
                sink.out.push(HsNode {
                    raw: child,
                    field_code,
                    edges: SiblingEdges::Both,
                });
            }
            if !sink.cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(slice) = sink.out.get_mut(start..) {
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

/// Borrow the source slice spanned by `raw`.
pub(super) fn node_text<'ast>(raw: TsNode<'_>, source: SourceText<'ast>) -> &'ast str {
    let Some(slice) = source.0.get(raw.start_byte()..raw.end_byte()) else {
        return "";
    };
    slice
}

/// Map a `tree-sitter-haskell` named symbol spelling to its `Node` variant or trivia `Token`.
fn map_named_node(name: &str, node_by_kebab: &FxHashMap<&'static str, Node>) -> NamedMapping {
    match name {
        "comment" => return NamedMapping::Trivia(Token::Comment),
        "haddock" => return NamedMapping::Trivia(Token::Haddock),
        "cpp" => return NamedMapping::Trivia(Token::Cpp),
        "type_synomym" | "type_synonym" => return NamedMapping::Ast(Node::TypeSynonym),
        "field" => return NamedMapping::Ast(Node::FieldDecl),
        "as" => return NamedMapping::Ast(Node::AsPattern),
        _ => {}
    }
    let kebab = name.replace('_', "-");
    if let Some(&node) = node_by_kebab.get(kebab.as_str()) {
        NamedMapping::Ast(node)
    } else {
        NamedMapping::Other
    }
}

/// Map an unnamed `tree-sitter-haskell` token spelling to its `Token` variant.
fn map_unnamed_token(spelling: &str) -> Token {
    match spelling {
        "if" => Token::KwIf,
        "then" => Token::KwThen,
        "else" => Token::KwElse,
        "case" => Token::KwCase,
        "cases" => Token::KwCases,
        "of" => Token::KwOf,
        "do" => Token::KwDo,
        "mdo" => Token::KwMdo,
        "rec" => Token::KwRec,
        "let" => Token::KwLet,
        "in" => Token::KwIn,
        "where" => Token::KwWhere,
        "module" => Token::KwModule,
        "import" => Token::KwImport,
        "qualified" => Token::KwQualified,
        "as" => Token::KwAs,
        "hiding" => Token::KwHiding,
        "data" => Token::KwData,
        "newtype" => Token::KwNewtype,
        "type" => Token::KwType,
        "family" => Token::KwFamily,
        "class" => Token::KwClass,
        "instance" => Token::KwInstance,
        "deriving" => Token::KwDeriving,
        "via" => Token::KwVia,
        "stock" => Token::KwStock,
        "anyclass" => Token::KwAnyclass,
        "default" => Token::KwDefault,
        "infix" => Token::KwInfix,
        "infixl" => Token::KwInfixl,
        "infixr" => Token::KwInfixr,
        "forall" | "∀" => Token::KwForall,
        "foreign" => Token::KwForeign,
        "export" => Token::KwExport,
        "pattern" => Token::KwPattern,
        "role" => Token::KwRole,
        "nominal" => Token::KwNominal,
        "representational" => Token::KwRepresentational,
        "phantom" => Token::KwPhantom,
        "group" => Token::KwGroup,
        "by" => Token::KwBy,
        "using" => Token::KwUsing,
        "(" => Token::LParen,
        ")" => Token::RParen,
        "[" => Token::LBracket,
        "]" => Token::RBracket,
        "{" => Token::LBrace,
        "}" => Token::RBrace,
        "," => Token::Comma,
        ";" => Token::Semicolon,
        "=" => Token::Equals,
        "->" | "→" => Token::Arrow,
        "<-" | "←" => Token::LeftArrow,
        "=>" | "⇒" => Token::FatArrow,
        "::" | "∷" => Token::DoubleColon,
        "|" => Token::Pipe,
        "\\" => Token::Backslash,
        "@" => Token::At,
        "~" => Token::Tilde,
        "!" => Token::Bang,
        "." => Token::Dot,
        ".." => Token::DotDot,
        "`" => Token::Backtick,
        "_" => Token::Underscore,
        "-" => Token::Minus,
        "$" | "$$" => Token::Dollar,
        _ => Token::PunctLex,
    }
}

/// Whether `node` is guaranteed to have zero child AST productions in `tree-sitter-haskell`.
const fn node_is_leaf(node: Node) -> Flag {
    if matches!(
        node,
        Node::AbstractFamily
            | Node::AllNames
            | Node::CallingConvention
            | Node::Char
            | Node::Constructor
            | Node::ConstructorOperator
            | Node::DerivingStrategy
            | Node::EmptyList
            | Node::Float
            | Node::ImplicitVariable
            | Node::ImportPackage
            | Node::Integer
            | Node::Label
            | Node::ModuleId
            | Node::Name
            | Node::Namespace
            | Node::Operator
            | Node::Pragma
            | Node::PrefixList
            | Node::PrefixTuple
            | Node::PrefixUnboxedSum
            | Node::PrefixUnboxedTuple
            | Node::QuasiquoteBody
            | Node::Safety
            | Node::Star
            | Node::String
            | Node::TypeRole
            | Node::UnboxedUnit
            | Node::Unit
            | Node::Variable
            | Node::Wildcard
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
fn leaf_token_for_node(node: Node, unknown: KindBits) -> KindBits {
    let pairs: &[(Node, Token)] = &[
        (Node::Pragma, Token::PragmaLex),
        (Node::Variable, Token::VariableLex),
        (Node::ImplicitVariable, Token::VariableLex),
        (Node::Label, Token::VariableLex),
        (Node::Name, Token::VariableLex),
        (Node::Constructor, Token::ConstructorLex),
        (Node::Operator, Token::OperatorLex),
        (Node::ConstructorOperator, Token::ConstructorOperatorLex),
        (Node::Integer, Token::IntegerLex),
        (Node::Float, Token::FloatLex),
        (Node::Char, Token::CharLex),
        (Node::String, Token::StringLex),
        (Node::ModuleId, Token::ModuleIdLex),
        (Node::QuasiquoteBody, Token::QuasiquoteBodyLex),
    ];
    for &(target, token) in pairs {
        if target == node {
            return syntax_types::kind_bits(Kind::Token(token));
        }
    }
    unknown
}

/// Build the O(1) kind and field translation tables once from `tree_sitter_haskell::LANGUAGE`.
pub(super) fn build_tables(language: &Language) -> GrammarTables {
    let node_by_kebab: FxHashMap<&'static str, Node> = Node::iter()
        .map(|node| (<&'static str>::from(node), node))
        .collect();
    let symbol_count = language.node_kind_count();
    let unknown_kind = syntax_types::kind_bits(Kind::Token(Token::ErrorLex));
    let mut kinds = vec![unknown_kind; symbol_count];
    let mut is_ast_node = vec![Flag::Lowered; symbol_count];
    let mut is_leaf_node = vec![Flag::Lowered; symbol_count];
    let mut leaf_token_kind = vec![unknown_kind; symbol_count];
    let mut is_trivia_table = vec![Flag::Lowered; symbol_count];

    for sym_idx in 0_usize..symbol_count {
        let Ok(sym_id) = u16::try_from(sym_idx) else {
            break;
        };
        let Some(name) = language.node_kind_for_id(sym_id) else {
            continue;
        };
        if language.node_kind_is_named(sym_id) {
            match map_named_node(name, &node_by_kebab) {
                NamedMapping::Ast(node) => {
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
                NamedMapping::Trivia(tok) => {
                    if let Some(slot) = kinds.get_mut(sym_idx) {
                        *slot = syntax_types::kind_bits(Kind::Token(tok));
                    }
                    if let Some(slot) = is_trivia_table.get_mut(sym_idx) {
                        *slot = Flag::Raised;
                    }
                }
                NamedMapping::Other => {}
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

    GrammarTables {
        kinds: kinds.into_boxed_slice(),
        is_ast_node: is_ast_node.into_boxed_slice(),
        is_leaf_node: is_leaf_node.into_boxed_slice(),
        leaf_token_kind: leaf_token_kind.into_boxed_slice(),
        is_trivia: is_trivia_table.into_boxed_slice(),
        fields: fields.into_boxed_slice(),
        ts_field_ids: ts_field_ids.into_boxed_slice(),
        unknown_kind,
    }
}

/// Resolve the direct operator node of an `infix`, section, `negation`, or `fixity` production.
pub(super) fn operator_child<'ast>(
    raw: TsNode<'ast>,
    tables: &GrammarTables,
) -> OperatorLookup<'ast> {
    match raw.kind() {
        "infix" | "left_section" => {
            let op_id = ts_field_id_for(tables, Field::Operator);
            if let Some(child) = raw.child_by_field_id(op_id) {
                OperatorLookup::Found(child, FieldCode::from(Field::Operator))
            } else {
                OperatorLookup::Absent
            }
        }
        "right_section" => {
            let mut cursor = raw.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    let kind = child.kind();
                    if matches!(
                        kind,
                        "operator" | "constructor_operator" | "infix_id" | "qualified"
                    ) {
                        return OperatorLookup::Found(child, FieldCode::from(Field::Operator));
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            OperatorLookup::Absent
        }
        "negation" => {
            let minus_id = ts_field_id_for(tables, Field::Minus);
            if let Some(child) = raw.child_by_field_id(minus_id) {
                OperatorLookup::Found(child, FieldCode::from(Field::Minus))
            } else {
                OperatorLookup::Absent
            }
        }
        "fixity" => {
            let assoc_id = ts_field_id_for(tables, Field::Associativity);
            if let Some(child) = raw.child_by_field_id(assoc_id) {
                OperatorLookup::Found(child, FieldCode::from(Field::Associativity))
            } else {
                OperatorLookup::Absent
            }
        }
        _ => OperatorLookup::Absent,
    }
}

/// Optional operator vocabulary tag for `NodeFacts::tag`.
pub(super) fn operator_tag(raw: TsNode<'_>, tables: &GrammarTables) -> OperatorTag {
    match operator_child(raw, tables) {
        OperatorLookup::Absent => OperatorTag::Absent,
        OperatorLookup::Found(child, _) => OperatorTag::Kind(kind_bits(tables, child.kind_id())),
    }
}

/// Direct operator token descriptor for `SyntaxTreeServicePort::operator`.
pub(super) fn node_operator(raw: TsNode<'_>, tables: &GrammarTables) -> NodeOperator {
    match operator_child(raw, tables) {
        OperatorLookup::Absent => NodeOperator::Absent,
        OperatorLookup::Found(child, field) => NodeOperator::Present {
            kind: kind_bits(tables, child.kind_id()),
            field,
            span: ByteSpan::from(TsRangeSpanSchema {
                start: child.start_byte(),
                end: child.end_byte(),
            }),
        },
    }
}

/// Collect all comments, haddock comments, and pragmas in byte order with stripped outer delimiters.
///
/// In Haskell 2010 §2.3, pragmas `{-# ... #-}` are lexically block comments `{- ... -}`
/// whose inner text begins with `#` and ends with `#`. Exposing their stripped body here
/// lets rule packs declare pragma/comment suppression grammars declaratively without
/// hardcoding any linter syntax in the adapter.
pub(super) fn collect_comments_into(
    tree: &Tree,
    source: SourceText<'_>,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    let mut cursor = tree.root_node().walk();
    let mut descending = Flag::Raised;
    loop {
        if descending == Flag::Raised {
            let node = cursor.node();
            if matches!(node.kind(), "comment" | "haddock" | "pragma") {
                let start = node.start_byte();
                let end = node.end_byte();
                let text = node_text(node, source);
                let (body_start, body_end) = if text.starts_with("--") {
                    (start + 2_usize, end)
                } else if text.starts_with("{-") && text.ends_with("-}") && text.len() >= 4_usize {
                    (start + 2_usize, end - 2_usize)
                } else {
                    (start, end)
                };
                out.push(RawComment {
                    span: ByteSpan::from(TsRangeSpanSchema { start, end }),
                    body: ByteSpan::from(TsRangeSpanSchema {
                        start: body_start,
                        end: body_end,
                    }),
                });
                descending = Flag::Lowered;
                continue;
            }
            if cursor.goto_first_child() {
                continue;
            }
        }
        if cursor.goto_next_sibling() {
            descending = Flag::Raised;
            continue;
        }
        if !cursor.goto_parent() {
            break;
        }
        descending = Flag::Lowered;
    }
}

/// Collect syntax error spans from a `tree-sitter` tree when `root_node().has_error()`.
pub(super) fn collect_syntax_errors(tree: &Tree, out: &mut Vec<ByteSpan>) {
    let root = tree.root_node();
    if !root.has_error() {
        return;
    }
    let mut cursor = root.walk();
    let mut descending = Flag::Raised;
    loop {
        if descending == Flag::Raised {
            let node = cursor.node();
            if node.is_error() || node.is_missing() {
                out.push(ByteSpan::from(TsRangeSpanSchema {
                    start: node.start_byte(),
                    end: node.end_byte(),
                }));
                descending = Flag::Lowered;
                continue;
            }
            if node.has_error() && cursor.goto_first_child() {
                continue;
            }
        }
        if cursor.goto_next_sibling() {
            descending = Flag::Raised;
            continue;
        }
        if !cursor.goto_parent() {
            break;
        }
        descending = Flag::Lowered;
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
