//! Zero-intermediate-Vec YAML 1.2 quoted (with flow line folding), plain-folded, and block scalar decoders.

use super::super::schemas;
use super::super::types::{EscapedCodePoint, FactMiss, FlatYamlNode, HexDigits, SourceText};
use core::str::Chars;
use ryo_parser_yaml::{YamlBlockChomp, YamlBlockScalarInfo, YamlBlockStyle};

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

/// Single-pass YAML 1.2 flow-scalar folding state for single- and double-quoted multiline scalars.
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuotedFoldState {
    /// Reading ordinary characters or escape sequences on the current line.
    Normal,
    /// Saw one or more unescaped line breaks; consuming blank lines and leading flow whitespace.
    Folding {
        /// Count of unescaped line breaks accumulated in this break run (`1 -> ' '`, `k>=2 -> k-1 '\n'`).
        breaks: usize,
    },
    /// Saw double-quoted escaped line continuation (`\<break>`); consuming leading flow whitespace and blank lines.
    EscapedCont {
        /// Count of extra blank-line breaks following the escaped break (`k -> k '\n'`).
        extra_breaks: usize,
    },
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

    /// Consume `\n` immediately following `\r` if present (CRLF handling).
    #[inline]
    fn eat_lf_after_cr(&mut self) {
        if self.chars.as_str().starts_with('\n') && self.chars.next().is_some() {
            // Consumed LF half of CRLF.
        }
    }
}

/// Cohesive block-scalar decoder holding output buffer, content indent, chomping mode, and empty-line count.
struct BlockWriter<'a> {
    /// Target output string buffer.
    out: &'a mut String,
    /// Stripped content indentation width in spaces.
    indent: usize,
    /// Block chomping policy (`Strip`, `Clip`, `Keep`).
    chomp: YamlBlockChomp,
    /// Pending consecutive empty lines since the last content line.
    pending_empty: usize,
}

impl BlockWriter<'_> {
    /// Append `count` newline characters to `self.out` without a nested loop.
    #[inline]
    fn push_newlines(&mut self, count: usize) {
        self.out.extend(core::iter::repeat_n('\n', count));
    }

    /// Stream stripped content lines of a YAML 1.2 `|` literal block scalar into `self.out`.
    fn write_literal_lines(&mut self, rest: &str) {
        let mut state = LiteralLineState::BeforeFirst;
        for raw_line in rest.split('\n') {
            let line = strip_block_line(raw_line, self.indent);
            if line.is_empty() {
                self.pending_empty = self.pending_empty.saturating_add(1_usize);
                continue;
            }
            match state {
                LiteralLineState::BeforeFirst => {
                    self.push_newlines(self.pending_empty);
                    state = LiteralLineState::AfterContent;
                }
                LiteralLineState::AfterContent => {
                    self.push_newlines(self.pending_empty.saturating_add(1_usize));
                }
            }
            self.out.push_str(line);
            self.pending_empty = 0_usize;
        }
    }

    /// Stream stripped content lines of a YAML 1.2 `>` folded block scalar into `self.out`.
    fn write_folded_lines(&mut self, rest: &str) {
        let mut prev = PrevFoldLine::None;
        for raw_line in rest.split('\n') {
            let line = strip_block_line(raw_line, self.indent);
            if line.is_empty() {
                self.pending_empty = self.pending_empty.saturating_add(1_usize);
                continue;
            }
            let more_indented = line.starts_with([' ', '\t']);
            match prev {
                PrevFoldLine::None => {
                    self.push_newlines(self.pending_empty);
                }
                PrevFoldLine::Normal if !more_indented => {
                    if self.pending_empty == 0_usize {
                        self.out.push(' ');
                    } else {
                        self.push_newlines(self.pending_empty);
                    }
                }
                PrevFoldLine::Normal | PrevFoldLine::MoreIndented => {
                    self.push_newlines(self.pending_empty.saturating_add(1_usize));
                }
            }
            self.out.push_str(line);
            self.pending_empty = 0_usize;
            prev = if more_indented {
                PrevFoldLine::MoreIndented
            } else {
                PrevFoldLine::Normal
            };
        }
    }

    /// Emit trailing newlines according to `self.chomp` and `self.pending_empty`.
    fn finish_chomp(&mut self) {
        match self.chomp {
            YamlBlockChomp::Strip => {}
            YamlBlockChomp::Clip => {
                if !self.out.is_empty() {
                    self.out.push('\n');
                }
            }
            YamlBlockChomp::Keep => {
                if self.out.is_empty() {
                    self.push_newlines(self.pending_empty.saturating_sub(1_usize));
                } else {
                    self.push_newlines(self.pending_empty);
                }
            }
        }
    }
}

/// Cohesive single-pass YAML 1.2 flow-scalar folder tracking non-whitespace watermark for `out`.
struct QuotedFolder<'a> {
    /// Target output string buffer.
    out: &'a mut String,
    /// End offset of the last non-trimmable character (non-blank or escaped character) on the current line.
    non_ws_len: usize,
    /// Current folding state.
    state: QuotedFoldState,
}

