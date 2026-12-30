//! Single-pass SWAR-accelerated Go lexical byte scanner for lazy raw comment capture.

use crate::constants::GO_BOM;
use crate::schema::{GoByteCount, GoBytePos, GoSourceBytes, GoSwarWord};
use crate::syntax::GoCommentSpan;
use ryo_parser::{ParserSource, SourceOffset, SourceSpan};

/// Bitmask with `0x01` in every lane of a 64-bit SWAR word.
const SWAR_LO: u64 = 0x0101_0101_0101_0101_u64;
/// Bitmask with `0x80` in every lane of a 64-bit SWAR word.
const SWAR_HI: u64 = 0x8080_8080_8080_8080_u64;
/// Replicated `/` byte across 8 lanes.
const WORD_SLASH: u64 = 0x2f2f_2f2f_2f2f_2f2f_u64;
/// Replicated `"` byte across 8 lanes.
const WORD_DQUOTE: u64 = 0x2222_2222_2222_2222_u64;
/// Replicated `` ` `` byte across 8 lanes.
const WORD_BQUOTE: u64 = 0x6060_6060_6060_6060_u64;
/// Replicated `'` byte across 8 lanes.
const WORD_SQUOTE: u64 = 0x2727_2727_2727_2727_u64;
/// Replicated `\n` byte across 8 lanes.
const WORD_NEWLINE: u64 = 0x0a0a_0a0a_0a0a_0a0a_u64;

/// Single-pass lexical state for comment scanning without nested loops.
#[derive(Clone, Copy, Debug)]
enum GoCommentScanState {
    /// Scanning ordinary Go source code outside strings and comments.
    Plain,
    /// Inside `"..."` interpreted string literal.
    InterpretedStr,
    /// Inside `` `...` `` raw string literal.
    RawStr,
    /// Inside `'...'` rune literal.
    RuneLit,
    /// Inside `//...` line comment opened at `start`.
    LineComment(GoBytePos),
    /// Inside `/*...*/` block comment opened at `start`.
    BlockComment(GoBytePos),
}

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: GoSwarWord) -> GoSwarWord {
    GoSwarWord(word.0.wrapping_sub(SWAR_LO) & !word.0 & SWAR_HI)
}

/// Extract lane byte offset `0..=7` from a non-zero SWAR hit mask without `as` or fallbacks.
#[inline]
const fn hit_lane_offset(hit: GoSwarWord) -> GoByteCount {
    let lane = match hit.0.trailing_zeros() / 8_u32 {
        0_u32 => 0_usize,
        1_u32 => 1_usize,
        2_u32 => 2_usize,
        3_u32 => 3_usize,
        4_u32 => 4_usize,
        5_u32 => 5_usize,
        6_u32 => 6_usize,
        7_u32 => 7_usize,
        _ => 8_usize,
    };
    GoByteCount(lane)
}

/// Compute 8-byte SWAR advance when no delimiter byte appears in `bytes[pos..pos+8]`.
#[inline]
fn swar_plain_step(bytes: GoSourceBytes<'_>, pos: GoBytePos) -> GoByteCount {
    if let Some(chunk) = bytes.0.get(pos.0..pos.0.saturating_add(8_usize))
        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
    {
        let word = u64::from_le_bytes(arr);
        let hit = GoSwarWord(
            has_zero_byte(GoSwarWord(word ^ WORD_SLASH)).0
                | has_zero_byte(GoSwarWord(word ^ WORD_DQUOTE)).0
                | has_zero_byte(GoSwarWord(word ^ WORD_BQUOTE)).0
                | has_zero_byte(GoSwarWord(word ^ WORD_SQUOTE)).0,
        );
        if hit.0 == 0_u64 {
            return GoByteCount(8_usize);
        }
        let offset = hit_lane_offset(hit);
        if offset.0 > 0_usize {
            return offset;
        }
    }
    GoByteCount(0_usize)
}

