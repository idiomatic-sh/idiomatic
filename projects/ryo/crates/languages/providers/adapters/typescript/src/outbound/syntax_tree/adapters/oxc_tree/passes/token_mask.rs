//! Single-pass exact lexical token-kind presence mask over a live Oxc `Program`.

use super::super::constants::{LITERAL_FALSE, LITERAL_NULL, LITERAL_TRUE};
use super::super::schemas;
use super::super::types::{
    LeafTokenKind, LexicalContext, OxcBytePos, OxcKind, OxcNode, SourceText,
};
use super::{children, tokens_scan};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_ast::ast::{Comment, Program};
use oxc_parser::ParserReturn;
use oxc_span::Span;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, KindMask};
use ryo_language::{Flag, Offset};

/// Packed 17-bit lexical kind presence mask.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct TokenBitMask(pub u32);

/// Single raw byte needle searched outside comments.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct SearchByte(u8);

/// Cursor index inside a slice of comments or bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
struct ScanIdx(usize);

/// Bit flag for `Token::Boolean`.
const BIT_BOOLEAN: TokenBitMask = TokenBitMask(1_u32 << 0_u32);
/// Bit flag for `Token::Identifier`.
const BIT_IDENTIFIER: TokenBitMask = TokenBitMask(1_u32 << 1_u32);
/// Bit flag for `Token::JsxIdentifier`.
const BIT_JSX_IDENTIFIER: TokenBitMask = TokenBitMask(1_u32 << 2_u32);
/// Bit flag for `Token::PrivateIdentifier`.
const BIT_PRIVATE_IDENTIFIER: TokenBitMask = TokenBitMask(1_u32 << 3_u32);
/// Bit flag for `Token::JsxText`.
const BIT_JSX_TEXT: TokenBitMask = TokenBitMask(1_u32 << 4_u32);
/// Bit flag for `Token::Keyword`.
const BIT_KEYWORD: TokenBitMask = TokenBitMask(1_u32 << 5_u32);
/// Bit flag for `Token::Null`.
const BIT_NULL: TokenBitMask = TokenBitMask(1_u32 << 6_u32);
/// Bit flag for `Token::Numeric`.
const BIT_NUMERIC: TokenBitMask = TokenBitMask(1_u32 << 7_u32);
/// Bit flag for `Token::Punctuator`.
const BIT_PUNCTUATOR: TokenBitMask = TokenBitMask(1_u32 << 8_u32);
/// Bit flag for `Token::RegularExpression`.
const BIT_REGEX: TokenBitMask = TokenBitMask(1_u32 << 9_u32);
/// Bit flag for `Token::String`.
const BIT_STRING: TokenBitMask = TokenBitMask(1_u32 << 10_u32);
/// Bit flag for `Token::Template`.
const BIT_TEMPLATE: TokenBitMask = TokenBitMask(1_u32 << 11_u32);
/// Bit flag for `Token::Block`.
const BIT_BLOCK: TokenBitMask = TokenBitMask(1_u32 << 12_u32);
/// Bit flag for `Token::Line`.
const BIT_LINE: TokenBitMask = TokenBitMask(1_u32 << 13_u32);
/// Bit flag for `Extra::Whitespace`.
const BIT_WHITESPACE: TokenBitMask = TokenBitMask(1_u32 << 14_u32);
/// Bit flag for `Extra::Hashbang`.
const BIT_HASHBANG: TokenBitMask = TokenBitMask(1_u32 << 15_u32);
/// Bit flag for `Extra::Error`.
const BIT_ERROR: TokenBitMask = TokenBitMask(1_u32 << 16_u32);

/// Bits that can be produced by inter-leaf gaps (`Whitespace`, `Punctuator`, `Keyword`, `Identifier`).
const GAP_BITS: TokenBitMask =
    TokenBitMask(BIT_WHITESPACE.0 | BIT_PUNCTUATOR.0 | BIT_KEYWORD.0 | BIT_IDENTIFIER.0);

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
pub(super) const fn kind_bit(kind: Kind) -> TokenBitMask {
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
        Kind::Node(_) | Kind::Pattern(_) => TokenBitMask(0_u32),
    }
}

/// Convert a `OxcBytePos` span offset to `ScanIdx` clamped at `fallback` without lossy `.unwrap_or`.
#[inline]
fn pos_to_scan_idx(val: OxcBytePos, fallback: ScanIdx) -> ScanIdx {
    match usize::try_from(val.0) {
        Ok(idx) => ScanIdx(idx),
        Err(_) => fallback,
    }
}

