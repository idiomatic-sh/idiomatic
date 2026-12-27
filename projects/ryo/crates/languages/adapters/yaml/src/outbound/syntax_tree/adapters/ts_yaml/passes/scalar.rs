//! Zero-intermediate-Vec YAML 1.2 quoted, plain-folded, and block scalar decoders.

use super::super::schemas;
use super::super::types::{
    BlockChomp, BlockScalarInfo, BlockStyle, EscapedCodePoint, FactMiss, FlatYamlNode, HexDigits,
    SourceText,
};
use core::str::Chars;
use ryo_language::Flag;

/// Previous non-empty content line category while folding a YAML 1.2 `>` block scalar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevFoldLine {
    /// No non-empty content line emitted yet.
    None,
    /// Previous non-empty line started with a non-whitespace character (foldable).
    Normal,
    /// Previous non-empty line started with space or tab (more-indented, non-foldable).
    MoreIndented,
}

/// Whether a literal block scalar or folded plain scalar has already emitted content.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LiteralLineState {
    /// No non-empty content line emitted yet.
    BeforeFirst,
    /// At least one non-empty content line has been emitted.
    AfterContent,
}

/// Stateful character cursor reading fixed-width hexadecimal escape digits.
struct HexReader<'a> {
    /// Remaining character iterator over a double-quoted scalar body.
    chars: Chars<'a>,
}

impl HexReader<'_> {
    /// Read `count` hex digits from `self.chars`.
    fn read_hex(&mut self, count: HexDigits) -> Result<EscapedCodePoint, FactMiss> {
        let mut acc = 0_u32;
        for _ in 0_u8..count.0 {
            let digit = self
                .chars
                .next()
                .and_then(|ch| ch.to_digit(16_u32))
                .ok_or(FactMiss::Inapplicable)?;
            acc = acc.saturating_mul(16_u32).saturating_add(digit);
        }
        Ok(EscapedCodePoint(acc))
    }
}

/// Cohesive writer emitting decoded block-scalar lines directly into `out`.
struct BlockWriter<'a> {
    /// Target output string buffer.
    out: &'a mut String,
}

impl BlockWriter<'_> {
    /// Append `count` newline characters to `self.out`.
    #[inline]
    fn push_newlines(&mut self, count: usize) {
        for _ in 0_usize..count {
            self.out.push('\n');
        }
    }

    /// Stream stripped content lines of a YAML 1.2 `|` literal block scalar into `self.out`, returning trailing empty count.
    fn write_literal_lines(&mut self, rest: &str, indent: usize) -> usize {
        let mut state = LiteralLineState::BeforeFirst;
        let mut pending_empty = 0_usize;
        for raw_line in rest.split('\n') {
            let line = strip_block_line(raw_line, indent);
            if line.is_empty() {
                pending_empty = pending_empty.saturating_add(1_usize);
                continue;
            }
            match state {
                LiteralLineState::BeforeFirst => {
                    self.push_newlines(pending_empty);
                    state = LiteralLineState::AfterContent;
                }
                LiteralLineState::AfterContent => {
                    self.push_newlines(pending_empty.saturating_add(1_usize));
                }
            }
            self.out.push_str(line);
            pending_empty = 0_usize;
        }
        pending_empty
    }

    /// Stream stripped content lines of a YAML 1.2 `>` folded block scalar into `self.out`, returning trailing empty count.
    fn write_folded_lines(&mut self, rest: &str, indent: usize) -> usize {
        let mut prev = PrevFoldLine::None;
        let mut pending_empty = 0_usize;
        for raw_line in rest.split('\n') {
            let line = strip_block_line(raw_line, indent);
            if line.is_empty() {
                pending_empty = pending_empty.saturating_add(1_usize);
                continue;
            }
            let more_indented = line.starts_with([' ', '\t']);
            match prev {
                PrevFoldLine::None => {
                    self.push_newlines(pending_empty);
                }
                PrevFoldLine::Normal if !more_indented => {
                    if pending_empty == 0_usize {
                        self.out.push(' ');
                    } else {
                        self.push_newlines(pending_empty);
                    }
                }
                PrevFoldLine::Normal | PrevFoldLine::MoreIndented => {
                    self.push_newlines(pending_empty.saturating_add(1_usize));
                }
            }
            self.out.push_str(line);
            pending_empty = 0_usize;
            prev = if more_indented {
                PrevFoldLine::MoreIndented
            } else {
                PrevFoldLine::Normal
            };
        }
        pending_empty
    }
}

