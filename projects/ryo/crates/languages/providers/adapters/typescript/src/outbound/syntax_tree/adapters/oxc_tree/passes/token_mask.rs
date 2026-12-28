//! Single-pass exact lexical token-kind presence mask over a live Oxc `Program`.

use super::super::constants::IMPORT_OPTIONS_KEY;
use super::super::schemas::{self, LeafTokenClass};
use super::super::types::{BytePos, LexicalContext, SourceText};
use super::tokens_scan;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::AstKind;
use oxc_ast::ast::{
    BigIntLiteral, BindingIdentifier, BooleanLiteral, IdentifierName, IdentifierReference,
    JSXAttribute, JSXAttributeValue, JSXClosingElement, JSXElementName, JSXIdentifier,
    JSXMemberExpression, JSXMemberExpressionObject, JSXOpeningElement, JSXText, LabelIdentifier,
    NullLiteral, NumericLiteral, ObjectPropertyKind, PrivateIdentifier, Program, PropertyKey,
    RegExpLiteral, StringLiteral, Super, TSImportType, TSNullKeyword, TSTemplateLiteralType,
    TSType, TemplateElement, TemplateLiteral, ThisExpression, WithClause,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{Flag, Offset};

/// Bit flag for `Token::Boolean`.
const BIT_BOOLEAN: u32 = 1 << 0;
/// Bit flag for `Token::Identifier`.
const BIT_IDENTIFIER: u32 = 1 << 1;
/// Bit flag for `Token::JsxIdentifier`.
const BIT_JSX_IDENTIFIER: u32 = 1 << 2;
/// Bit flag for `Token::PrivateIdentifier`.
const BIT_PRIVATE_IDENTIFIER: u32 = 1 << 3;
/// Bit flag for `Token::JsxText`.
const BIT_JSX_TEXT: u32 = 1 << 4;
/// Bit flag for `Token::Keyword`.
const BIT_KEYWORD: u32 = 1 << 5;
/// Bit flag for `Token::Null`.
const BIT_NULL: u32 = 1 << 6;
/// Bit flag for `Token::Numeric`.
const BIT_NUMERIC: u32 = 1 << 7;
/// Bit flag for `Token::Punctuator`.
const BIT_PUNCTUATOR: u32 = 1 << 8;
/// Bit flag for `Token::RegularExpression`.
const BIT_REGEX: u32 = 1 << 9;
/// Bit flag for `Token::String`.
const BIT_STRING: u32 = 1 << 10;
/// Bit flag for `Token::Template`.
const BIT_TEMPLATE: u32 = 1 << 11;
/// Bit flag for `Token::Block`.
const BIT_BLOCK: u32 = 1 << 12;
/// Bit flag for `Token::Line`.
const BIT_LINE: u32 = 1 << 13;
/// Bit flag for `Extra::Whitespace`.
const BIT_WHITESPACE: u32 = 1 << 14;
/// Bit flag for `Extra::Hashbang`.
const BIT_HASHBANG: u32 = 1 << 15;
/// Bit flag for `Extra::Error`.
const BIT_ERROR: u32 = 1 << 16;

/// Bits that can be produced by inter-leaf gaps (`Whitespace`, `Punctuator`, `Keyword`, `Identifier`).
const GAP_BITS: u32 = BIT_WHITESPACE | BIT_PUNCTUATOR | BIT_KEYWORD | BIT_IDENTIFIER;

/// Bits that any TypeScript `TSType` subtree can ever produce.
const TS_TYPE_BITS: u32 =
    GAP_BITS | BIT_NULL | BIT_BOOLEAN | BIT_NUMERIC | BIT_STRING | BIT_TEMPLATE;

/// Ordered lookup table mapping bit index `0..=16` to its canonical `Kind`.
const MASK_KINDS: [Kind; 17] = [
    Kind::Token(Token::Boolean),
    Kind::Token(Token::Identifier),
    Kind::Token(Token::JsxIdentifier),
    Kind::Token(Token::PrivateIdentifier),
    Kind::Token(Token::JsxText),
    Kind::Token(Token::Keyword),
    Kind::Token(Token::Null),
    Kind::Token(Token::Numeric),
    Kind::Token(Token::Punctuator),
    Kind::Token(Token::RegularExpression),
    Kind::Token(Token::String),
    Kind::Token(Token::Template),
    Kind::Token(Token::Block),
    Kind::Token(Token::Line),
    Kind::Extra(Extra::Whitespace),
    Kind::Extra(Extra::Hashbang),
    Kind::Extra(Extra::Error),
];

/// Map a scanned gap `Kind` to its compact bit flag.
#[inline]
pub(super) const fn kind_bit(kind: Kind) -> u32 {
    match kind {
        Kind::Token(Token::Boolean) => BIT_BOOLEAN,
        Kind::Token(Token::Identifier) => BIT_IDENTIFIER,
        Kind::Token(Token::JsxIdentifier) => BIT_JSX_IDENTIFIER,
        Kind::Token(Token::PrivateIdentifier) => BIT_PRIVATE_IDENTIFIER,
        Kind::Token(Token::JsxText) => BIT_JSX_TEXT,
        Kind::Token(Token::Keyword) => BIT_KEYWORD,
        Kind::Token(Token::Null) => BIT_NULL,
        Kind::Token(Token::Numeric) => BIT_NUMERIC,
        Kind::Token(Token::Punctuator) => BIT_PUNCTUATOR,
        Kind::Token(Token::RegularExpression) => BIT_REGEX,
        Kind::Token(Token::String) => BIT_STRING,
        Kind::Token(Token::Template) => BIT_TEMPLATE,
        Kind::Token(Token::Block) => BIT_BLOCK,
        Kind::Token(Token::Line) => BIT_LINE,
        Kind::Extra(Extra::Whitespace) => BIT_WHITESPACE,
        Kind::Extra(Extra::Hashbang) => BIT_HASHBANG,
        Kind::Extra(Extra::Error) => BIT_ERROR,
        Kind::Node(_) | Kind::Pattern(_) => 0,
    }
}

/// Whether `needle` occurs in any byte slice of `bytes` outside `comments` starting at `start`.
fn has_byte_outside_comments(
    bytes: &[u8],
    comments: &[oxc_ast::ast::Comment],
    start: usize,
    needle: u8,
) -> Flag {
    if !bytes
        .get(start..)
        .is_some_and(|tail| tail.contains(&needle))
    {
        return Flag::Lowered;
    }
    if comments.is_empty() {
        return Flag::Raised;
    }
    let mut cmt_idx = 0_usize;
    let mut pos = start;
    while let Some(&byte) = bytes.get(pos) {
        if let Some(cmt) = comments.get(cmt_idx) {
            let lo = usize::try_from(cmt.span.start).unwrap_or(bytes.len());
            let hi = usize::try_from(cmt.span.end).unwrap_or(bytes.len());
            if pos >= hi {
                cmt_idx += 1;
                continue;
            }
            if pos >= lo {
                pos = hi;
                cmt_idx += 1;
                continue;
            }
        }
        if byte == needle {
            return Flag::Raised;
        }
        pos += 1;
    }
    Flag::Lowered
}

/// Compute the upper-bound mask of non-trivia lexical kinds in `source` using SIMD byte searches.
fn possible_non_trivia_bits(program: &Program<'_>, source: SourceText<'_>) -> u32 {
    let bytes = source.0.as_bytes();
    let start = program
        .hashbang
        .as_ref()
        .map_or(0_usize, |hb| usize::try_from(hb.span.end).unwrap_or(0));
    let mut possible = GAP_BITS | BIT_NUMERIC;
    if source.0.contains("true") || source.0.contains("false") {
        possible |= BIT_BOOLEAN;
    }
    if source.0.contains("null") {
        possible |= BIT_NULL;
    }
    if bytes.contains(&b'"') || bytes.contains(&b'\'') {
        possible |= BIT_STRING;
    }
    if bytes.contains(&b'`') {
        possible |= BIT_TEMPLATE;
    }
    if has_byte_outside_comments(bytes, &program.comments, start, b'/') == Flag::Raised {
        possible |= BIT_REGEX;
    }
    if bytes.contains(&b'#') {
        possible |= BIT_PRIVATE_IDENTIFIER;
    }
    if program.source_type.is_jsx() && bytes.contains(&b'<') {
        possible |= BIT_JSX_IDENTIFIER | BIT_JSX_TEXT;
    }
    possible
}

/// Zero-allocation exact token-kind visitor over a live Oxc `Program`.
struct TokenMaskVisitor<'a> {
    /// Full UTF-8 source text.
    source: SourceText<'a>,
    /// Source byte length.
    source_len: u32,
    /// Comments slice from `Program` (sorted by `span.start`).
    comments: &'a [oxc_ast::ast::Comment],
    /// Monotone cursor into `comments` for O(1) comment skipping during gap scans.
    cmt_idx: usize,
    /// Monotone byte cursor marking the end of the last consumed opaque leaf or gap.
    gap_pos: u32,
    /// Accumulated 17-bit lexical kind bitset.
    bits: u32,
    /// Upper-bound bitset of non-trivia kinds possible in this file (enables early exit).
    possible: u32,
}

