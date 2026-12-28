//! YAML 1.2 Core Schema plain-scalar classification, directive word scanning, escape helpers, and EOF tail checks.

use crate::parser::YamlFlatParser;
use crate::scanner_chars::YamlMatch;
use crate::types::{
    YamlBlockHeaderRef, YamlBlockScalarInfo, YamlBlockStyle, YamlField, YamlLexToken,
    YamlLineSpanKind, YamlNodeFlagEntry, YamlNodeFlags, YamlNodeKind, YamlScalarStyle,
    YamlScanToken,
};
use ryo_parser::{
    NodeIndex, ParseError, SourceOffset, SourceSpan, checked_offset, offset_to_usize,
};

/// UTF-8 byte span of one scanned directive word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct YamlWordSpan {
    /// Inclusive UTF-8 start byte offset.
    pub(crate) start: SourceOffset,
    /// Exclusive UTF-8 end byte offset.
    pub(crate) end: SourceOffset,
}

/// Outcome of scanning the next whitespace-delimited directive word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlWordHit {
    /// Found word spanning `[start, end)`.
    Found(YamlWordSpan),
    /// Reached end of directive line.
    End,
}

/// Whether a quoted scalar emitted at least one `YamlNodeKind::EscapeSequence` child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlEscapeScan {
    /// No escape sequences appeared in the scalar body.
    Absent,
    /// At least one escape sequence child was emitted.
    Present,
}

/// Scan the next ASCII non-whitespace word inside `bytes[cursor..end]` with checked `SourceOffset` spans.
pub(crate) fn next_word_span(
    bytes: &[u8],
    cursor: usize,
    end: usize,
) -> Result<YamlWordHit, ParseError> {
    let mut pos = cursor;
    while pos < end && bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
        pos = pos.saturating_add(1_usize);
    }
    if pos >= end {
        return Ok(YamlWordHit::End);
    }
    let word_start = pos;
    while pos < end
        && bytes
            .get(pos)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
    {
        pos = pos.saturating_add(1_usize);
    }
    let start = checked_offset(word_start)?;
    let stop = checked_offset(pos)?;
    Ok(YamlWordHit::Found(YamlWordSpan { start, end: stop }))
}

/// Classify a single-line YAML 1.2 plain scalar slice per YAML 1.2 Core Schema.
#[inline]
pub(crate) fn classify_plain_scalar(bytes: &[u8]) -> YamlNodeKind {
    match bytes {
        b"~" | b"null" | b"Null" | b"NULL" => return YamlNodeKind::NullScalar,
        b"true" | b"True" | b"TRUE" | b"false" | b"False" | b"FALSE" => {
            return YamlNodeKind::BooleanScalar;
        }
        b".inf" | b".Inf" | b".INF" | b"+.inf" | b"+.Inf" | b"+.INF" | b"-.inf" | b"-.Inf"
        | b"-.INF" | b".nan" | b".NaN" | b".NAN" => return YamlNodeKind::FloatScalar,
        _ => {}
    }
    let Some(&first) = bytes.first() else {
        return YamlNodeKind::StringScalar;
    };
    if first == b'0' && bytes.len() >= 3_usize {
        if bytes.get(1_usize) == Some(&b'x') {
            let Some(tail) = bytes.get(2_usize..) else {
                return YamlNodeKind::StringScalar;
            };
            return match is_all_hex(tail) {
                YamlMatch::Matched => YamlNodeKind::IntegerScalar,
                YamlMatch::Unmatched => YamlNodeKind::StringScalar,
            };
        }
        if bytes.get(1_usize) == Some(&b'o') {
            let Some(tail) = bytes.get(2_usize..) else {
                return YamlNodeKind::StringScalar;
            };
            return match is_all_octal(tail) {
                YamlMatch::Matched => YamlNodeKind::IntegerScalar,
                YamlMatch::Unmatched => YamlNodeKind::StringScalar,
            };
        }
    }
    if matches!(first, b'+' | b'-' | b'.' | b'0'..=b'9') {
        return classify_numeric(bytes);
    }
    YamlNodeKind::StringScalar
}