impl QuotedFolder<'_> {
    /// Flush any pending folded break run before emitting a content character or at end of scalar.
    #[inline]
    fn flush_break_state(&mut self) {
        match self.state {
            QuotedFoldState::Normal => {}
            QuotedFoldState::Folding { breaks } => {
                if breaks <= 1_usize {
                    self.out.push(' ');
                } else {
                    self.out
                        .extend(core::iter::repeat_n('\n', breaks.saturating_sub(1_usize)));
                }
                self.non_ws_len = self.out.len();
                self.state = QuotedFoldState::Normal;
            }
            QuotedFoldState::EscapedCont { extra_breaks } => {
                self.out.extend(core::iter::repeat_n('\n', extra_breaks));
                self.non_ws_len = self.out.len();
                self.state = QuotedFoldState::Normal;
            }
        }
    }

    /// Push one unescaped character, updating `non_ws_len` if it is not flow whitespace (`' '` / `'\t'`).
    #[inline]
    fn push_plain_char(&mut self, ch: char) {
        self.flush_break_state();
        self.out.push(ch);
        if !matches!(ch, ' ' | '\t') {
            self.non_ws_len = self.out.len();
        }
    }

    /// Push one escaped character (never trimmed by a following line break per YAML 1.2 7.3.1/7.3.2).
    #[inline]
    fn push_escaped_char(&mut self, ch: char) {
        self.flush_break_state();
        self.out.push(ch);
        self.non_ws_len = self.out.len();
    }

    /// Handle an unescaped raw line break (`\n`, `\r`, or `\r\n`).
    #[inline]
    fn on_raw_break(&mut self) {
        match self.state {
            QuotedFoldState::Normal => {
                self.out.truncate(self.non_ws_len);
                self.state = QuotedFoldState::Folding { breaks: 1_usize };
            }
            QuotedFoldState::Folding { breaks } => {
                self.state = QuotedFoldState::Folding {
                    breaks: breaks.saturating_add(1_usize),
                };
            }
            QuotedFoldState::EscapedCont { extra_breaks } => {
                self.state = QuotedFoldState::EscapedCont {
                    extra_breaks: extra_breaks.saturating_add(1_usize),
                };
            }
        }
    }

    /// Handle a double-quoted escaped line continuation (`\<break>`), preserving preceding spaces.
    #[inline]
    fn on_escaped_break(&mut self) {
        self.flush_break_state();
        self.non_ws_len = self.out.len();
        self.state = QuotedFoldState::EscapedCont {
            extra_breaks: 0_usize,
        };
    }
}

/// Decode a YAML 1.2 single-quoted scalar body (`''` escapes AND exact multiline flow folding) into `out`.
pub(super) fn decode_single_quoted_into(body: &str, out: &mut String) {
    out.reserve(body.len());
    let mut folder = QuotedFolder {
        non_ws_len: out.len(),
        out,
        state: QuotedFoldState::Normal,
    };
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\n' => folder.on_raw_break(),
            '\r' => {
                if chars.as_str().starts_with('\n') && chars.next().is_some() {
                    // Consumed LF half of CRLF.
                }
                folder.on_raw_break();
            }
            ' ' | '\t' if folder.state != QuotedFoldState::Normal => {}
            '\'' if chars.as_str().starts_with('\'') => {
                if chars.next().is_some() {
                    folder.push_escaped_char('\'');
                }
            }
            other => folder.push_plain_char(other),
        }
    }
    folder.flush_break_state();
}

/// Decode a YAML 1.2 single-quoted scalar body into a newly allocated `String`.
pub(super) fn decode_single_quoted(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    decode_single_quoted_into(body, &mut out);
    out
}

/// Decode a YAML 1.2 double-quoted scalar body (escapes, escaped continuations, and multiline flow folding) into `out`.
pub(super) fn decode_double_quoted_into(body: &str, out: &mut String) -> Result<(), FactMiss> {
    out.reserve(body.len());
    let mut folder = QuotedFolder {
        non_ws_len: out.len(),
        out,
        state: QuotedFoldState::Normal,
    };
    let mut reader = HexReader {
        chars: body.chars(),
    };
    while let Some(ch) = reader.chars.next() {
        match ch {
            '\n' => folder.on_raw_break(),
            '\r' => {
                reader.eat_lf_after_cr();
                folder.on_raw_break();
            }
            ' ' | '\t' if folder.state != QuotedFoldState::Normal => {}
            '\\' => {
                let Some(esc) = reader.chars.next() else {
                    return Err(FactMiss::Inapplicable);
                };
                match esc {
                    '0' => folder.push_escaped_char('\0'),
                    'a' => folder.push_escaped_char('\x07'),
                    'b' => folder.push_escaped_char('\x08'),
                    't' | '\t' => folder.push_escaped_char('\t'),
                    'n' => folder.push_escaped_char('\n'),
                    'v' => folder.push_escaped_char('\x0b'),
                    'f' => folder.push_escaped_char('\x0c'),
                    'r' => folder.push_escaped_char('\r'),
                    'e' => folder.push_escaped_char('\x1b'),
                    ' ' => folder.push_escaped_char(' '),
                    '"' => folder.push_escaped_char('"'),
                    '/' => folder.push_escaped_char('/'),
                    '\\' => folder.push_escaped_char('\\'),
                    'N' => folder.push_escaped_char('\u{0085}'),
                    '_' => folder.push_escaped_char('\u{00A0}'),
                    'L' => folder.push_escaped_char('\u{2028}'),
                    'P' => folder.push_escaped_char('\u{2029}'),
                    'x' => {
                        let code = reader.read_hex(HexDigits(2_u8))?;
                        folder.push_escaped_char(
                            char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?,
                        );
                    }
                    'u' => {
                        let code = reader.read_hex(HexDigits(4_u8))?;
                        folder.push_escaped_char(
                            char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?,
                        );
                    }
                    'U' => {
                        let code = reader.read_hex(HexDigits(8_u8))?;
                        folder.push_escaped_char(
                            char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?,
                        );
                    }
                    '\n' => folder.on_escaped_break(),
                    '\r' => {
                        reader.eat_lf_after_cr();
                        folder.on_escaped_break();
                    }
                    other => folder.push_escaped_char(other),
                }
            }
            other => folder.push_plain_char(other),
        }
    }
    folder.flush_break_state();
    Ok(())
}