impl TokenMaskVisitor<'_> {
    /// Whether every possible lexical kind for this file has already been discovered.
    #[inline]
    const fn done(&self) -> Flag {
        if (self.bits & self.possible) == self.possible {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Scan non-comment gap bytes in `[self.gap_pos .. end)` while any gap bit remains unset.
    pub(super) fn scan_gap_until(&mut self, end: u32) {
        if (self.bits & GAP_BITS) == GAP_BITS || end <= self.gap_pos {
            return;
        }
        let mut cur = self.gap_pos;
        while cur < end && (self.bits & GAP_BITS) != GAP_BITS {
            if let Some(cmt) = self.comments.get(self.cmt_idx) {
                if cmt.span.end <= cur {
                    self.cmt_idx += 1;
                    continue;
                }
                if cmt.span.start <= cur {
                    cur = cur.max(cmt.span.end);
                    self.cmt_idx += 1;
                    continue;
                }
            }
            let lim = self
                .comments
                .get(self.cmt_idx)
                .map_or(end, |cmt| cmt.span.start.min(end));
            let gap =
                tokens_scan::next_gap_token_multi_angle(self.source, BytePos(cur), BytePos(lim));
            self.bits |= kind_bit(gap.kind);
            cur = cur.max(gap.span.end);
        }
        self.gap_pos = self.gap_pos.max(end);
    }

    /// Record an opaque leaf span `[span.start, span.end)` with exact lexical bit `bit`.
    #[inline]
    fn record_leaf(&mut self, span: Span, bit: u32) {
        if span.start >= span.end {
            return;
        }
        self.bits |= bit;
        if (self.bits & GAP_BITS) != GAP_BITS {
            if span.start > self.gap_pos {
                self.scan_gap_until(span.start);
            }
            self.gap_pos = self.gap_pos.max(span.end);
        }
    }

    /// Record a native AST leaf using the single shared `schemas::classify_native_leaf` classifier.
    #[inline]
    fn record_native_leaf(&mut self, span: Span, context: LexicalContext, kind: AstKind<'_>) {
        if let LeafTokenClass::Exact(mapped) = schemas::classify_native_leaf(context, kind) {
            self.record_leaf(span, kind_bit(mapped));
        }
    }
}

impl<'a> Visit<'a> for TokenMaskVisitor<'a> {
    fn visit_statement(&mut self, it: &oxc_ast::ast::Statement<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        walk::walk_statement(self, it);
    }

    fn visit_expression(&mut self, it: &oxc_ast::ast::Expression<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        walk::walk_expression(self, it);
    }

    fn visit_ts_type(&mut self, it: &TSType<'a>) {
        let wanted = self.possible & TS_TYPE_BITS;
        if (self.bits & wanted) == wanted {
            return;
        }
        walk::walk_ts_type(self, it);
    }

    fn visit_boolean_literal(&mut self, it: &BooleanLiteral) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::BooleanLiteral(it));
    }

    fn visit_null_literal(&mut self, it: &NullLiteral) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::NullLiteral(it));
    }

    fn visit_ts_null_keyword(&mut self, it: &TSNullKeyword) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::TSNullKeyword(it));
    }

    fn visit_numeric_literal(&mut self, it: &NumericLiteral<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::NumericLiteral(it));
    }

    fn visit_big_int_literal(&mut self, it: &BigIntLiteral<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::BigIntLiteral(it));
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::StringLiteral(it));
    }

    fn visit_reg_exp_literal(&mut self, it: &RegExpLiteral<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::RegExpLiteral(it));
    }

    fn visit_private_identifier(&mut self, it: &PrivateIdentifier<'a>) {
        self.record_native_leaf(
            it.span,
            LexicalContext::Normal,
            AstKind::PrivateIdentifier(it),
        );
    }

    fn visit_this_expression(&mut self, it: &ThisExpression) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::ThisExpression(it));
    }

    fn visit_super(&mut self, it: &Super) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::Super(it));
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        self.record_native_leaf(
            it.span,
            LexicalContext::Normal,
            AstKind::IdentifierReference(it),
        );
    }

    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) {
        self.record_native_leaf(
            it.span,
            LexicalContext::Normal,
            AstKind::BindingIdentifier(it),
        );
    }

    fn visit_identifier_name(&mut self, it: &IdentifierName<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::IdentifierName(it));
    }

    fn visit_label_identifier(&mut self, it: &LabelIdentifier<'a>) {
        self.record_native_leaf(
            it.span,
            LexicalContext::Normal,
            AstKind::LabelIdentifier(it),
        );
    }

    fn visit_template_element(&mut self, it: &TemplateElement<'a>) {
        let start = it.span.start.saturating_sub(1);
        let end = (it.span.end + if it.tail { 1 } else { 2 }).min(self.source_len);
        self.record_native_leaf(
            Span::new(start, end),
            LexicalContext::Normal,
            AstKind::TemplateElement(it),
        );
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        for (idx, quasi) in it.quasis.iter().enumerate() {
            self.visit_template_element(quasi);
            if let Some(expr) = it.expressions.get(idx) {
                self.visit_expression(expr);
            }
        }
    }

    fn visit_ts_template_literal_type(&mut self, it: &TSTemplateLiteralType<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        for (idx, quasi) in it.quasis.iter().enumerate() {
            self.visit_template_element(quasi);
            if let Some(ty) = it.types.get(idx) {
                self.visit_ts_type(ty);
            }
        }
    }

    fn visit_with_clause(&mut self, it: &WithClause<'a>) {
        let kw_len = u32::try_from(it.keyword.as_str().len()).unwrap_or(0);
        let mapped = schemas::lexical_kind(
            LexicalContext::ImportOptions,
            Kind::Token(Token::Identifier),
        );
        self.record_leaf(
            Span::new(it.span.start, it.span.start + kw_len),
            kind_bit(mapped),
        );
        walk::walk_with_clause(self, it);
    }

    fn visit_ts_import_type(&mut self, it: &TSImportType<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        self.bits |= BIT_KEYWORD;
        self.visit_string_literal(&it.source);
        if let Some(options) = &it.options {
            for prop in &options.properties {
                match prop {
                    ObjectPropertyKind::ObjectProperty(entry) => {
                        if let PropertyKey::StaticIdentifier(ident) = &entry.key
                            && ident.name == IMPORT_OPTIONS_KEY
                        {
                            self.record_native_leaf(
                                ident.span,
                                LexicalContext::ImportOptions,
                                AstKind::IdentifierName(ident),
                            );
                        } else {
                            self.visit_property_key(&entry.key);
                        }
                        self.visit_expression(&entry.value);
                    }
                    ObjectPropertyKind::SpreadProperty(spread) => {
                        self.visit_spread_element(spread);
                    }
                }
            }
        }
        if let Some(qualifier) = &it.qualifier {
            self.visit_ts_import_type_qualifier(qualifier);
        }
        if let Some(type_args) = &it.type_arguments {
            self.visit_ts_type_parameter_instantiation(type_args);
        }
    }

    fn visit_jsx_text(&mut self, it: &JSXText<'a>) {
        self.record_native_leaf(it.span, LexicalContext::Normal, AstKind::JSXText(it));
    }

    fn visit_jsx_identifier(&mut self, it: &JSXIdentifier<'a>) {
        self.record_native_leaf(it.span, LexicalContext::JsxName, AstKind::JSXIdentifier(it));
    }

    fn visit_jsx_opening_element(&mut self, it: &JSXOpeningElement<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        match &it.name {
            JSXElementName::Identifier(ident) => self.visit_jsx_identifier(ident),
            JSXElementName::IdentifierReference(ident) => {
                self.record_native_leaf(
                    ident.span,
                    LexicalContext::JsxName,
                    AstKind::IdentifierReference(ident),
                );
            }
            JSXElementName::NamespacedName(ns) => self.visit_jsx_namespaced_name(ns),
            JSXElementName::MemberExpression(mem) => self.visit_jsx_member_expression(mem),
            JSXElementName::ThisExpression(this_expr) => self.visit_this_expression(this_expr),
        }
        if let Some(type_args) = it.type_arguments.as_deref() {
            self.visit_ts_type_parameter_instantiation(type_args);
        }
        for attr in &it.attributes {
            self.visit_jsx_attribute_item(attr);
        }
    }

    fn visit_jsx_closing_element(&mut self, it: &JSXClosingElement<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        match &it.name {
            JSXElementName::Identifier(ident) => self.visit_jsx_identifier(ident),
            JSXElementName::IdentifierReference(ident) => {
                self.record_native_leaf(
                    ident.span,
                    LexicalContext::JsxName,
                    AstKind::IdentifierReference(ident),
                );
            }
            JSXElementName::NamespacedName(ns) => self.visit_jsx_namespaced_name(ns),
            JSXElementName::MemberExpression(mem) => self.visit_jsx_member_expression(mem),
            JSXElementName::ThisExpression(this_expr) => self.visit_this_expression(this_expr),
        }
    }

    fn visit_jsx_member_expression(&mut self, it: &JSXMemberExpression<'a>) {
        enum JsxMemberRoot<'a> {
            Ident(&'a IdentifierReference<'a>),
            This(&'a ThisExpression),
        }
        if self.done() == Flag::Raised {
            return;
        }
        let mut props = Vec::with_capacity(4);
        let mut cur = it;
        let root = loop {
            props.push(&cur.property);
            match &cur.object {
                JSXMemberExpressionObject::IdentifierReference(ident) => {
                    break JsxMemberRoot::Ident(ident);
                }
                JSXMemberExpressionObject::MemberExpression(mem) => {
                    cur = mem;
                }
                JSXMemberExpressionObject::ThisExpression(this_expr) => {
                    break JsxMemberRoot::This(this_expr);
                }
            }
        };
        match root {
            JsxMemberRoot::Ident(ident) => {
                self.record_native_leaf(
                    ident.span,
                    LexicalContext::JsxName,
                    AstKind::IdentifierReference(ident),
                );
            }
            JsxMemberRoot::This(this_expr) => self.visit_this_expression(this_expr),
        }
        for prop in props.into_iter().rev() {
            if self.done() == Flag::Raised {
                break;
            }
            self.visit_jsx_identifier(prop);
        }
    }

    fn visit_jsx_attribute(&mut self, it: &JSXAttribute<'a>) {
        if self.done() == Flag::Raised {
            return;
        }
        self.visit_jsx_attribute_name(&it.name);
        if let Some(val) = &it.value {
            if let JSXAttributeValue::StringLiteral(lit) = val {
                self.record_native_leaf(
                    lit.span,
                    LexicalContext::JsxString,
                    AstKind::StringLiteral(lit),
                );
            } else {
                self.visit_jsx_attribute_value(val);
            }
        }
    }
}

