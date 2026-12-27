//! Pure grammar-table builders, operator extraction, UTF-8 decoding, line continuations, and comment scanning.

use super::constants::{COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, PARSER_RETAIN_BYTES};
use super::types::{
    AstChildCursor, BashNode, GrammarTables, LeafToken, NamedMapping, OperatorLookup, ParserSlot,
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

/// Raw `tree-sitter-bash` byte range schema converted into a `ByteSpan`.
pub(super) struct TsRangeSpanSchema {
    /// Inclusive start byte offset.
    pub(super) start: usize,
    /// Exclusive end byte offset.
    pub(super) end: usize,
}

impl From<TsRangeSpanSchema> for ByteSpan {
    fn from(schema: TsRangeSpanSchema) -> Self {
        Self {
            start: to_offset(schema.start),
            end: to_offset(schema.end),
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

/// Obtain or lazily initialize the reusable `tree-sitter-bash` parser inside worker storage.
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

/// Lookup `KindBits` for a `tree-sitter` `kind_id` in O(1).
#[inline]
pub(super) fn kind_bits(tables: &GrammarTables, kind_id: u16) -> KindBits {
    match tables.kinds.get(usize::from(kind_id)) {
        Some(&bits) => bits,
        None => tables.unknown_kind,
    }
}

/// Whether `kind_id` represents a concrete AST `Node` production.
#[inline]
pub(super) fn is_ast(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_ast_node.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Whether `kind_id` is a pure leaf AST production with zero child AST nodes.
#[inline]
pub(super) fn is_leaf(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_leaf_node.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Optional lexical `Token` kind representing a leaf AST production's own span.
#[inline]
pub(super) fn leaf_token(tables: &GrammarTables, kind_id: u16) -> LeafToken {
    let bits = match tables.leaf_token_kind.get(usize::from(kind_id)) {
        Some(&kind) => kind,
        None => tables.unknown_kind,
    };
    if bits == tables.unknown_kind {
        LeafToken::Absent
    } else {
        LeafToken::Present(bits)
    }
}

/// Whether `kind_id` is lexical trivia (`comment`).
#[inline]
pub(super) fn is_trivia(tables: &GrammarTables, kind_id: u16) -> Flag {
    match tables.is_trivia.get(usize::from(kind_id)) {
        Some(&flag) => flag,
        None => Flag::Lowered,
    }
}

/// Lookup `FieldCode` for a `tree-sitter` `field_id` in O(1).
#[inline]
pub(super) fn field_code(tables: &GrammarTables, ts_field_id: u16) -> FieldCode {
    match tables.fields.get(usize::from(ts_field_id)) {
        Some(&code) => code,
        None => FieldCode::NO_FIELD,
    }
}

/// Lookup `tree-sitter` `field_id` for a `FieldCode` in O(1).
#[inline]
pub(super) fn ts_field_id(tables: &GrammarTables, field: FieldCode) -> u16 {
    match tables.ts_field_ids.get(usize::from(field.0)) {
        Some(&id) => id,
        None => 0_u16,
    }
}

/// Lookup `tree-sitter` `field_id` for a typed `Field` in O(1).
#[inline]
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

impl<'ast> AstChildCursor<'ast> {
    /// Push direct AST children of `node` with exact O(1) `SiblingEdges` reusing `self`.
    #[inline]
    pub(super) fn push_ast_children(
        &mut self,
        node: BashNode<'ast>,
        tables: &GrammarTables,
        out: &mut Vec<BashNode<'ast>>,
    ) {
        if is_leaf(tables, node.raw.kind_id()) == Flag::Raised {
            return;
        }
        let start = out.len();
        self.0.reset(node.raw);
        if self.0.goto_first_child() {
            loop {
                let child = self.0.node();
                if is_ast(tables, child.kind_id()) == Flag::Raised {
                    let field_code = self.0.field_id().map_or(FieldCode::NO_FIELD, |raw_id| {
                        field_code(tables, raw_id.get())
                    });
                    out.push(BashNode {
                        raw: child,
                        field_code,
                        edges: SiblingEdges::Both,
                    });
                }
                if !self.0.goto_next_sibling() {
                    break;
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

/// Borrow the source slice spanned by `raw`.
pub(super) fn node_text<'ast>(raw: TsNode<'_>, source: SourceText<'ast>) -> &'ast str {
    let Some(slice) = source.0.get(raw.start_byte()..raw.end_byte()) else {
        return "";
    };
    slice
}

/// Map a `tree-sitter-bash` named symbol spelling to its `Node` variant or trivia `Token`.
fn map_named_node(name: &str, node_by_kebab: &FxHashMap<&'static str, Node>) -> NamedMapping {
    if name == "comment" {
        return NamedMapping::Trivia(Token::Comment);
    }
    let kebab = name.replace('_', "-");
    if let Some(&node) = node_by_kebab.get(kebab.as_str()) {
        NamedMapping::Ast(node)
    } else {
        NamedMapping::Other
    }
}

/// Map an unnamed keyword or delimiter token spelling to its `Token` variant.
fn map_keyword_or_delim(spelling: &str) -> Token {
    match spelling {
        "if" => Token::KwIf,
        "then" => Token::KwThen,
        "elif" => Token::KwElif,
        "else" => Token::KwElse,
        "fi" => Token::KwFi,
        "for" => Token::KwFor,
        "in" => Token::KwIn,
        "do" => Token::KwDo,
        "done" => Token::KwDone,
        "while" => Token::KwWhile,
        "until" => Token::KwUntil,
        "case" => Token::KwCase,
        "esac" => Token::KwEsac,
        "function" => Token::KwFunction,
        "select" => Token::KwSelect,
        "declare" => Token::KwDeclare,
        "typeset" => Token::KwTypeset,
        "export" => Token::KwExport,
        "readonly" => Token::KwReadonly,
        "local" => Token::KwLocal,
        "unset" => Token::KwUnset,
        "unsetenv" => Token::KwUnsetenv,
        "(" => Token::LParen,
        ")" => Token::RParen,
        "((" => Token::DoubleLParen,
        "))" => Token::DoubleRParen,
        "[" => Token::LBracket,
        "]" => Token::RBracket,
        "[[" => Token::DoubleLBracket,
        "]]" => Token::DoubleRBracket,
        "{" => Token::LBrace,
        "}" => Token::RBrace,
        "$" => Token::Dollar,
        "$(" => Token::DollarLParen,
        "$((" => Token::DollarDoubleLParen,
        "$[" => Token::DollarLBracket,
        "${" => Token::DollarLBrace,
        "$`" => Token::DollarBacktick,
        "`" => Token::Backtick,
        "``" => Token::EmptyBacktick,
        "\"" => Token::DoubleQuote,
        _ => Token::PunctLex,
    }
}

/// Map an unnamed `tree-sitter-bash` token spelling to its `Token` variant.
fn map_unnamed_token(spelling: &str) -> Token {
    match spelling {
        "|" => Token::Pipe,
        "|&" => Token::PipeAmp,
        "&&" => Token::AndAnd,
        "||" => Token::OrOr,
        "&" => Token::Amp,
        ";" => Token::Semi,
        ";;" => Token::DoubleSemi,
        ";&" => Token::SemiAmp,
        ";;&" => Token::DoubleSemiAmp,
        "!" => Token::Bang,
        "=" => Token::Eq,
        "==" => Token::EqEq,
        "!=" => Token::NotEq,
        "=~" => Token::EqTilde,
        "<" => Token::Lt,
        "<=" => Token::Le,
        ">" => Token::Gt,
        ">=" => Token::Ge,
        "+" => Token::Plus,
        "-" => Token::Minus,
        "*" => Token::Star,
        "/" => Token::Slash,
        "%" => Token::Percent,
        "^" => Token::Caret,
        "~" => Token::Tilde,
        "?" => Token::Question,
        ":" => Token::Colon,
        "," => Token::Comma,
        "@" => Token::At,
        "#" => Token::Hash,
        "##" => Token::DoubleHash,
        "%%" => Token::DoublePercent,
        "//" => Token::DoubleSlash,
        "**" => Token::DoubleStar,
        "++" => Token::DoublePlus,
        "--" => Token::DoubleMinus,
        "+=" => Token::PlusEq,
        "-=" => Token::MinusEq,
        "*=" => Token::StarEq,
        "/=" => Token::SlashEq,
        "%=" => Token::PercentEq,
        "^=" => Token::CaretEq,
        "&=" => Token::AmpEq,
        "|=" => Token::PipeEq,
        "**=" => Token::DoubleStarEq,
        "<<" => Token::Shl,
        ">>" => Token::Shr,
        "<<=" => Token::ShlEq,
        ">>=" => Token::ShrEq,
        ">|" => Token::RedirectClobber,
        "<&" => Token::RedirectInDup,
        ">&" => Token::RedirectOutDup,
        "<&-" => Token::RedirectInClose,
        ">&-" => Token::RedirectOutClose,
        "&>" => Token::RedirectBoth,
        "&>>" => Token::RedirectBothAppend,
        "<<-" => Token::HeredocStripOp,
        "<<<" => Token::HerestringOp,
        "<(" => Token::ProcSubIn,
        ">(" => Token::ProcSubOut,
        ":-" | ":=" | ":?" | ":+" | "/#" | "/%" | "^^" | ",," => Token::ExpOp,
        "-a" => Token::TestAnd,
        "-o" => Token::TestOr,
        ".." => Token::DotDot,
        other => map_keyword_or_delim(other),
    }
}

/// Whether `node` is guaranteed to have zero child AST productions in `tree-sitter-bash`.
const fn node_is_leaf(node: Node) -> Flag {
    if matches!(
        node,
        Node::AnsiCString
            | Node::ExtglobPattern
            | Node::FileDescriptor
            | Node::HeredocContent
            | Node::HeredocEnd
            | Node::HeredocStart
            | Node::RawString
            | Node::Regex
            | Node::SpecialVariableName
            | Node::StringContent
            | Node::TestOperator
            | Node::VariableName
            | Node::Word
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Lexical `Token` kind emitted inside `tokens()` for a leaf AST node carrying lexical content.
fn leaf_token_for_node(node: Node, unknown: KindBits) -> KindBits {
    let pairs: &[(Node, Token)] = &[
        (Node::Word, Token::WordLex),
        (Node::RawString, Token::RawStringLex),
        (Node::AnsiCString, Token::AnsiCStringLex),
        (Node::StringContent, Token::StringContentLex),
        (Node::VariableName, Token::VariableNameLex),
        (Node::SpecialVariableName, Token::SpecialVariableNameLex),
        (Node::TestOperator, Token::TestOperatorLex),
        (Node::Regex, Token::RegexLex),
        (Node::ExtglobPattern, Token::ExtglobPatternLex),
        (Node::FileDescriptor, Token::FileDescriptorLex),
        (Node::HeredocStart, Token::HeredocStartLex),
        (Node::HeredocContent, Token::HeredocContentLex),
        (Node::HeredocEnd, Token::HeredocEndLex),
        (Node::Number, Token::NumberLex),
    ];
    for &(target, token) in pairs {
        if target == node {
            return syntax_types::kind_bits(Kind::Token(token));
        }
    }
    unknown
}

/// Build the O(1) kind and field translation tables once from `tree_sitter_bash::LANGUAGE`.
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
                    if let Some(slot) = is_trivia.get_mut(sym_idx) {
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
        is_trivia: is_trivia.into_boxed_slice(),
        fields: fields.into_boxed_slice(),
        ts_field_ids: ts_field_ids.into_boxed_slice(),
        unknown_kind,
    }
}

/// Whether an unnamed child kind matches an expected Bash operator spelling.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OpMatch {
    /// Matches an expected operator spelling.
    Yes,
    /// Does not match.
    No,
}

/// Test whether `op` is an expected unnamed operator token for `parent_kind`.
fn is_unnamed_operator(parent_kind: &str, op: &str) -> OpMatch {
    let matched = match parent_kind {
        "list" => matches!(op, "&&" | "||" | ";" | "&"),
        "pipeline" => matches!(op, "|" | "|&"),
        "file_redirect" => matches!(
            op,
            ">" | ">>" | "<" | "<>" | ">|" | "<&" | ">&" | "<&-" | ">&-" | "&>" | "&>>"
        ),
        "heredoc_redirect" => matches!(op, "<<" | "<<-"),
        "herestring_redirect" => op == "<<<",
        "variable_assignment" => matches!(op, "=" | "+="),
        "declaration_command" => {
            matches!(op, "local" | "export" | "declare" | "readonly" | "typeset")
        }
        "unset_command" => matches!(op, "unset" | "unsetenv"),
        "while_statement" => matches!(op, "while" | "until"),
        "test_command" => matches!(op, "[" | "[[" | "(("),
        "command_substitution" => matches!(op, "$(" | "`" | "$`" | "``"),
        "arithmetic_expansion" => matches!(op, "$((" | "$["),
        _ => false,
    };
    if matched { OpMatch::Yes } else { OpMatch::No }
}

/// Find the first unnamed child of `raw` accepted as an operator for `parent_kind`.
fn find_unnamed_operator<'ast>(raw: TsNode<'ast>, parent_kind: &str) -> OperatorLookup<'ast> {
    let mut cursor = raw.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if !child.is_named() && is_unnamed_operator(parent_kind, child.kind()) == OpMatch::Yes {
                return OperatorLookup::Found(child, FieldCode::NO_FIELD);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    OperatorLookup::Absent
}

/// Resolve the direct operator child of an operator-bearing Bash production.
pub(super) fn operator_child<'ast>(
    raw: TsNode<'ast>,
    tables: &GrammarTables,
) -> OperatorLookup<'ast> {
    match raw.kind() {
        "binary_expression" | "unary_expression" | "postfix_expression" | "expansion" => {
            let op_id = ts_field_id_for(tables, Field::Operator);
            if let Some(child) = raw.child_by_field_id(op_id) {
                OperatorLookup::Found(child, FieldCode::from(Field::Operator))
            } else {
                OperatorLookup::Absent
            }
        }
        kind @ ("list"
        | "pipeline"
        | "file_redirect"
        | "heredoc_redirect"
        | "herestring_redirect"
        | "variable_assignment"
        | "declaration_command"
        | "unset_command"
        | "while_statement"
        | "test_command"
        | "command_substitution"
        | "arithmetic_expansion") => find_unnamed_operator(raw, kind),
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
            span: ByteSpan {
                start: to_offset(child.start_byte()),
                end: to_offset(child.end_byte()),
            },
        },
    }
}

/// Count consecutive trailing backslashes immediately preceding `pos` in `bytes`.
fn preceding_backslashes(bytes: &[u8], mut scan: usize) -> usize {
    let mut count = 0_usize;
    while scan > 0_usize && bytes.get(scan.saturating_sub(1_usize)) == Some(&b'\\') {
        count = count.saturating_add(1_usize);
        scan = scan.saturating_sub(1_usize);
    }
    count
}

/// Resolve the physical end offset of the Bash logical line containing `offset`
/// by following explicit backslash-newline (`\` + `\n` / `\r\n`) continuations.
pub(super) fn logical_line_end(source: SourceText<'_>, offset: Offset) -> Offset {
    let bytes = source.0.as_bytes();
    let len = bytes.len();
    let mut pos = usize::try_from(u32::from(offset)).unwrap_or(len).min(len);
    let mut backslashes = preceding_backslashes(bytes, pos);
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\\' {
            backslashes = backslashes.saturating_add(1_usize);
            pos = pos.saturating_add(1_usize);
        } else if byte == b'\n' || byte == b'\r' {
            if backslashes.is_multiple_of(2_usize) {
                return to_offset(pos);
            }
            backslashes = 0_usize;
            if byte == b'\r' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'\n') {
                pos = pos.saturating_add(2_usize);
            } else {
                pos = pos.saturating_add(1_usize);
            }
        } else {
            backslashes = 0_usize;
            pos = pos.saturating_add(1_usize);
        }
    }
    to_offset(pos)
}

/// Collect all `# ...` Bash comments in byte order into `out` with leading `#` stripped from `body`.
pub(super) fn collect_comments_into<'ast>(
    tree: &Tree,
    source: SourceText<'_>,
    out: &'ast mut Vec<RawComment>,
) -> &'ast [RawComment] {
    out.clear();
    let mut cursor = tree.root_node().walk();
    let mut ascending = Flag::Lowered;
    loop {
        if ascending == Flag::Lowered {
            let node = cursor.node();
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
            } else if cursor.goto_first_child() {
                continue;
            } else {
                // Leaf non-comment node; ascend to next sibling or parent.
            }
        }
        if cursor.goto_next_sibling() {
            ascending = Flag::Lowered;
        } else if cursor.goto_parent() {
            ascending = Flag::Raised;
        } else {
            break;
        }
    }
    out.as_slice()
}

/// Collect syntax error spans from a `tree-sitter` tree when `root_node().has_error()`.
pub(super) fn collect_syntax_errors(tree: &Tree, out: &mut Vec<ByteSpan>) {
    let root = tree.root_node();
    if !root.has_error() {
        return;
    }
    let mut cursor = root.walk();
    let mut ascending = Flag::Lowered;
    loop {
        if ascending == Flag::Lowered {
            let node = cursor.node();
            if node.is_error() || node.is_missing() {
                out.push(ByteSpan {
                    start: to_offset(node.start_byte()),
                    end: to_offset(node.end_byte()),
                });
            } else if node.has_error() && cursor.goto_first_child() {
                continue;
            } else {
                // Error-free or leaf node; ascend to next sibling or parent.
            }
        }
        if cursor.goto_next_sibling() {
            ascending = Flag::Lowered;
        } else if cursor.goto_parent() {
            ascending = Flag::Raised;
        } else {
            break;
        }
    }
}

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;