/// Compute 8-byte SWAR advance when `target_word` does not appear in `bytes[pos..pos+8]`.
#[inline]
fn swar_single_step(
    bytes: GoSourceBytes<'_>,
    pos: GoBytePos,
    target_word: GoSwarWord,
) -> GoByteCount {
    if let Some(chunk) = bytes.0.get(pos.0..pos.0.saturating_add(8_usize))
        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
    {
        let hit = has_zero_byte(GoSwarWord(u64::from_le_bytes(arr) ^ target_word.0));
        if hit.0 == 0_u64 {
            return GoByteCount(8_usize);
        }
        let offset = hit_lane_offset(hit);
        if offset.0 > 0_usize {
            return offset;
        }
    }
    GoByteCount(0_usize)
}

/// Convert a checked in-bounds byte offset into [`SourceOffset`].
#[inline]
fn to_source_offset(pos: GoBytePos) -> SourceOffset {
    match SourceOffset::try_from(pos.0) {
        Ok(offset) => offset,
        Err(_) => SourceOffset::from(u32::MAX),
    }
}

/// Build a [`GoCommentSpan`] for a line comment covering `start..end`.
#[inline]
fn make_line_comment(bytes: GoSourceBytes<'_>, start: GoBytePos, end: GoBytePos) -> GoCommentSpan {
    let body_start = start.add_two();
    let body_end =
        if end.0 > body_start.0 && bytes.0.get(end.0.saturating_sub(1_usize)) == Some(&b'\r') {
            GoBytePos(end.0.saturating_sub(1_usize))
        } else {
            end
        };
    GoCommentSpan {
        span: SourceSpan::new(to_source_offset(start), to_source_offset(end)),
        body: SourceSpan::new(
            to_source_offset(body_start),
            to_source_offset(GoBytePos(body_end.0.max(body_start.0))),
        ),
    }
}

/// Build a [`GoCommentSpan`] for a closed `/*...*/` block comment spanning `start..end`.
#[inline]
fn make_block_comment(start: GoBytePos, body_end: GoBytePos, end: GoBytePos) -> GoCommentSpan {
    let body_start = start.add_two();
    GoCommentSpan {
        span: SourceSpan::new(to_source_offset(start), to_source_offset(end)),
        body: SourceSpan::new(
            to_source_offset(body_start),
            to_source_offset(GoBytePos(body_end.0.max(body_start.0))),
        ),
    }
}

/// Lazy SWAR-accelerated iterator yielding every Go line (`//`) and block (`/*...*/`) comment in byte order.
#[derive(Clone, Copy, Debug)]
pub struct GoCommentScanner<'a> {
    /// Raw UTF-8 source bytes.
    bytes: GoSourceBytes<'a>,
    /// Current byte cursor position.
    pos: GoBytePos,
    /// Active lexical state across calls to `next()`.
    state: GoCommentScanState,
}