/// Compute the exact per-file lexical token presence mask in a single zero-allocation pass.
pub(in super::super) fn collect_token_kinds<'ast>(
    parsed: &'ast ParserReturn<'ast>,
    source: SourceText<'_>,
    source_len: Offset,
) -> KindMask {
    let mut bits = 0_u32;
    let mut gap_pos = 0_u32;
    if let Some(hb) = &parsed.program.hashbang {
        bits |= BIT_HASHBANG;
        gap_pos = hb.span.end;
    }
    let comments = &parsed.program.comments;
    for comment in comments {
        bits |= if comment.is_line() {
            BIT_LINE
        } else {
            BIT_BLOCK
        };
        if (bits & (BIT_LINE | BIT_BLOCK)) == (BIT_LINE | BIT_BLOCK) {
            break;
        }
    }
    let len = u32::from(source_len);
    let possible = possible_non_trivia_bits(&parsed.program, source);
    let mut visitor = TokenMaskVisitor {
        source,
        source_len: len,
        comments,
        cmt_idx: 0,
        gap_pos,
        bits,
        possible,
    };
    visitor.visit_program(&parsed.program);
    visitor.scan_gap_until(len);
    let mut mask = KindMask::EMPTY;
    let mut remaining = visitor.bits;
    while remaining != 0 {
        let idx = usize::try_from(remaining.trailing_zeros()).unwrap_or(usize::MAX);
        if let Some(&kind) = MASK_KINDS.get(idx) {
            mask.extend([syntax_types::kind_bits(kind)]);
        }
        remaining &= remaining - 1;
    }
    mask
}