/// Decode a YAML 1.2 double-quoted scalar body into a newly allocated `String`.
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
    block_scalars: &[YamlBlockScalarInfo],
    out: &mut String,
) -> Result<(), FactMiss> {
    let Ok(pos) =
        block_scalars.binary_search_by_key(&node_idx, |entry| u32::from(entry.node_index))
    else {
        return Err(FactMiss::Invariant);
    };
    let Some(&info) = block_scalars.get(pos) else {
        return Err(FactMiss::Invariant);
    };
    let start = schemas::u32_to_usize(u32::from(info.content_start));
    let end = schemas::u32_to_usize(u32::from(flat.end()));
    let Some(rest) = source.0.get(start..end) else {
        return Err(FactMiss::Invariant);
    };
    if rest.is_empty() {
        return Ok(());
    }
    let indent = schemas::u32_to_usize(info.content_indent);
    out.reserve(rest.len());
    let mut writer = BlockWriter {
        out,
        indent,
        chomp: info.chomp,
        pending_empty: 0_usize,
    };
    match info.style {
        YamlBlockStyle::Literal => writer.write_literal_lines(rest),
        YamlBlockStyle::Folded => writer.write_folded_lines(rest),
    }
    writer.finish_chomp();
    Ok(())
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar into a newly allocated `String`.
pub(super) fn decode_block_scalar(
    node_idx: u32,
    flat: FlatYamlNode,
    source: SourceText<'_>,
    block_scalars: &[YamlBlockScalarInfo],
) -> Result<String, FactMiss> {
    let mut out = String::new();
    decode_block_scalar_into(node_idx, flat, source, block_scalars, &mut out)?;
    Ok(out)
}

/// Trim leading and trailing ASCII YAML whitespace (` `, `\t`, `\r`, `\n`) in O(1) when already trimmed.
#[inline]
pub(super) fn trim_ascii_yaml_ws(bytes: &[u8]) -> &[u8] {
    let (Some(&first), Some(&last)) = (bytes.first(), bytes.last()) else {
        return bytes;
    };
    if first > b' ' && last > b' ' {
        return bytes;
    }
    let mut start = 0_usize;
    let mut end = bytes.len();
    while start < end
        && bytes
            .get(start)
            .is_some_and(|&byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        start = start.saturating_add(1_usize);
    }
    while end > start
        && bytes
            .get(end.saturating_sub(1_usize))
            .is_some_and(|&byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        end = end.saturating_sub(1_usize);
    }
    let Some(slice) = bytes.get(start..end) else {
        return b"";
    };
    slice
}

/// Trim leading and trailing ASCII YAML whitespace (` `, `\t`, `\r`, `\n`) from valid UTF-8 `&str`.
#[inline]
pub(super) fn trim_ascii_yaml_ws_str(text: &str) -> &str {
    let bytes = text.as_bytes();
    let (Some(&first), Some(&last)) = (bytes.first(), bytes.last()) else {
        return text;
    };
    if first > b' ' && last > b' ' {
        return text;
    }
    let mut start = 0_usize;
    let mut end = bytes.len();
    while start < end
        && bytes
            .get(start)
            .is_some_and(|&byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        start = start.saturating_add(1_usize);
    }
    while end > start
        && bytes
            .get(end.saturating_sub(1_usize))
            .is_some_and(|&byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        end = end.saturating_sub(1_usize);
    }
    let Some(slice) = text.get(start..end) else {
        return "";
    };
    slice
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
                self.out.extend(core::iter::repeat_n(
                    '\n',
                    self.line_breaks.saturating_sub(1_usize),
                ));
            }
        }
        self.out.push_str(line);
        self.state = LiteralLineState::AfterContent;
        self.line_breaks = 0_usize;
    }
}

/// Fold a YAML 1.2 multiline plain scalar directly into `out` in one linear pass.
pub(super) fn fold_plain_scalar_into(raw: &str, out: &mut String) {
    let trimmed = trim_ascii_yaml_ws_str(raw);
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
