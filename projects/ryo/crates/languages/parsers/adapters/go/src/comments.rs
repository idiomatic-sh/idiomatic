//! Single-pass SWAR-accelerated Go lexical byte scanner for lazy raw comment capture.

use crate::constants::GO_BOM;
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
#[derive(Clone, Copy)]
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
    LineComment(usize),
    /// Inside `/*...*/` block comment opened at `start`.
    BlockComment(usize),
}

/// Non-zero when any byte lane in `word` is `0x00`.
#[inline]
const fn has_zero_byte(word: u64) -> u64 {
    word.wrapping_sub(SWAR_LO) & !word & SWAR_HI
}

/// Extract lane byte offset `0..=7` from a non-zero SWAR hit mask without `as` or fallbacks.
#[inline]
const fn hit_lane_offset(hit: u64) -> usize {
    match hit.trailing_zeros() / 8_u32 {
        0_u32 => 0_usize,
        1_u32 => 1_usize,
        2_u32 => 2_usize,
        3_u32 => 3_usize,
        4_u32 => 4_usize,
        5_u32 => 5_usize,
        6_u32 => 6_usize,
        7_u32 => 7_usize,
        _ => 8_usize,
    }
}

/// Compute 8-byte SWAR advance when no delimiter byte appears in `bytes[pos..pos+8]`.
#[inline]
fn swar_plain_step(bytes: &[u8], pos: usize) -> usize {
    if let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize))
        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
    {
        let word = u64::from_le_bytes(arr);
        let hit = has_zero_byte(word ^ WORD_SLASH)
            | has_zero_byte(word ^ WORD_DQUOTE)
            | has_zero_byte(word ^ WORD_BQUOTE)
            | has_zero_byte(word ^ WORD_SQUOTE);
        if hit == 0_u64 {
            return 8_usize;
        }
        let offset = hit_lane_offset(hit);
        if offset > 0_usize {
            return offset;
        }
    }
    0_usize
}

/// Compute 8-byte SWAR advance when `target_word` does not appear in `bytes[pos..pos+8]`.
#[inline]
fn swar_single_step(bytes: &[u8], pos: usize, target_word: u64) -> usize {
    if let Some(chunk) = bytes.get(pos..pos.saturating_add(8_usize))
        && let Ok(arr) = <[u8; 8]>::try_from(chunk)
    {
        let hit = has_zero_byte(u64::from_le_bytes(arr) ^ target_word);
        if hit == 0_u64 {
            return 8_usize;
        }
        let offset = hit_lane_offset(hit);
        if offset > 0_usize {
            return offset;
        }
    }
    0_usize
}

/// Convert a checked in-bounds byte offset into [`SourceOffset`].
#[inline]
fn to_source_offset(pos: usize) -> SourceOffset {
    match SourceOffset::try_from(pos) {
        Ok(offset) => offset,
        Err(_) => SourceOffset::from(u32::MAX),
    }
}

/// Build a [`GoCommentSpan`] for a line comment covering `start..end`.
#[inline]
fn make_line_comment(bytes: &[u8], start: usize, end: usize) -> GoCommentSpan {
    let body_start = start.saturating_add(2_usize);
    let body_end = if end > body_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r') {
        end.saturating_sub(1_usize)
    } else {
        end
    };
    GoCommentSpan {
        span: SourceSpan::new(to_source_offset(start), to_source_offset(end)),
        body: SourceSpan::new(
            to_source_offset(body_start),
            to_source_offset(body_end.max(body_start)),
        ),
    }
}

/// Build a [`GoCommentSpan`] for a closed `/*...*/` block comment spanning `start..end`.
#[inline]
fn make_block_comment(start: usize, body_end: usize, end: usize) -> GoCommentSpan {
    let body_start = start.saturating_add(2_usize);
    GoCommentSpan {
        span: SourceSpan::new(to_source_offset(start), to_source_offset(end)),
        body: SourceSpan::new(
            to_source_offset(body_start),
            to_source_offset(body_end.max(body_start)),
        ),
    }
}

/// Scan every Go line (`//`) and block (`/*...*/`) comment in source byte order, invoking `on_comment`.
///
/// Leading UTF-8 BOM bytes are skipped while preserving exact byte offsets relative to `source`.
pub fn scan_comments(source: ParserSource<'_>, mut on_comment: impl FnMut(GoCommentSpan)) {
    let text = source.as_ref();
    let bytes = text.as_bytes();
    let mut pos = if text.starts_with(GO_BOM) {
        GO_BOM.len_utf8()
    } else {
        0_usize
    };
    let mut state = GoCommentScanState::Plain;

    while let Some(&byte) = bytes.get(pos) {
        match state {
            GoCommentScanState::Plain => {
                let jump = swar_plain_step(bytes, pos);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                let next = bytes.get(pos.saturating_add(1_usize)).copied();
                match (byte, next) {
                    (b'"', _) => state = GoCommentScanState::InterpretedStr,
                    (b'`', _) => state = GoCommentScanState::RawStr,
                    (b'\'', _) => state = GoCommentScanState::RuneLit,
                    (b'/', Some(b'/')) => {
                        state = GoCommentScanState::LineComment(pos);
                        pos = pos.saturating_add(1_usize);
                    }
                    (b'/', Some(b'*')) => {
                        state = GoCommentScanState::BlockComment(pos);
                        pos = pos.saturating_add(1_usize);
                    }
                    _ => {}
                }
                pos = pos.saturating_add(1_usize);
            }
            GoCommentScanState::InterpretedStr | GoCommentScanState::RuneLit => {
                let quote = if matches!(state, GoCommentScanState::InterpretedStr) {
                    b'"'
                } else {
                    b'\''
                };
                if byte == quote {
                    state = GoCommentScanState::Plain;
                    pos = pos.saturating_add(1_usize);
                } else if byte == b'\\' {
                    pos = pos.saturating_add(2_usize);
                } else if byte == b'\n' {
                    state = GoCommentScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
            GoCommentScanState::RawStr => {
                let jump = swar_single_step(bytes, pos, WORD_BQUOTE);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                if byte == b'`' {
                    state = GoCommentScanState::Plain;
                }
                pos = pos.saturating_add(1_usize);
            }
            GoCommentScanState::LineComment(start) => {
                let jump = swar_single_step(bytes, pos, WORD_NEWLINE);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                if byte == b'\n' {
                    on_comment(make_line_comment(bytes, start, pos));
                    state = GoCommentScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
            GoCommentScanState::BlockComment(start) => {
                if byte == b'*' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'/') {
                    let end = pos.saturating_add(2_usize);
                    on_comment(make_block_comment(start, pos, end));
                    pos = end;
                    state = GoCommentScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
        }
    }

    match state {
        GoCommentScanState::LineComment(start) => {
            on_comment(make_line_comment(bytes, start, bytes.len()));
        }
        GoCommentScanState::BlockComment(start) => {
            let span = SourceSpan::new(to_source_offset(start), to_source_offset(bytes.len()));
            on_comment(GoCommentSpan { span, body: span });
        }
        GoCommentScanState::Plain
        | GoCommentScanState::InterpretedStr
        | GoCommentScanState::RawStr
        | GoCommentScanState::RuneLit => {}
    }
}

/// Append every Go line (`//`) and block (`/*...*/`) comment in source byte order into `out`.
pub fn collect_comments_into(source: ParserSource<'_>, out: &mut Vec<GoCommentSpan>) {
    scan_comments(source, |comment| out.push(comment));
}