/// Whether `needle` occurs in any byte slice of `source` outside `comments` starting at `start`.
fn has_byte_outside_comments(
    source: SourceText<'_>,
    comments: &[Comment],
    start: ScanIdx,
    needle: SearchByte,
) -> Flag {
    let bytes = source.0.as_bytes();
    if !bytes
        .get(start.0..)
        .is_some_and(|tail| tail.contains(&needle.0))
    {
        return Flag::Lowered;
    }
    if comments.is_empty() {
        return Flag::Raised;
    }
    let mut cmt_idx = 0_usize;
    let mut pos = start.0;
    while let Some(&byte) = bytes.get(pos) {
        if let Some(cmt) = comments.get(cmt_idx) {
            let lo = pos_to_scan_idx(OxcBytePos(cmt.span.start), ScanIdx(bytes.len())).0;
            let hi = pos_to_scan_idx(OxcBytePos(cmt.span.end), ScanIdx(bytes.len())).0;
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
        if byte == needle.0 {
            return Flag::Raised;
        }
        pos += 1;
    }
    Flag::Lowered
}

/// Compute the upper-bound mask of non-trivia lexical kinds in `source` using SIMD byte searches.
pub(super) fn possible_non_trivia_bits(
    program: &Program<'_>,
    source: SourceText<'_>,
) -> TokenBitMask {
    let bytes = source.0.as_bytes();
    let start = match program.hashbang.as_ref() {
        Some(hb) => pos_to_scan_idx(OxcBytePos(hb.span.end), ScanIdx(0_usize)),
        None => ScanIdx(0_usize),
    };
    let mut possible = GAP_BITS.0 | BIT_NUMERIC.0;
    if source.0.contains(LITERAL_TRUE) || source.0.contains(LITERAL_FALSE) {
        possible |= BIT_BOOLEAN.0;
    }
    if source.0.contains(LITERAL_NULL) {
        possible |= BIT_NULL.0;
    }
    if bytes.contains(&b'"') || bytes.contains(&b'\'') {
        possible |= BIT_STRING.0;
    }
    if bytes.contains(&b'`') {
        possible |= BIT_TEMPLATE.0;
    }
    if has_byte_outside_comments(source, &program.comments, start, SearchByte(b'/')) == Flag::Raised
    {
        possible |= BIT_REGEX.0;
    }
    if bytes.contains(&b'#') {
        possible |= BIT_PRIVATE_IDENTIFIER.0;
    }
    if program.source_type.is_jsx() && bytes.contains(&b'<') {
        possible |= BIT_JSX_IDENTIFIER.0 | BIT_JSX_TEXT.0;
    }
    TokenBitMask(possible)
}

/// Iterative exact token-kind scanner over a live Oxc `Program` (zero AST-depth recursion).
struct TokenMaskScanner<'a> {
    /// Full UTF-8 source text.
    source: SourceText<'a>,
    /// Source byte length.
    source_len: Offset,
    /// Comments slice from `Program` (sorted by `span.start`).
    comments: &'a [Comment],
    /// Monotone cursor into `comments` for O(1) comment skipping during gap scans.
    cmt_idx: ScanIdx,
    /// Monotone byte cursor marking the end of the last consumed opaque leaf or gap.
    gap_pos: OxcBytePos,
    /// Accumulated 17-bit lexical kind bitset.
    bits: TokenBitMask,
    /// Upper-bound bitset of non-trivia kinds possible in this file (enables early exit).
    possible: TokenBitMask,
    /// Opaque leaf spans collected during the AST walk for the post-pass gap scan.
    opaque_spans: Vec<Span>,
}

