//! Bitmask filtering, comment-skipping byte searches, `KindMask` projection, and `#` comment collection for `ts_yaml`.

use super::super::schemas;
use super::super::types::{DocMarker, SourceText, TargetByte, YamlBytePos, YamlBytes};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{FieldChild, KindMask, TokenSelection};
use ryo_language::{ByteSpan, Flag, Offset};
use ryo_parser_yaml::{YamlCommentSpan, YamlLexToken, YamlTokenPresence, YamlTokenState};

/// Compact 32-bit filter mask over the 17 YAML lexical tokens emitted by `ts_yaml`.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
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

    /// Single-bit mask for one concrete `Token` variant.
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
    pub(super) const fn has_token(self, token: Token) -> Flag {
        self.intersects(Self::of(token))
    }

    /// Include `token`'s bit if `lex` is present in `present`.
    #[inline]
    fn add_if_present(&mut self, present: YamlTokenPresence, lex: YamlLexToken, token: Token) {
        if present.contains(lex) == YamlTokenState::Present {
            self.0 |= Self::of(token).0;
        }
    }

    /// Convert parser-computed `YamlTokenPresence` into a `TokenBits` mask in O(1).
    pub(super) fn from_presence(present: YamlTokenPresence) -> Self {
        let mut bits = Self::EMPTY;
        bits.add_if_present(present, YamlLexToken::DocStart, Token::DocStart);
        bits.add_if_present(present, YamlLexToken::DocEnd, Token::DocEnd);
        bits.add_if_present(present, YamlLexToken::LBrace, Token::LBrace);
        bits.add_if_present(present, YamlLexToken::RBrace, Token::RBrace);
        bits.add_if_present(present, YamlLexToken::LBracket, Token::LBracket);
        bits.add_if_present(present, YamlLexToken::RBracket, Token::RBracket);
        bits.add_if_present(present, YamlLexToken::Colon, Token::Colon);
        bits.add_if_present(present, YamlLexToken::Comma, Token::Comma);
        bits.add_if_present(present, YamlLexToken::Dash, Token::Dash);
        bits.add_if_present(present, YamlLexToken::Question, Token::Question);
        bits.add_if_present(present, YamlLexToken::Ampersand, Token::Ampersand);
        bits.add_if_present(present, YamlLexToken::Star, Token::Star);
        bits.add_if_present(present, YamlLexToken::Pipe, Token::Pipe);
        bits.add_if_present(present, YamlLexToken::Greater, Token::Greater);
        bits.add_if_present(present, YamlLexToken::SingleQuote, Token::SingleQuote);
        bits.add_if_present(present, YamlLexToken::DoubleQuote, Token::DoubleQuote);
        bits.add_if_present(present, YamlLexToken::Comment, Token::Comment);
        bits
    }

    /// Convert a caller `TokenSelection` into a `TokenBits` mask in O(1).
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
    pub(super) start: YamlBytePos,
    /// Exclusive UTF-8 end byte offset.
    pub(super) end: YamlBytePos,
}

impl TokenRange {
    /// Unbounded byte window accepting all tokens in a file.
    pub(super) const FULL: Self = Self {
        start: YamlBytePos(0_u32),
        end: YamlBytePos(u32::MAX),
    };

