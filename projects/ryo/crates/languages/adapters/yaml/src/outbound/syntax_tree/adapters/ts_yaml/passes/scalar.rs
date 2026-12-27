//! Zero-intermediate-Vec YAML 1.2 quoted and block scalar decoders writing into reusable buffers.

use super::super::schemas;
use super::super::types::{
    BlockChomp, BlockIndent, BlockStyle, EscapedCodePoint, FactMiss, HexDigits, MappedNode,
    SourceText, YamlGrammarTables,
};
use crate::domain::nodes::types::Node;
use core::str::Chars;
use ryo_language::Flag;
use tree_sitter::Node as TsNode;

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

/// Whether a literal block scalar has already emitted a non-empty content line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LiteralLineState {
    /// No non-empty content line emitted yet.
    BeforeFirst,
    /// At least one non-empty content line has been emitted.
    AfterContent,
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
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(esc) = chars.next() else {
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
                let code = read_hex(&mut chars, HexDigits(2_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = read_hex(&mut chars, HexDigits(4_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = read_hex(&mut chars, HexDigits(8_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            '\n' | '\r' => {
                // Escaped line break skips leading horizontal whitespace on the next line.
                let remaining = chars.as_str().trim_start_matches([' ', '\t', '\n']);
                chars = remaining.chars();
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

/// Read `count` hex digits from `chars`.
fn read_hex(chars: &mut Chars<'_>, count: HexDigits) -> Result<EscapedCodePoint, FactMiss> {
    let mut acc = 0_u32;
    for _ in 0_u8..count.0 {
        let digit = chars
            .next()
            .and_then(|ch| ch.to_digit(16_u32))
            .ok_or(FactMiss::Inapplicable)?;
        acc = acc.saturating_mul(16_u32).saturating_add(digit);
    }
    Ok(EscapedCodePoint(acc))
}

/// Append `count` newline characters to `out`.
fn push_newlines(out: &mut String, count: usize) {
    for _ in 0_usize..count {
        out.push('\n');
    }
}

/// Compute enclosing YAML 1.2 block indentation `n` for explicit block scalar indicators (`|2`, `>2`).
fn enclosing_block_indent(node: TsNode<'_>, tables: &YamlGrammarTables) -> usize {
    let Some(parent) = node.parent() else {
        return 0_usize;
    };
    let anchor = if matches!(
        schemas::kind_of(parent, tables),
        MappedNode::Known(Node::BlockValue)
    ) {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    if matches!(
        schemas::kind_of(anchor, tables),
        MappedNode::Known(Node::BlockMappingPair | Node::BlockSequenceItem)
    ) {
        anchor.start_position().column
    } else {
        0_usize
    }
}

/// Strip up to `indent` leading spaces and trailing `\r` from one block scalar line.
#[inline]
fn strip_block_line(raw_line: &str, indent: usize) -> &str {
    let line = raw_line.trim_end_matches('\r');
    let spaces = line
        .len()
        .saturating_sub(line.trim_start_matches(' ').len());
    line.get(spaces.min(indent)..).unwrap_or_default()
}

/// Auto-detect block scalar indentation width from the first non-blank line without allocating.
fn detect_block_indent(rest: &str) -> usize {
    for raw_line in rest.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim_start_matches(' ');
        if !trimmed.is_empty() {
            return line.len().saturating_sub(trimmed.len());
        }
    }
    0_usize
}

/// Stream stripped content lines of a YAML 1.2 `|` literal block scalar into `out`, returning trailing empty count.
fn write_literal_block_lines(rest: &str, indent: usize, out: &mut String) -> usize {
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
                push_newlines(out, pending_empty);
                state = LiteralLineState::AfterContent;
            }
            LiteralLineState::AfterContent => {
                push_newlines(out, pending_empty.saturating_add(1_usize));
            }
        }
        out.push_str(line);
        pending_empty = 0_usize;
    }
    pending_empty
}

/// Stream stripped content lines of a YAML 1.2 `>` folded block scalar into `out`, returning trailing empty count.
fn fold_block_lines(rest: &str, indent: usize, out: &mut String) -> usize {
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
                push_newlines(out, pending_empty);
            }
            PrevFoldLine::Normal if !more_indented => {
                if pending_empty == 0_usize {
                    out.push(' ');
                } else {
                    push_newlines(out, pending_empty);
                }
            }
            PrevFoldLine::Normal | PrevFoldLine::MoreIndented => {
                push_newlines(out, pending_empty.saturating_add(1_usize));
            }
        }
        out.push_str(line);
        pending_empty = 0_usize;
        prev = if more_indented {
            PrevFoldLine::MoreIndented
        } else {
            PrevFoldLine::Normal
        };
    }
    pending_empty
}

/// Count empty trailing lines immediately following a `BlockChomp::Keep` node in `source`.
fn count_keep_trailing_empty(
    node: TsNode<'_>,
    raw: &str,
    source: SourceText<'_>,
    indent: usize,
) -> usize {
    let Some(after) = source.0.get(node.end_byte()..) else {
        return 0_usize;
    };
    let mut rem = if raw.ends_with('\n') {
        after
    } else if let Some(rest) = after.strip_prefix("\r\n") {
        rest
    } else if let Some(rest) = after.strip_prefix('\n') {
        rest
    } else {
        return 0_usize;
    };
    let mut extra = 0_usize;
    while let Some((line, next)) = rem.split_once('\n') {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.len() <= indent && trimmed.trim_start_matches(' ').is_empty() {
            extra = extra.saturating_add(1_usize);
            rem = next;
        } else {
            break;
        }
    }
    extra
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar directly into `out` with zero intermediate `Vec`s.
pub(super) fn decode_block_scalar_into(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    let raw = schemas::node_text(node, source);
    let Some((head, rest)) = raw.split_once('\n') else {
        return;
    };
    let header = head.trim_end_matches('\r');
    let style = if header.starts_with('>') {
        BlockStyle::Folded
    } else {
        BlockStyle::Literal
    };
    let mut chomp = BlockChomp::Clip;
    let mut explicit_indent = BlockIndent::Auto;
    for &byte in header.as_bytes().get(1_usize..).unwrap_or_default() {
        if byte == b'#' {
            break;
        }
        match byte {
            b'-' => chomp = BlockChomp::Strip,
            b'+' => chomp = BlockChomp::Keep,
            b'1'..=b'9' => {
                explicit_indent = BlockIndent::Explicit(usize::from(byte - b'0'));
            }
            _ => {}
        }
    }
    if rest.is_empty() {
        return;
    }
    let indent = match explicit_indent {
        BlockIndent::Explicit(cols) => enclosing_block_indent(node, tables).saturating_add(cols),
        BlockIndent::Auto => detect_block_indent(rest),
    };
    out.reserve(rest.len());
    let trailing_empty = match style {
        BlockStyle::Literal => write_literal_block_lines(rest, indent, out),
        BlockStyle::Folded => fold_block_lines(rest, indent, out),
    };
    match chomp {
        BlockChomp::Strip => {}
        BlockChomp::Clip => {
            if !out.is_empty() {
                out.push('\n');
            }
        }
        BlockChomp::Keep => {
            if !out.is_empty() {
                out.push('\n');
            }
            let total_trailing =
                trailing_empty.saturating_add(count_keep_trailing_empty(node, raw, source, indent));
            push_newlines(out, total_trailing);
        }
    }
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

/// Emit one non-empty folded plain scalar line into `out`, applying YAML 1.2 line-folding rules.
#[inline]
fn push_folded_plain_line(
    line: &str,
    state: &mut LiteralLineState,
    line_breaks: &mut usize,
    out: &mut String,
) {
    if line.is_empty() {
        return;
    }
    if *state == LiteralLineState::AfterContent {
        if *line_breaks <= 1_usize {
            out.push(' ');
        } else {
            push_newlines(out, (*line_breaks).saturating_sub(1_usize));
        }
    }
    out.push_str(line);
    *state = LiteralLineState::AfterContent;
    *line_breaks = 0_usize;
}

/// Fold a YAML 1.2 multiline plain scalar directly into `out` in one linear pass (zero intermediate `Vec`s).
pub(super) fn fold_plain_scalar_into(raw: &str, out: &mut String) {
    let trimmed = raw.trim_matches([' ', '\t', '\r', '\n']);
    out.reserve(trimmed.len());
    let bytes = trimmed.as_bytes();
    let mut line_start = 0_usize;
    let mut pos = 0_usize;
    let mut state = LiteralLineState::BeforeFirst;
    let mut line_breaks = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        if byte == b'\n' || byte == b'\r' {
            let line = trimmed
                .get(line_start..pos)
                .unwrap_or_default()
                .trim_matches([' ', '\t']);
            push_folded_plain_line(line, &mut state, &mut line_breaks, out);
            line_breaks = line_breaks.saturating_add(1_usize);
            pos = pos.saturating_add(1_usize);
            if byte == b'\r' && bytes.get(pos) == Some(&b'\n') {
                pos = pos.saturating_add(1_usize);
            }
            line_start = pos;
            continue;
        }
        pos = pos.saturating_add(1_usize);
    }
    let tail = trimmed
        .get(line_start..)
        .unwrap_or_default()
        .trim_matches([' ', '\t']);
    push_folded_plain_line(tail, &mut state, &mut line_breaks, out);
}

/// Fold a YAML 1.2 multiline plain scalar into a newly allocated `String`.
pub(super) fn fold_plain_scalar(raw: &str) -> String {
    let mut out = String::new();
    fold_plain_scalar_into(raw, &mut out);
    out
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar.
pub(super) fn decode_block_scalar(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> String {
    let mut out = String::new();
    decode_block_scalar_into(node, source, tables, &mut out);
    out
}

#[cfg(test)]
#[path = "scalar_test.rs"]
mod tests;