impl TokenMaskScanner<'_> {
    /// Whether every possible lexical kind for this file has already been discovered.
    #[inline]
    const fn done(&self) -> Flag {
        if (self.bits.0 & self.possible.0) == self.possible.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Pass 1: walk `root` iteratively in a single flat loop, recording opaque leaf kinds and spans.
    fn walk<'ast>(&mut self, root: OxcNode<'ast>) {
        let mut stack: Vec<OxcNode<'ast>> = Vec::with_capacity(64_usize);
        stack.push(root);
        while let Some(node) = stack.pop() {
            if self.done() == Flag::Raised {
                return;
            }
            if node.context == LexicalContext::Alias {
                continue;
            }
            if let OxcKind::Native(kind) = node.kind
                && let LeafTokenKind::Exact(mapped) =
                    schemas::classify_native_leaf(node.context, kind)
            {
                let span = Span::new(u32::from(node.span.start), u32::from(node.span.end));
                if span.start < span.end {
                    self.bits = TokenBitMask(self.bits.0 | kind_bit(mapped).0);
                    self.opaque_spans.push(span);
                }
                continue;
            }
            if node.leaf == Flag::Lowered {
                let base = stack.len();
                children::push_children(node, self.source_len, &mut stack);
                if let Some(pushed) = stack.get_mut(base..) {
                    pushed.reverse();
                }
            }
        }
    }

    /// Pass 2: sort collected opaque spans once and scan remaining non-comment gaps in a single loop.
    fn scan_all_gaps(&mut self, end: OxcBytePos) {
        if (self.bits.0 & GAP_BITS.0) == GAP_BITS.0 {
            return;
        }
        self.opaque_spans.sort_unstable_by_key(|span| span.start);
        let mut span_idx = 0_usize;
        let mut cur = self.gap_pos.0;
        while cur < end.0 && (self.bits.0 & GAP_BITS.0) != GAP_BITS.0 {
            if let Some(cmt) = self.comments.get(self.cmt_idx.0) {
                if cmt.span.end <= cur {
                    self.cmt_idx = ScanIdx(self.cmt_idx.0 + 1);
                    continue;
                }
                if cmt.span.start <= cur {
                    cur = cur.max(cmt.span.end);
                    self.cmt_idx = ScanIdx(self.cmt_idx.0 + 1);
                    continue;
                }
            }
            if let Some(opaque) = self.opaque_spans.get(span_idx) {
                if opaque.end <= cur {
                    span_idx += 1;
                    continue;
                }
                if opaque.start <= cur {
                    cur = cur.max(opaque.end);
                    span_idx += 1;
                    continue;
                }
            }
            let cmt_lim = match self.comments.get(self.cmt_idx.0) {
                Some(cmt) => cmt.span.start,
                None => end.0,
            };
            let span_lim = match self.opaque_spans.get(span_idx) {
                Some(opaque) => opaque.start,
                None => end.0,
            };
            let lim = end.0.min(cmt_lim).min(span_lim);
            let gap = tokens_scan::next_gap_token_multi_angle(
                self.source,
                OxcBytePos(cur),
                OxcBytePos(lim),
            );
            self.bits = TokenBitMask(self.bits.0 | kind_bit(gap.kind).0);
            cur = cur.max(gap.span.end);
        }
        self.gap_pos = OxcBytePos(self.gap_pos.0.max(end.0));
    }
}

/// Compute the exact per-file lexical token presence mask in a single iterative pass.
pub(in super::super) fn collect_token_kinds<'ast>(
    parsed: &'ast ParserReturn<'ast>,
    source: SourceText<'_>,
    source_len: Offset,
) -> KindMask {
    let mut bits = 0_u32;
    let mut gap_pos = 0_u32;
    if let Some(hb) = &parsed.program.hashbang {
        bits |= BIT_HASHBANG.0;
        gap_pos = hb.span.end;
    }
    let comments = &parsed.program.comments;
    for comment in comments {
        bits |= if comment.is_line() {
            BIT_LINE.0
        } else {
            BIT_BLOCK.0
        };
        if (bits & (BIT_LINE.0 | BIT_BLOCK.0)) == (BIT_LINE.0 | BIT_BLOCK.0) {
            break;
        }
    }
    let possible = possible_non_trivia_bits(&parsed.program, source);
    let mut scanner = TokenMaskScanner {
        source,
        source_len,
        comments,
        cmt_idx: ScanIdx(0_usize),
        gap_pos: OxcBytePos(gap_pos),
        bits: TokenBitMask(bits),
        possible,
        opaque_spans: Vec::new(),
    };
    scanner.walk(schemas::root_node(&parsed.program, source_len));
    scanner.scan_all_gaps(OxcBytePos(u32::from(source_len)));
    let mut mask = EMPTY_KIND_MASK;
    let mut remaining = scanner.bits.0;
    while remaining != 0 {
        if let Ok(idx) = usize::try_from(remaining.trailing_zeros())
            && let Some(&kind) = MASK_KINDS.get(idx)
        {
            mask.extend([syntax_types::kind_bits(kind)]);
        }
        remaining &= remaining - 1;
    }
    mask
}
