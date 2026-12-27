//! Bitmask filtering, comment-skipping byte searches, `KindMask` projection, and `#` comment collection for `ts_yaml`.

use super::super::schemas;
use super::super::types::{FlatYamlNode, SourceText};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, KindMask, TokenSelection};
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_parser_yaml::{
    YamlCommentSpan, YamlLexToken, YamlNodeFlagEntry, YamlTokenPresence, YamlTokenState,
};

/// Borrowed YAML AST and metadata view for zero-cache lexical token queries.
#[derive(Clone, Copy)]
pub(in super::super) struct TokenView<'a> {
    /// Flat preorder AST nodes.
    pub(in super::super) nodes: &'a [FlatYamlNode],
    /// Sparse sorted per-node scalar/document auxiliary flags.
    pub(in super::super) node_flags: &'a [YamlNodeFlagEntry],
    /// Sorted `#` comment spans captured during parsing.
    pub(in super::super) comments: &'a [YamlCommentSpan],
    /// Borrowed UTF-8 YAML source text.
    pub(in super::super) source: SourceText<'a>,
    /// Compact 4-byte bitset of YAML 1.2 lexical tokens observed during parsing.
    pub(in super::super) present: YamlTokenPresence,
}

/// Compact 32-bit filter mask over the 17 YAML lexical tokens emitted by `ts_yaml`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TokenBits(u32);

impl TokenBits {
    /// Empty mask matching zero tokens.
    pub(super) const EMPTY: Self = Self(0_u32);
    /// Mask matching only `Token::Comment`.
    pub(super) const COMMENT: Self = Self(1_u32 << 16_u32);
    /// Mask matching all 16 significant YAML tokens (excluding `Comment`).
    pub(super) const SIGNIFICANT: Self = Self((1_u32 << 16_u32) - 1_u32);
    /// Mask matching all 17 YAML tokens (significant + `Comment`).
    pub(super) const ALL: Self = Self((1_u32 << 17_u32) - 1_u32);

    /// Single-bit mask for one concrete [`Token`] variant.
    #[inline]
    pub(super) const fn of(token: Token) -> Self {
        match token {
            Token::DocStart => Self(1_u32 << 0_u32),
            Token::DocEnd => Self(1_u32 << 1_u32),
            Token::LBrace => Self(1_u32 << 2_u32),
            Token::RBrace => Self(1_u32 << 3_u32),
            Token::LBracket => Self(1_u32 << 4_u32),
            Token::RBracket => Self(1_u32 << 5_u32),
            Token::Colon => Self(1_u32 << 6_u32),
            Token::Comma => Self(1_u32 << 7_u32),
            Token::Dash => Self(1_u32 << 8_u32),
            Token::Question => Self(1_u32 << 9_u32),
            Token::Ampersand => Self(1_u32 << 10_u32),
            Token::Star => Self(1_u32 << 11_u32),
            Token::Pipe => Self(1_u32 << 12_u32),
            Token::Greater => Self(1_u32 << 13_u32),
            Token::SingleQuote => Self(1_u32 << 14_u32),
            Token::DoubleQuote => Self(1_u32 << 15_u32),
            Token::Comment => Self::COMMENT,
            Token::PunctLex | Token::ErrorLex => Self::EMPTY,
        }
    }