impl Iterator for GoCommentScanner<'_> {
    type Item = GoCommentSpan;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(&byte) = self.bytes.0.get(self.pos.0) {
            match self.state {
                GoCommentScanState::Plain => {
                    let jump = swar_plain_step(self.bytes, self.pos);
                    if jump.0 > 0_usize {
                        self.pos = self.pos.add(GoBytePos(jump.0));
                        continue;
                    }
                    let next = self.bytes.0.get(self.pos.add_one().0).copied();
                    match (byte, next) {
                        (b'"', _) => self.state = GoCommentScanState::InterpretedStr,
                        (b'`', _) => self.state = GoCommentScanState::RawStr,
                        (b'\'', _) => self.state = GoCommentScanState::RuneLit,
                        (b'/', Some(b'/')) => {
                            self.state = GoCommentScanState::LineComment(self.pos);
                            self.pos = self.pos.add_one();
                        }
                        (b'/', Some(b'*')) => {
                            self.state = GoCommentScanState::BlockComment(self.pos);
                            self.pos = self.pos.add_one();
                        }
                        _ => {}
                    }
                    self.pos = self.pos.add_one();
                }
                GoCommentScanState::InterpretedStr | GoCommentScanState::RuneLit => {
                    let quote = if matches!(self.state, GoCommentScanState::InterpretedStr) {
                        b'"'
                    } else {
                        b'\''
                    };
                    if byte == quote {
                        self.state = GoCommentScanState::Plain;
                        self.pos = self.pos.add_one();
                    } else if byte == b'\\' {
                        self.pos = self.pos.add_two();
                    } else if byte == b'\n' {
                        self.state = GoCommentScanState::Plain;
                    } else {
                        self.pos = self.pos.add_one();
                    }
                }
                GoCommentScanState::RawStr => {
                    let jump = swar_single_step(self.bytes, self.pos, GoSwarWord(WORD_BQUOTE));
                    if jump.0 > 0_usize {
                        self.pos = self.pos.add(GoBytePos(jump.0));
                        continue;
                    }
                    if byte == b'`' {
                        self.state = GoCommentScanState::Plain;
                    }
                    self.pos = self.pos.add_one();
                }
                GoCommentScanState::LineComment(start) => {
                    let jump = swar_single_step(self.bytes, self.pos, GoSwarWord(WORD_NEWLINE));
                    if jump.0 > 0_usize {
                        self.pos = self.pos.add(GoBytePos(jump.0));
                        continue;
                    }
                    if byte == b'\n' {
                        let comment = make_line_comment(self.bytes, start, self.pos);
                        self.state = GoCommentScanState::Plain;
                        self.pos = self.pos.add_one();
                        return Some(comment);
                    }
                    self.pos = self.pos.add_one();
                }
                GoCommentScanState::BlockComment(start) => {
                    if byte == b'*' && self.bytes.0.get(self.pos.add_one().0) == Some(&b'/') {
                        let end = self.pos.add_two();
                        let comment = make_block_comment(start, self.pos, end);
                        self.pos = end;
                        self.state = GoCommentScanState::Plain;
                        return Some(comment);
                    }
                    self.pos = self.pos.add_one();
                }
            }
        }

        let eof = GoBytePos(self.bytes.0.len());
        match self.state {
            GoCommentScanState::LineComment(start) => {
                self.state = GoCommentScanState::Plain;
                Some(make_line_comment(self.bytes, start, eof))
            }
            GoCommentScanState::BlockComment(start) => {
                self.state = GoCommentScanState::Plain;
                let span = SourceSpan::new(to_source_offset(start), to_source_offset(eof));
                Some(GoCommentSpan { span, body: span })
            }
            GoCommentScanState::Plain
            | GoCommentScanState::InterpretedStr
            | GoCommentScanState::RawStr
            | GoCommentScanState::RuneLit => None,
        }
    }
}

/// Create a lazy SWAR iterator scanning every Go line (`//`) and block (`/*...*/`) comment in byte order.
///
/// Leading UTF-8 BOM bytes are skipped while preserving exact byte offsets relative to `source`.
#[must_use = "returns a lazy iterator over Go comments in source byte order"]
pub fn scan_comments(source: ParserSource<'_>) -> GoCommentScanner<'_> {
    let text: &str = source.into();
    let pos = if text.starts_with(GO_BOM) {
        GoBytePos(GO_BOM.len_utf8())
    } else {
        GoBytePos::ZERO
    };
    GoCommentScanner {
        bytes: GoSourceBytes(text.as_bytes()),
        pos,
        state: GoCommentScanState::Plain,
    }
}

/// Append every Go line (`//`) and block (`/*...*/`) comment in source byte order into `out`.
pub fn collect_comments_into(source: ParserSource<'_>, out: &mut Vec<GoCommentSpan>) {
    out.extend(scan_comments(source));
}
