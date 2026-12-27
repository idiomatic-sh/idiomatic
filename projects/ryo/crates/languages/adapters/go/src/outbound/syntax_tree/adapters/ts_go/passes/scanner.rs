//! Single-pass SWAR-accelerated Go lexical byte scanner for lazy raw comment collection.

use super::super::schemas;
use super::super::types::SourceText;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::{ByteSpan, Offset};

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
enum ScanState {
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
        let offset = usize::try_from(hit.trailing_zeros() / 8_u32).unwrap_or(0_usize);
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
        let offset = usize::try_from(hit.trailing_zeros() / 8_u32).unwrap_or(0_usize);
        if offset > 0_usize {
            return offset;
        }
    }
    0_usize
}

/// Build a [`RawComment`] for a line comment covering `start..end`.
#[inline]
fn make_line_comment(bytes: &[u8], start: usize, end: usize, bom: Offset) -> RawComment {
    let body_start = start.saturating_add(2_usize);
    let body_end = if end > body_start && bytes.get(end.saturating_sub(1_usize)) == Some(&b'\r') {
        end.saturating_sub(1_usize)
    } else {
        end
    };
    RawComment {
        span: ByteSpan {
            start: schemas::to_offset(start, bom),
            end: schemas::to_offset(end, bom),
        },
        body: ByteSpan {
            start: schemas::to_offset(body_start, bom),
            end: schemas::to_offset(body_end.max(body_start), bom),
        },
    }
}

/// Build a [`RawComment`] for a closed `/*...*/` block comment spanning `start..end`.
#[inline]
fn make_block_comment(start: usize, body_end: usize, end: usize, bom: Offset) -> RawComment {
    let body_start = start.saturating_add(2_usize);
    RawComment {
        span: ByteSpan {
            start: schemas::to_offset(start, bom),
            end: schemas::to_offset(end, bom),
        },
        body: ByteSpan {
            start: schemas::to_offset(body_start, bom),
            end: schemas::to_offset(body_end.max(body_start), bom),
        },
    }
}

/// Collect every Go line (`//`) and block (`/*...*/`) comment in source byte order into `out`.
pub(in super::super) fn collect_comments_into(
    source: SourceText<'_>,
    bom: Offset,
    out: &mut Vec<RawComment>,
) {
    let bytes = source.0.as_bytes();
    let mut pos = 0_usize;
    let mut state = ScanState::Plain;

    while let Some(&byte) = bytes.get(pos) {
        match state {
            ScanState::Plain => {
                let jump = swar_plain_step(bytes, pos);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                let next = bytes.get(pos.saturating_add(1_usize)).copied();
                match (byte, next) {
                    (b'"', _) => state = ScanState::InterpretedStr,
                    (b'`', _) => state = ScanState::RawStr,
                    (b'\'', _) => state = ScanState::RuneLit,
                    (b'/', Some(b'/')) => {
                        state = ScanState::LineComment(pos);
                        pos = pos.saturating_add(1_usize);
                    }
                    (b'/', Some(b'*')) => {
                        state = ScanState::BlockComment(pos);
                        pos = pos.saturating_add(1_usize);
                    }
                    _ => {}
                }
                pos = pos.saturating_add(1_usize);
            }
            ScanState::InterpretedStr | ScanState::RuneLit => {
                let quote = if matches!(state, ScanState::InterpretedStr) {
                    b'"'
                } else {
                    b'\''
                };
                if byte == quote {
                    state = ScanState::Plain;
                    pos = pos.saturating_add(1_usize);
                } else if byte == b'\\' {
                    pos = pos.saturating_add(2_usize);
                } else if byte == b'\n' {
                    state = ScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
            ScanState::RawStr => {
                let jump = swar_single_step(bytes, pos, WORD_BQUOTE);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                if byte == b'`' {
                    state = ScanState::Plain;
                }
                pos = pos.saturating_add(1_usize);
            }
            ScanState::LineComment(start) => {
                let jump = swar_single_step(bytes, pos, WORD_NEWLINE);
                if jump > 0_usize {
                    pos = pos.saturating_add(jump);
                    continue;
                }
                if byte == b'\n' {
                    out.push(make_line_comment(bytes, start, pos, bom));
                    state = ScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
            ScanState::BlockComment(start) => {
                if byte == b'*' && bytes.get(pos.saturating_add(1_usize)) == Some(&b'/') {
                    let end = pos.saturating_add(2_usize);
                    out.push(make_block_comment(start, pos, end, bom));
                    pos = end;
                    state = ScanState::Plain;
                } else {
                    pos = pos.saturating_add(1_usize);
                }
            }
        }
    }

    match state {
        ScanState::LineComment(start) => {
            out.push(make_line_comment(bytes, start, bytes.len(), bom));
        }
        ScanState::BlockComment(start) => {
            let span = ByteSpan {
                start: schemas::to_offset(start, bom),
                end: schemas::to_offset(bytes.len(), bom),
            };
            out.push(RawComment { span, body: span });
        }
        ScanState::Plain | ScanState::InterpretedStr | ScanState::RawStr | ScanState::RuneLit => {}
    }
}

#[cfg(test)]
#[path = "scanner_test.rs"]
mod tests;