/// Decode a YAML 1.2 single-quoted scalar body containing `''` escapes directly into `out`.
pub(super) fn decode_single_quoted_into(body: &str, out: &mut String) {
    out.reserve(body.len());
    let mut rest = body;
    while let Some((before, after)) = rest.split_once("''") {
        out.push_str(before);
        out.push('\'');
        rest = after;
    }
    out.push_str(rest);
}

/// Decode a YAML 1.2 double-quoted scalar body containing escape sequences directly into `out`.
pub(super) fn decode_double_quoted_into(body: &str, out: &mut String) -> Result<(), FactMiss> {
    out.reserve(body.len());
    let mut reader = HexReader {
        chars: body.chars(),
    };
    while let Some(ch) = reader.chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(esc) = reader.chars.next() else {
            return Err(FactMiss::Inapplicable);
        };
        match esc {
            '0' => out.push('\0'),
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            't' | '\t' => out.push('\t'),
            'n' => out.push('\n'),
            'v' => out.push('\x0b'),
            'f' => out.push('\x0c'),
            'r' => out.push('\r'),
            'e' => out.push('\x1b'),
            ' ' => out.push(' '),
            '"' => out.push('"'),
            '/' => out.push('/'),
            '\\' => out.push('\\'),
            'N' => out.push('\u{0085}'),
            '_' => out.push('\u{00A0}'),
            'L' => out.push('\u{2028}'),
            'P' => out.push('\u{2029}'),
            'x' => {
                let code = reader.read_hex(HexDigits(2_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = reader.read_hex(HexDigits(4_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = reader.read_hex(HexDigits(8_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            '\n' | '\r' => {
                let remaining = reader.chars.as_str().trim_start_matches([' ', '\t', '\n']);
                reader.chars = remaining.chars();
            }
            other => out.push(other),
        }
    }
    Ok(())
}

/// Decode a YAML 1.2 double-quoted scalar body containing escape sequences.
pub(super) fn decode_double_quoted(body: &str) -> Result<String, FactMiss> {
    let mut out = String::with_capacity(body.len());
    decode_double_quoted_into(body, &mut out)?;
    Ok(out)
}

/// Strip up to `indent` leading spaces and trailing `\r` from one block scalar line.
#[inline]
fn strip_block_line(raw_line: &str, indent: usize) -> &str {
    let line = raw_line.trim_end_matches('\r');
    let spaces = line
        .len()
        .saturating_sub(line.trim_start_matches(' ').len());
    let Some(slice) = line.get(spaces.min(indent)..) else {
        return "";
    };
    slice
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar directly into `out`.
pub(super) fn decode_block_scalar_into(
    node_idx: u32,
    flat: FlatYamlNode,
    source: SourceText<'_>,
    block_scalars: &[BlockScalarInfo],
    out: &mut String,
) {
    let Ok(pos) = block_scalars.binary_search_by_key(&node_idx, |entry| entry.node_idx) else {
        return;
    };
    let Some(&info) = block_scalars.get(pos) else {
        return;
    };
    let start = schemas::u32_to_usize(info.content_start);
    let end = schemas::u32_to_usize(flat.end);
    let Some(rest) = source.0.get(start..end) else {
        return;
    };
    if rest.is_empty() {
        return;
    }
    let indent = schemas::u32_to_usize(info.content_indent);
    out.reserve(rest.len());
    let mut writer = BlockWriter { out };
    let trailing_empty = match info.style {
        BlockStyle::Literal => writer.write_literal_lines(rest, indent),
        BlockStyle::Folded => writer.write_folded_lines(rest, indent),
    };
    match info.chomp {
        BlockChomp::Strip => {}
        BlockChomp::Clip => {
            if !writer.out.is_empty() {
                writer.out.push('\n');
            }
        }
        BlockChomp::Keep => {
            if writer.out.is_empty() {
                writer.push_newlines(trailing_empty.saturating_sub(1_usize));
            } else {
                writer.push_newlines(trailing_empty);
            }
        }
    }
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar into a newly allocated `String`.
pub(super) fn decode_block_scalar(
    node_idx: u32,
    flat: FlatYamlNode,
    source: SourceText<'_>,
    block_scalars: &[BlockScalarInfo],
) -> String {
    let mut out = String::new();
    decode_block_scalar_into(node_idx, flat, source, block_scalars, &mut out);
    out
}

/// Return `Flag::Raised` when `text` contains a line break requiring YAML 1.2 plain scalar folding.
#[inline]
pub(super) fn plain_needs_folding(text: &str) -> Flag {
    if text.as_bytes().contains(&b'\n') || text.as_bytes().contains(&b'\r') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Stateful folder accumulating YAML 1.2 multiline plain scalar lines directly into `out`.
struct PlainFolder<'a> {
    /// Target output string buffer.
    out: &'a mut String,
    /// Whether content has already been written.
    state: LiteralLineState,
    /// Consecutive line breaks since the previous non-empty line.
    line_breaks: usize,
}

impl PlainFolder<'_> {
    /// Emit one non-empty folded plain scalar line applying YAML 1.2 line-folding rules.
    #[inline]
    fn push_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        if self.state == LiteralLineState::AfterContent {
            if self.line_breaks <= 1_usize {
                self.out.push(' ');
            } else {
                for _ in 0_usize..self.line_breaks.saturating_sub(1_usize) {
                    self.out.push('\n');
                }
            }
        }
        self.out.push_str(line);
        self.state = LiteralLineState::AfterContent;
        self.line_breaks = 0_usize;
    }
}

/// Fold a YAML 1.2 multiline plain scalar directly into `out` in one linear pass.
pub(super) fn fold_plain_scalar_into(raw: &str, out: &mut String) {
    let trimmed = raw.trim_matches([' ', '\t', '\r', '\n']);
    out.reserve(trimmed.len());
    let bytes = trimmed.as_bytes();
    let mut line_start = 0_usize;
    let mut pos = 0_usize;
    let mut folder = PlainFolder {
        out,
        state: LiteralLineState::BeforeFirst,
        line_breaks: 0_usize,
    };
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\n' || byte == b'\r' {
            let line = match trimmed.get(line_start..pos) {
                Some(slice) => slice.trim_matches([' ', '\t']),
                None => "",
            };
            folder.push_line(line);
            folder.line_breaks = folder.line_breaks.saturating_add(1_usize);
            pos = pos.saturating_add(1_usize);
            if byte == b'\r' && bytes.get(pos) == Some(&b'\n') {
                pos = pos.saturating_add(1_usize);
            }
            line_start = pos;
            continue;
        }
        pos = pos.saturating_add(1_usize);
    }
    let tail = match trimmed.get(line_start..) {
        Some(slice) => slice.trim_matches([' ', '\t']),
        None => "",
    };
    folder.push_line(tail);
}

/// Fold a YAML 1.2 multiline plain scalar into a newly allocated `String`.
pub(super) fn fold_plain_scalar(raw: &str) -> String {
    let mut out = String::new();
    fold_plain_scalar_into(raw, &mut out);
    out
}

#[cfg(test)]
#[path = "scalar_test.rs"]
mod tests;