/// Check that `slice` is non-empty and consists solely of ASCII hexadecimal digits.
#[inline]
fn is_all_hex(slice: &[u8]) -> YamlMatch {
    if !slice.is_empty() && slice.iter().all(u8::is_ascii_hexdigit) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Check that `slice` is non-empty and consists solely of ASCII octal digits (`0`..=`7`).
#[inline]
fn is_all_octal(slice: &[u8]) -> YamlMatch {
    if !slice.is_empty() && slice.iter().all(|&byte| matches!(byte, b'0'..=b'7')) {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// State of the YAML 1.2 Core Schema numeric DFA.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlNumState {
    /// Saw optional sign `+`/`-`.
    Sign,
    /// Saw `.` without leading integer digits.
    LeadingDot,
    /// Saw one or more integer digits.
    IntDigits,
    /// Saw `.` after integer digits or digits after `.`.
    FracDigits,
    /// Saw `e` or `E`.
    ExpStart,
    /// Saw exponent sign `+`/`-`.
    ExpSign,
    /// Saw one or more exponent digits.
    ExpDigits,
}

/// Classify a potential decimal integer or floating-point plain scalar.
fn classify_numeric(bytes: &[u8]) -> YamlNodeKind {
    let mut iter = bytes.iter().copied();
    let Some(first) = iter.next() else {
        return YamlNodeKind::StringScalar;
    };
    let mut state = match first {
        b'+' | b'-' => YamlNumState::Sign,
        b'.' => YamlNumState::LeadingDot,
        b'0'..=b'9' => YamlNumState::IntDigits,
        _ => return YamlNodeKind::StringScalar,
    };
    for byte in iter {
        state = match (state, byte) {
            (YamlNumState::Sign, b'.') => YamlNumState::LeadingDot,
            (YamlNumState::Sign | YamlNumState::IntDigits, b'0'..=b'9') => YamlNumState::IntDigits,
            (YamlNumState::LeadingDot | YamlNumState::FracDigits, b'0'..=b'9')
            | (YamlNumState::IntDigits, b'.') => YamlNumState::FracDigits,
            (YamlNumState::IntDigits | YamlNumState::FracDigits, b'e' | b'E') => {
                YamlNumState::ExpStart
            }
            (YamlNumState::ExpStart, b'+' | b'-') => YamlNumState::ExpSign,
            (
                YamlNumState::ExpStart | YamlNumState::ExpSign | YamlNumState::ExpDigits,
                b'0'..=b'9',
            ) => YamlNumState::ExpDigits,
            _ => return YamlNodeKind::StringScalar,
        };
    }
    match state {
        YamlNumState::IntDigits => YamlNodeKind::IntegerScalar,
        YamlNumState::FracDigits | YamlNumState::ExpDigits => YamlNodeKind::FloatScalar,
        YamlNumState::Sign
        | YamlNumState::LeadingDot
        | YamlNumState::ExpStart
        | YamlNumState::ExpSign => YamlNodeKind::StringScalar,
    }
}

/// Compute the byte length of one YAML 1.2 double-quoted escape starting at `body[rel] == b'\\'`.
#[inline]
pub(crate) fn double_quote_escape_len(body: &[u8], rel: usize) -> usize {
    let Some(&kind) = body.get(rel.saturating_add(1_usize)) else {
        return 1_usize;
    };
    let max_rem = body.len().saturating_sub(rel);
    match kind {
        b'x' => 4_usize.min(max_rem),
        b'u' => 6_usize.min(max_rem),
        b'U' => 10_usize.min(max_rem),
        b'\r' => {
            if body.get(rel.saturating_add(2_usize)) == Some(&b'\n') {
                3_usize.min(max_rem)
            } else {
                2_usize.min(max_rem)
            }
        }
        _ => 2_usize.min(max_rem),
    }
}

/// Check whether `source[offset..]` contains only ASCII line breaks or spaces up to EOF.
#[inline]
pub(crate) fn tail_is_eof_whitespace(source: &str, offset: SourceOffset) -> YamlMatch {
    let Ok(start) = offset_to_usize(offset) else {
        return YamlMatch::Unmatched;
    };
    let Some(tail) = source.as_bytes().get(start..) else {
        return YamlMatch::Unmatched;
    };
    if !tail.is_empty()
        && tail
            .iter()
            .all(|&byte| matches!(byte, b'\n' | b'\r' | b' '))
    {
        YamlMatch::Matched
    } else {
        YamlMatch::Unmatched
    }
}

/// Emit `%YAML`, `%TAG`, or reserved directive using exact scanned byte spans.
pub(crate) fn emit_directive(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
) -> Result<(), ParseError> {
    let bytes = parser.source.as_bytes();
    let lo = offset_to_usize(tok.start)?;
    let hi = offset_to_usize(tok.end)?;
    let YamlWordHit::Found(name_span) = next_word_span(bytes, lo, hi)? else {
        return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
    };
    let (name_lo, name_hi) = (
        offset_to_usize(name_span.start)?,
        offset_to_usize(name_span.end)?,
    );
    let Some(name_bytes) = bytes.get(name_lo..name_hi) else {
        return Err(ParseError::SourceTooLarge { byte_len: name_hi });
    };
    let first_param = next_word_span(bytes, name_hi, hi)?;
    let second_param = match first_param {
        YamlWordHit::Found(first) => next_word_span(bytes, offset_to_usize(first.end)?, hi)?,
        YamlWordHit::End => YamlWordHit::End,
    };

    if name_bytes == b"%YAML"
        && let YamlWordHit::Found(ver) = first_param
        && second_param == YamlWordHit::End
    {
        let dir_handle =
            parser
                .builder
                .open_node(YamlNodeKind::YamlDirective, YamlField::None, tok.start)?;
        let ver_idx = parser.builder.push_leaf(
            YamlNodeKind::YamlVersion,
            YamlField::None,
            SourceSpan::new(ver.start, ver.end),
        )?;
        debug_assert!(
            ver_idx > dir_handle.index(),
            "version must follow directive"
        );
        let closed = parser.builder.close_node(dir_handle, tok.end)?;
        debug_assert_eq!(closed, dir_handle.index(), "closed directive must match");
        return Ok(());
    }

    if name_bytes == b"%TAG"
        && let YamlWordHit::Found(handle) = first_param
        && let YamlWordHit::Found(prefix) = second_param
    {
        let dir_handle =
            parser
                .builder
                .open_node(YamlNodeKind::TagDirective, YamlField::None, tok.start)?;
        let h_idx = parser.builder.push_leaf(
            YamlNodeKind::TagHandle,
            YamlField::None,
            SourceSpan::new(handle.start, handle.end),
        )?;
        let p_idx = parser.builder.push_leaf(
            YamlNodeKind::TagPrefix,
            YamlField::None,
            SourceSpan::new(prefix.start, prefix.end),
        )?;
        debug_assert!(p_idx > h_idx, "tag prefix must follow tag handle");
        let closed = parser.builder.close_node(dir_handle, tok.end)?;
        debug_assert_eq!(
            closed,
            dir_handle.index(),
            "closed tag directive must match"
        );
        return Ok(());
    }

    emit_reserved_directive(parser, tok, name_span, hi)
}

/// Whether the single-pass reserved-directive parameter scanner is inside a word.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlWordPos {
    /// Currently skipping ASCII whitespace between parameters.
    InSpace,
    /// Currently inside a parameter word starting at this byte offset.
    InWord(usize),
}

/// Emit a reserved directive node and its parameter leaves with exact byte spans in one flat pass.
pub(crate) fn emit_reserved_directive(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    name_span: YamlWordSpan,
    hi: usize,
) -> Result<(), ParseError> {
    let dir_handle =
        parser
            .builder
            .open_node(YamlNodeKind::ReservedDirective, YamlField::None, tok.start)?;
    let name_idx = parser.builder.push_leaf(
        YamlNodeKind::DirectiveName,
        YamlField::None,
        SourceSpan::new(name_span.start, name_span.end),
    )?;
    debug_assert!(name_idx > dir_handle.index(), "name must follow directive");
    let mut cursor = offset_to_usize(name_span.end)?;
    let mut word_state = YamlWordPos::InSpace;
    let bytes = parser.source.as_bytes();
    while cursor <= hi {
        let is_ws = match bytes.get(cursor) {
            Some(byte) if cursor < hi => byte.is_ascii_whitespace(),
            Some(_) | None => true,
        };
        match (word_state, is_ws) {
            (YamlWordPos::InSpace, false) => word_state = YamlWordPos::InWord(cursor),
            (YamlWordPos::InWord(word_start), true) => {
                let param_idx = parser.builder.push_leaf(
                    YamlNodeKind::DirectiveParameter,
                    YamlField::None,
                    SourceSpan::new(checked_offset(word_start)?, checked_offset(cursor)?),
                )?;
                debug_assert!(param_idx > name_idx, "parameter must follow directive name");
                word_state = YamlWordPos::InSpace;
            }
            (YamlWordPos::InSpace, true) | (YamlWordPos::InWord(_), false) => {}
        }
        cursor = cursor.saturating_add(1_usize);
    }
    let closed = parser.builder.close_node(dir_handle, tok.end)?;
    debug_assert_eq!(closed, dir_handle.index(), "closed directive must match");
    Ok(())
}

/// Emit a plain, quoted, or block scalar node and any leaf children or metadata.
pub(crate) fn emit_scalar(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    style: YamlScalarStyle,
    header_ref: YamlBlockHeaderRef,
) -> Result<(), ParseError> {
    match style {
        YamlScalarStyle::Plain => {
            let (leaf_kind, flags) = if tok.lines == YamlLineSpanKind::MultiLine {
                (YamlNodeKind::StringScalar, YamlNodeFlags::Multiline)
            } else {
                let lo = offset_to_usize(tok.start)?;
                let hi = offset_to_usize(tok.end)?;
                let Some(slice) = parser.source.as_bytes().get(lo..hi) else {
                    return Err(ParseError::SourceTooLarge { byte_len: hi });
                };
                (classify_plain_scalar(slice), YamlNodeFlags::Plain)
            };
            let wrap_handle =
                parser
                    .builder
                    .open_node(YamlNodeKind::PlainScalar, YamlField::None, tok.start)?;
            let leaf_idx = parser.builder.push_leaf(
                leaf_kind,
                YamlField::None,
                SourceSpan::new(tok.start, tok.end),
            )?;
            if flags != YamlNodeFlags::Plain {
                parser.node_flags.push(YamlNodeFlagEntry {
                    node_index: wrap_handle.index(),
                    flags,
                });
                parser.mark_node_flag_bit(wrap_handle.index())?;
                parser.node_flags.push(YamlNodeFlagEntry {
                    node_index: leaf_idx,
                    flags,
                });
                parser.mark_node_flag_bit(leaf_idx)?;
            }
            let closed = parser.builder.close_node(wrap_handle, tok.end)?;
            debug_assert_eq!(
                closed,
                wrap_handle.index(),
                "closed plain scalar must match"
            );
            Ok(())
        }
        YamlScalarStyle::SingleQuoted | YamlScalarStyle::DoubleQuoted => {
            emit_quoted_scalar(parser, tok, style)
        }
        YamlScalarStyle::Literal | YamlScalarStyle::Folded => {
            let header = parser
                .scanner
                .block_header(header_ref)
                .map_err(ParseError::from)?;
            let block_style = if style == YamlScalarStyle::Folded {
                parser.mark_token(YamlLexToken::Greater);
                YamlBlockStyle::Folded
            } else {
                parser.mark_token(YamlLexToken::Pipe);
                YamlBlockStyle::Literal
            };
            let idx = parser.builder.push_leaf(
                YamlNodeKind::BlockScalar,
                YamlField::None,
                SourceSpan::new(tok.start, tok.end),
            )?;
            parser.block_scalars.push(YamlBlockScalarInfo {
                node_index: idx,
                style: block_style,
                chomp: header.chomp,
                content_indent: header.content_indent,
                content_start: header.content_start,
                content_end: header.content_end,
            });
            Ok(())
        }
    }
}

/// Emit a single- or double-quoted scalar and its `EscapeSequence` children.
pub(crate) fn emit_quoted_scalar(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    style: YamlScalarStyle,
) -> Result<(), ParseError> {
    let kind = if style == YamlScalarStyle::SingleQuoted {
        parser.mark_token(YamlLexToken::SingleQuote);
        YamlNodeKind::SingleQuoteScalar
    } else {
        parser.mark_token(YamlLexToken::DoubleQuote);
        YamlNodeKind::DoubleQuoteScalar
    };
    let scalar_handle = parser.builder.open_node(kind, YamlField::None, tok.start)?;
    let esc_scan = if kind == YamlNodeKind::SingleQuoteScalar {
        push_single_quote_escapes(parser, tok.start, tok.end)?
    } else {
        push_double_quote_escapes(parser, tok.start, tok.end)?
    };
    let flags = match (esc_scan, tok.lines) {
        (YamlEscapeScan::Present, YamlLineSpanKind::MultiLine) => {
            YamlNodeFlags::EscapedAndMultiline
        }
        (YamlEscapeScan::Present, YamlLineSpanKind::SingleLine) => YamlNodeFlags::Escaped,
        (YamlEscapeScan::Absent, YamlLineSpanKind::MultiLine) => YamlNodeFlags::Multiline,
        (YamlEscapeScan::Absent, YamlLineSpanKind::SingleLine) => YamlNodeFlags::Plain,
    };
    let closed = parser.builder.close_node(scalar_handle, tok.end)?;
    debug_assert_eq!(closed, scalar_handle.index(), "closed scalar must match");
    if flags != YamlNodeFlags::Plain {
        parser.node_flags.push(YamlNodeFlagEntry {
            node_index: scalar_handle.index(),
            flags,
        });
        parser.mark_node_flag_bit(scalar_handle.index())?;
    }
    Ok(())
}

/// Append `YamlNodeKind::EscapeSequence` children for all `''` pairs inside a single-quoted scalar.
pub(crate) fn push_single_quote_escapes(
    parser: &mut YamlFlatParser<'_, '_>,
    scalar_start: SourceOffset,
    scalar_end: SourceOffset,
) -> Result<YamlEscapeScan, ParseError> {
    let body_start = offset_to_usize(scalar_start)?.saturating_add(1_usize);
    let body_end = offset_to_usize(scalar_end)?.saturating_sub(1_usize);
    let Some(body) = parser.source.as_bytes().get(body_start..body_end) else {
        return Err(ParseError::SourceTooLarge { byte_len: body_end });
    };
    if !body.contains(&b'\'') {
        return Ok(YamlEscapeScan::Absent);
    }
    let before = parser.builder.node_count();
    let mut rel = 0_usize;
    while rel.saturating_add(1_usize) < body.len() {
        if body.get(rel) == Some(&b'\'') && body.get(rel.saturating_add(1_usize)) == Some(&b'\'') {
            let esc_start = checked_offset(body_start.saturating_add(rel))?;
            let esc_end = checked_offset(body_start.saturating_add(rel).saturating_add(2_usize))?;
            let esc_idx = parser.builder.push_leaf(
                YamlNodeKind::EscapeSequence,
                YamlField::None,
                SourceSpan::new(esc_start, esc_end),
            )?;
            debug_assert!(esc_idx > NodeIndex::ROOT, "escape leaf must follow root");
            rel = rel.saturating_add(2_usize);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if parser.builder.node_count() == before {
        return Ok(YamlEscapeScan::Absent);
    }
    Ok(YamlEscapeScan::Present)
}

/// Append `YamlNodeKind::EscapeSequence` children for all `\` escapes inside a double-quoted scalar.
pub(crate) fn push_double_quote_escapes(
    parser: &mut YamlFlatParser<'_, '_>,
    scalar_start: SourceOffset,
    scalar_end: SourceOffset,
) -> Result<YamlEscapeScan, ParseError> {
    let body_start = offset_to_usize(scalar_start)?.saturating_add(1_usize);
    let body_end = offset_to_usize(scalar_end)?.saturating_sub(1_usize);
    let Some(body) = parser.source.as_bytes().get(body_start..body_end) else {
        return Err(ParseError::SourceTooLarge { byte_len: body_end });
    };
    if !body.contains(&b'\\') {
        return Ok(YamlEscapeScan::Absent);
    }
    let before = parser.builder.node_count();
    let mut rel = 0_usize;
    while let Some(&byte) = body.get(rel) {
        if byte == b'\\' {
            let esc_len = double_quote_escape_len(body, rel);
            let esc_start = checked_offset(body_start.saturating_add(rel))?;
            let esc_end = checked_offset(body_start.saturating_add(rel).saturating_add(esc_len))?;
            let esc_idx = parser.builder.push_leaf(
                YamlNodeKind::EscapeSequence,
                YamlField::None,
                SourceSpan::new(esc_start, esc_end),
            )?;
            debug_assert!(esc_idx > NodeIndex::ROOT, "escape leaf must follow root");
            rel = rel.saturating_add(esc_len);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if parser.builder.node_count() == before {
        return Ok(YamlEscapeScan::Absent);
    }
    Ok(YamlEscapeScan::Present)
}