    /// Bitwise intersection of two masks.
    #[inline]
    pub(super) const fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Whether no bits are set.
    #[inline]
    pub(super) const fn is_empty(self) -> Flag {
        if self.0 == 0_u32 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether `self` and `other` share at least one raised bit.
    #[inline]
    pub(super) const fn intersects(self, other: Self) -> Flag {
        if (self.0 & other.0) != 0_u32 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether `token` is selected by `self`.
    #[inline]
    pub(super) const fn contains(self, token: Token) -> Flag {
        self.intersects(Self::of(token))
    }

    /// Convert parser-computed [`YamlTokenPresence`] into a [`TokenBits`] mask in O(1).
    pub(super) fn from_presence(present: YamlTokenPresence) -> Self {
        let mut bits = 0_u32;
        for (lex, tok) in [
            (YamlLexToken::DocStart, Token::DocStart),
            (YamlLexToken::DocEnd, Token::DocEnd),
            (YamlLexToken::LBrace, Token::LBrace),
            (YamlLexToken::RBrace, Token::RBrace),
            (YamlLexToken::LBracket, Token::LBracket),
            (YamlLexToken::RBracket, Token::RBracket),
            (YamlLexToken::Colon, Token::Colon),
            (YamlLexToken::Comma, Token::Comma),
            (YamlLexToken::Dash, Token::Dash),
            (YamlLexToken::Question, Token::Question),
            (YamlLexToken::Ampersand, Token::Ampersand),
            (YamlLexToken::Star, Token::Star),
            (YamlLexToken::Pipe, Token::Pipe),
            (YamlLexToken::Greater, Token::Greater),
            (YamlLexToken::SingleQuote, Token::SingleQuote),
            (YamlLexToken::DoubleQuote, Token::DoubleQuote),
            (YamlLexToken::Comment, Token::Comment),
        ] {
            if present.contains(lex) == YamlTokenState::Present {
                bits |= Self::of(tok).0;
            }
        }
        Self(bits)
    }

    /// Convert a caller [`TokenSelection`] into a [`TokenBits`] mask in O(1).
    pub(super) fn from_selection(selection: TokenSelection) -> Self {
        match selection {
            TokenSelection::All => Self::ALL,
            TokenSelection::SignificantOnly => Self::SIGNIFICANT,
            TokenSelection::Only(mask) => {
                let mut bits = 0_u32;
                for tok in [
                    Token::DocStart,
                    Token::DocEnd,
                    Token::LBrace,
                    Token::RBrace,
                    Token::LBracket,
                    Token::RBracket,
                    Token::Colon,
                    Token::Comma,
                    Token::Dash,
                    Token::Question,
                    Token::Ampersand,
                    Token::Star,
                    Token::Pipe,
                    Token::Greater,
                    Token::SingleQuote,
                    Token::DoubleQuote,
                    Token::Comment,
                ] {
                    if mask[syntax_types::kind_bits(Kind::Token(tok))] == Flag::Raised {
                        bits |= Self::of(tok).0;
                    }
                }
                Self(bits)
            }
        }
    }
}

/// Half-open UTF-8 byte filter window applied while streaming tokens directly into `out`.
#[derive(Clone, Copy)]
pub(super) struct TokenRange {
    /// Inclusive UTF-8 start byte offset.
    pub(super) start: u32,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: u32,
}

impl TokenRange {
    /// Unbounded byte window accepting all tokens in a file.
    pub(super) const FULL: Self = Self {
        start: 0_u32,
        end: u32::MAX,
    };

    /// Whether `[start, end)` is fully contained inside `self`.
    #[inline]
    pub(super) const fn contains(self, start: u32, end: u32) -> Flag {
        if start >= self.start && end <= self.end {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Build the exact file-level lexical `KindMask` in O(1) directly from `YamlTokenPresence`.
pub(in super::super) fn token_kind_mask(present: YamlTokenPresence) -> KindMask {
    let mut mask = KindMask::EMPTY;
    for (lex, kind) in [
        (YamlLexToken::DocStart, Kind::Token(Token::DocStart)),
        (YamlLexToken::DocEnd, Kind::Token(Token::DocEnd)),
        (YamlLexToken::LBrace, Kind::Token(Token::LBrace)),
        (YamlLexToken::RBrace, Kind::Token(Token::RBrace)),
        (YamlLexToken::LBracket, Kind::Token(Token::LBracket)),
        (YamlLexToken::RBracket, Kind::Token(Token::RBracket)),
        (YamlLexToken::Colon, Kind::Token(Token::Colon)),
        (YamlLexToken::Comma, Kind::Token(Token::Comma)),
        (YamlLexToken::Dash, Kind::Token(Token::Dash)),
        (YamlLexToken::Question, Kind::Token(Token::Question)),
        (YamlLexToken::Ampersand, Kind::Token(Token::Ampersand)),
        (YamlLexToken::Star, Kind::Token(Token::Star)),
        (YamlLexToken::Pipe, Kind::Token(Token::Pipe)),
        (YamlLexToken::Greater, Kind::Token(Token::Greater)),
        (YamlLexToken::SingleQuote, Kind::Token(Token::SingleQuote)),
        (YamlLexToken::DoubleQuote, Kind::Token(Token::DoubleQuote)),
        (YamlLexToken::Comment, Kind::Token(Token::Comment)),
        (YamlLexToken::Whitespace, Kind::Extra(Extra::Ws)),
    ] {
        if present.contains(lex) == YamlTokenState::Present {
            mask.extend([syntax_types::kind_bits(kind)]);
        }
    }
    mask
}

/// Find the byte offset of the first `target` byte in `bytes[lo..hi]` outside `comments`.
pub(super) fn find_byte_outside_comments(
    bytes: &[u8],
    comments: &[YamlCommentSpan],
    lo: u32,
    hi: u32,
    target: u8,
) -> FieldChild<u32> {
    let start = schemas::u32_to_usize(lo);
    let end = schemas::u32_to_usize(hi).min(bytes.len());
    let mut c_idx = comments.partition_point(|comment| u32::from(comment.end) <= lo);
    let mut skip_until = 0_usize;
    for pos in start..end {
        if pos < skip_until {
            continue;
        }
        if let Some(&comment) = comments.get(c_idx) {
            let c_start = schemas::u32_to_usize(u32::from(comment.start));
            let c_end = schemas::u32_to_usize(u32::from(comment.end));
            if pos >= c_start && pos < c_end {
                skip_until = c_end;
                c_idx = c_idx.saturating_add(1_usize);
                continue;
            }
        }
        if bytes.get(pos) == Some(&target) {
            if let Ok(found) = u32::try_from(pos) {
                return FieldChild::Single(found);
            }
            return FieldChild::Absent;
        }
    }
    FieldChild::Absent
}

/// Find a 3-byte document marker (`---` or `...`) in `bytes[lo..hi]` outside `comments`.
pub(super) fn find_marker_outside_comments(
    bytes: &[u8],
    comments: &[YamlCommentSpan],
    lo: u32,
    hi: u32,
    marker: [u8; 3],
) -> FieldChild<u32> {
    let mut pos = schemas::u32_to_usize(lo);
    let end = schemas::u32_to_usize(hi).min(bytes.len());
    let mut c_idx = comments.partition_point(|comment| u32::from(comment.end) <= lo);
    while pos.saturating_add(3_usize) <= end {
        if let Some(&comment) = comments.get(c_idx) {
            let c_start = schemas::u32_to_usize(u32::from(comment.start));
            let c_end = schemas::u32_to_usize(u32::from(comment.end));
            if pos >= c_start && pos < c_end {
                pos = c_end;
                c_idx = c_idx.saturating_add(1_usize);
                continue;
            }
        }
        if bytes.get(pos..pos.saturating_add(3_usize)) == Some(marker.as_slice()) {
            if let Ok(found) = u32::try_from(pos) {
                return FieldChild::Single(found);
            }
            return FieldChild::Absent;
        }
        pos = pos.saturating_add(1_usize);
    }
    FieldChild::Absent
}

/// Lazily materialize `#` comments in byte order into `out` with the leading `#` stripped from `body`.
pub(in super::super) fn collect_comments_into(
    comment_spans: &[YamlCommentSpan],
    source: SourceText<'_>,
    out: &mut Vec<RawComment>,
) {
    out.clear();
    if comment_spans.is_empty() {
        return;
    }
    out.reserve(comment_spans.len());
    for &comment in comment_spans {
        let start_u32 = u32::from(comment.start);
        let end_u32 = u32::from(comment.end);
        let start = schemas::u32_to_usize(start_u32);
        let body_start = if source.0.as_bytes().get(start) == Some(&b'#') {
            start_u32.saturating_add(1_u32).min(end_u32)
        } else {
            start_u32
        };
        out.push(RawComment {
            span: ByteSpan {
                start: Offset::from(start_u32),
                end: Offset::from(end_u32),
            },
            body: ByteSpan {
                start: Offset::from(body_start),
                end: Offset::from(end_u32),
            },
        });
    }
}