    /// Whether `[start, end)` is fully contained inside `self`.
    #[inline]
    pub(super) const fn encloses(self, start: YamlBytePos, end: YamlBytePos) -> Flag {
        if start.0 >= self.start.0 && end.0 <= self.end.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Cohesive builder projecting `YamlTokenPresence` into a vocabulary `KindMask` without loops.
struct KindMaskBuilder {
    /// Accumulated vocabulary bitset.
    mask: KindMask,
}

impl KindMaskBuilder {
    /// Set `kind` in `self.mask` if `lex` is present in `present`.
    #[inline]
    fn record(&mut self, present: YamlTokenPresence, lex: YamlLexToken, kind: Kind) {
        if present.contains(lex) == YamlTokenState::Present {
            self.mask.extend([syntax_types::kind_bits(kind)]);
        }
    }
}

/// Build the exact file-level lexical `KindMask` in O(1) directly from `YamlTokenPresence`.
pub(in super::super) fn token_kind_mask(present: YamlTokenPresence) -> KindMask {
    let mut builder = KindMaskBuilder {
        mask: KindMask::EMPTY,
    };
    builder.record(
        present,
        YamlLexToken::DocStart,
        Kind::Token(Token::DocStart),
    );
    builder.record(present, YamlLexToken::DocEnd, Kind::Token(Token::DocEnd));
    builder.record(present, YamlLexToken::LBrace, Kind::Token(Token::LBrace));
    builder.record(present, YamlLexToken::RBrace, Kind::Token(Token::RBrace));
    builder.record(
        present,
        YamlLexToken::LBracket,
        Kind::Token(Token::LBracket),
    );
    builder.record(
        present,
        YamlLexToken::RBracket,
        Kind::Token(Token::RBracket),
    );
    builder.record(present, YamlLexToken::Colon, Kind::Token(Token::Colon));
    builder.record(present, YamlLexToken::Comma, Kind::Token(Token::Comma));
    builder.record(present, YamlLexToken::Dash, Kind::Token(Token::Dash));
    builder.record(
        present,
        YamlLexToken::Question,
        Kind::Token(Token::Question),
    );
    builder.record(
        present,
        YamlLexToken::Ampersand,
        Kind::Token(Token::Ampersand),
    );
    builder.record(present, YamlLexToken::Star, Kind::Token(Token::Star));
    builder.record(present, YamlLexToken::Pipe, Kind::Token(Token::Pipe));
    builder.record(present, YamlLexToken::Greater, Kind::Token(Token::Greater));
    builder.record(
        present,
        YamlLexToken::SingleQuote,
        Kind::Token(Token::SingleQuote),
    );
    builder.record(
        present,
        YamlLexToken::DoubleQuote,
        Kind::Token(Token::DoubleQuote),
    );
    builder.record(present, YamlLexToken::Comment, Kind::Token(Token::Comment));
    builder.record(present, YamlLexToken::Whitespace, Kind::Extra(Extra::Ws));
    builder.mask
}

/// Find the byte offset of the first `target` byte in `bytes[lo..hi]` outside `comments`.
pub(super) fn find_byte_outside_comments(
    bytes: YamlBytes<'_>,
    comments: &[YamlCommentSpan],
    lo: YamlBytePos,
    hi: YamlBytePos,
    target: TargetByte,
) -> FieldChild<YamlBytePos> {
    let start = schemas::u32_to_usize(lo.0);
    let end = schemas::u32_to_usize(hi.0).min(bytes.0.len());
    let mut c_idx = comments.partition_point(|comment| u32::from(comment.end) <= lo.0);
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
        if bytes.0.get(pos) == Some(&target.0) {
            if let Ok(found) = u32::try_from(pos) {
                return FieldChild::Single(YamlBytePos(found));
            }
            return FieldChild::Absent;
        }
    }
    FieldChild::Absent
}

/// Find a 3-byte document marker (`---` or `...`) in `bytes[lo..hi]` outside `comments`.
pub(super) fn find_marker_outside_comments(
    bytes: YamlBytes<'_>,
    comments: &[YamlCommentSpan],
    lo: YamlBytePos,
    hi: YamlBytePos,
    marker: DocMarker,
) -> FieldChild<YamlBytePos> {
    let mut pos = schemas::u32_to_usize(lo.0);
    let end = schemas::u32_to_usize(hi.0).min(bytes.0.len());
    let mut c_idx = comments.partition_point(|comment| u32::from(comment.end) <= lo.0);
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
        if bytes.0.get(pos..pos.saturating_add(3_usize)) == Some(marker.0.as_slice()) {
            if let Ok(found) = u32::try_from(pos) {
                return FieldChild::Single(YamlBytePos(found));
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
