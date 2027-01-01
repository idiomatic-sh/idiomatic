//! Pure-Rust single-pass YAML 1.2 block, quoted, and plain scalar scanners.

use crate::scanner::{self, YamlScanner};
use crate::scanner_chars::{self, YamlByteClass, YamlMatch};
use crate::scanner_ws::{self, YamlTabPolicy};
use crate::syntax::BlockChomp;
use crate::types::{
    BlockHeaderIdx, ByteCount, ColNum, ContentIndent, IndentIncrement, YamlBlockHeaderRef,
    YamlBlockScalarHeader, YamlByte, YamlFlowContext, YamlIndentLevel, YamlLineLead,
    YamlLineSpanKind, YamlScalarStyle, YamlScanFailure, YamlScanPos, YamlScanTokenKind,
    YamlSimpleKeyAllowance,
};
use ryo_parser::tree::schema::SourceOffset;

/// Block scalar style indicator (`|` literal vs `>` folded).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlBlockScalarStyle {
    /// Literal block scalar `|`.
    Literal,
    /// Folded block scalar `>`.
    Folded,
}

/// Quoted flow scalar delimiter style (`'` single vs `"` double).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlQuotedKind {
    /// Single-quoted `'...'`.
    Single,
    /// Double-quoted `"..."`.
    Double,
}

/// Optional byte offset of the last line break consumed while skipping block scalar indentation.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlLastBreakPos {
    /// No line break consumed.
    None,
    /// UTF-8 byte offset right after the last consumed line break.
    At(YamlScanPos),
}

/// End offsets recorded after scanning block scalar content lines.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct YamlBlockContentBounds {
    /// Exclusive end of the full block scalar token (including trailing blank lines).
    pub(crate) content_end: YamlScanPos,
    /// Exclusive end immediately after the last non-empty content character.
    pub(crate) text_end: YamlScanPos,
}

/// Parsed block scalar header chomping and optional explicit indentation increment.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct YamlBlockHeaderSpec {
    /// Chomping indicator (`-`, clip, `+`).
    pub(crate) chomp: BlockChomp,
    /// Explicit indentation increment (`0` = auto-detect, `1..=9` = explicit).
    pub(crate) increment: IndentIncrement,
}

/// Auto-detected first-line block scalar indentation column and last consumed line break.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct YamlDetectedIndent {
    /// Resolved content indentation column.
    pub(crate) indent: ColNum,
    /// Last line break consumed while scanning leading empty lines.
    pub(crate) last_break: YamlLastBreakPos,
}

/// State of the single-loop block scalar content scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlBlockScanPhase {
    /// Skip indentation spaces and empty lines before/between content lines.
    SkipIndent,
    /// Read one non-empty content line at `col == indent`.
    ReadContent,
}

/// State of the single-loop quoted flow scalar scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlQuoteScanPhase {
    /// Validate line-start indentation and document indicators before content.
    CheckLine,
    /// Scan non-whitespace content, quotes, and escapes.
    Content,
    /// Consume spaces, tabs, and line breaks between content runs.
    Blanks,
}

/// State of the single-loop plain scalar scanner.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlPlainScanPhase {
    /// Scan one non-blank plain-scalar content run.
    Content,
    /// Consume blanks, tabs, and line breaks between plain-scalar lines.
    Blanks,
    /// Verify a tab-indented line in block context is blank/comment-only.
    TabIndentLine,
}

/// Whether `fetch_plain_scalar` consumed at least one content byte.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlPlainProgress {
    /// No content bytes consumed yet.
    Empty,
    /// At least one content byte consumed.
    Consumed,
}

/// Scan a literal (`|`) or folded (`>`) block scalar and enqueue its token.
pub(crate) fn fetch_block_scalar(
    scanner: &mut YamlScanner<'_, '_>,
    style: YamlBlockScalarStyle,
) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;

    let start = scanner.pos;
    scanner.bump();
    scanner.unroll_non_block_indents();

    let header_spec = parse_block_header_indicators(scanner, start)?;
    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    if scanner_chars::is_breakz(scanner.peek()) == YamlMatch::Unmatched {
        return Err(scanner.syntax_error(start));
    }
    if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched {
        scanner.bump_break();
    }
    let content_start = scanner.pos;
    if scanner.peek().0 == b'\t' {
        return Err(scanner.syntax_error(scanner.pos));
    }

    let parent_indent = match scanner.indent {
        YamlIndentLevel::Root => ColNum(0_usize),
        YamlIndentLevel::Col(level) => level,
    };
    let detected = if header_spec.increment.0 > 0_usize {
        let explicit_indent = ColNum(parent_indent.0.saturating_add(header_spec.increment.0));
        YamlDetectedIndent {
            indent: explicit_indent,
            last_break: skip_indent_run(scanner, explicit_indent),
        }
    } else {
        detect_first_line_indent(scanner)
    };

    let header_pos = scanner.buf.block_headers.len();
    let Ok(header_idx) = u32::try_from(header_pos) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: YamlScanPos(header_pos),
        });
    };
    let Ok(indent_u32) = u32::try_from(detected.indent.0) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: YamlScanPos(detected.indent.0),
        });
    };
    let Ok(content_start_off) = SourceOffset::try_from(content_start.0) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: content_start,
        });
    };
    scanner.buf.block_headers.push(YamlBlockScalarHeader {
        chomp: header_spec.chomp,
        content_indent: ContentIndent(indent_u32),
        content_start: content_start_off,
        content_end: content_start_off,
    });

    let scalar_style = match style {
        YamlBlockScalarStyle::Literal => YamlScalarStyle::Literal,
        YamlBlockScalarStyle::Folded => YamlScalarStyle::Folded,
    };

    if scanner.is_eof() == YamlMatch::Matched {
        let tok = scanner::make_token(
            YamlScanTokenKind::Scalar(
                scalar_style,
                YamlBlockHeaderRef::At(BlockHeaderIdx(header_idx)),
            ),
            start,
            scanner.pos,
            YamlLineSpanKind::SingleLine,
        )?;
        scanner.buf.tokens.push_back(tok);
        return Ok(());
    }

    if scanner.col < detected.indent && scanner.col > parent_indent {
        return Err(scanner.syntax_error(scanner.pos));
    }

    let initial_end = match detected.last_break {
        YamlLastBreakPos::At(pos) => pos,
        YamlLastBreakPos::None => content_start,
    };
    let bounds = scan_block_content(scanner, detected.indent, initial_end, content_start);

    let Ok(text_end_off) = SourceOffset::try_from(bounds.text_end.0) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: bounds.text_end,
        });
    };
    if let Some(header) = scanner.buf.block_headers.get_mut(header_pos) {
        header.content_end = text_end_off;
    }

    let tok = scanner::make_token(
        YamlScanTokenKind::Scalar(
            scalar_style,
            YamlBlockHeaderRef::At(BlockHeaderIdx(header_idx)),
        ),
        start,
        bounds.content_end,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan block scalar content lines and trailing blank lines in one flat loop.
pub(crate) fn scan_block_content(
    scanner: &mut YamlScanner<'_, '_>,
    indent: ColNum,
    mut content_end: YamlScanPos,
    mut text_end: YamlScanPos,
) -> YamlBlockContentBounds {
    let mut phase = YamlBlockScanPhase::ReadContent;
    loop {
        match phase {
            YamlBlockScanPhase::ReadContent => {
                if scanner.col != indent || scanner.is_eof() == YamlMatch::Matched {
                    break;
                }
                if indent.0 == 0_usize && scanner.next_is_document_indicator() == YamlMatch::Matched
                {
                    break;
                }
                scanner.bump_class(YamlByteClass::NonBreak);
                text_end = scanner.pos;
                if scanner.is_eof() == YamlMatch::Matched {
                    content_end = scanner.pos;
                    break;
                }
                scanner.bump_break();
                content_end = scanner.pos;
                phase = YamlBlockScanPhase::SkipIndent;
            }
            YamlBlockScanPhase::SkipIndent => {
                if scanner.col < indent && scanner.peek().0 == b' ' {
                    scanner.bump_bounded_spaces(ByteCount(indent.0.saturating_sub(scanner.col.0)));
                }
                if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched {
                    scanner.bump_break();
                    content_end = scanner.pos;
                } else {
                    phase = YamlBlockScanPhase::ReadContent;
                }
            }
        }
    }
    YamlBlockContentBounds {
        content_end,
        text_end,
    }
}

/// Read optional chomping (`+`/`-`) and indentation digit (`1..=9`) in either order.
pub(crate) fn parse_block_header_indicators(
    scanner: &mut YamlScanner<'_, '_>,
    start: YamlScanPos,
) -> Result<YamlBlockHeaderSpec, YamlScanFailure> {
    let mut chomp = BlockChomp::Clip;
    let mut increment = IndentIncrement(0_usize);
    let first = scanner.peek().0;
    if matches!(first, b'+' | b'-') {
        chomp = if first == b'+' {
            BlockChomp::Keep
        } else {
            BlockChomp::Strip
        };
        scanner.bump();
        if scanner.peek().0.is_ascii_digit() {
            increment = read_block_indent_digit(scanner, start)?;
        }
    } else if first.is_ascii_digit() {
        increment = read_block_indent_digit(scanner, start)?;
        let second = scanner.peek().0;
        if matches!(second, b'+' | b'-') {
            chomp = if second == b'+' {
                BlockChomp::Keep
            } else {
                BlockChomp::Strip
            };
            scanner.bump();
        }
    } else {
        // Default clip chomping and auto-detected indentation.
    }
    Ok(YamlBlockHeaderSpec { chomp, increment })
}

/// Read a single nonzero block-scalar indentation digit (`1..=9`).
#[inline]
pub(crate) fn read_block_indent_digit(
    scanner: &mut YamlScanner<'_, '_>,
    start: YamlScanPos,
) -> Result<IndentIncrement, YamlScanFailure> {
    let digit = scanner.peek().0;
    if digit == b'0' || !digit.is_ascii_digit() {
        return Err(scanner.syntax_error(start));
    }
    scanner.bump();
    Ok(IndentIncrement(usize::from(digit.saturating_sub(b'0'))))
}

/// Skip up to `indent` spaces per line across leading empty lines of a block scalar.
pub(crate) fn skip_indent_run(
    scanner: &mut YamlScanner<'_, '_>,
    indent: ColNum,
) -> YamlLastBreakPos {
    let mut last_break = YamlLastBreakPos::None;
    loop {
        if scanner.col < indent && scanner.peek().0 == b' ' {
            scanner.bump_bounded_spaces(ByteCount(indent.0.saturating_sub(scanner.col.0)));
        }
        if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched {
            scanner.bump_break();
            last_break = YamlLastBreakPos::At(scanner.pos);
        } else {
            break;
        }
    }
    last_break
}

/// Auto-detect block scalar indentation from the first non-empty content line.
pub(crate) fn detect_first_line_indent(scanner: &mut YamlScanner<'_, '_>) -> YamlDetectedIndent {
    let mut max_indent = ColNum(0_usize);
    let mut last_break = YamlLastBreakPos::None;
    loop {
        scanner.bump_space_run();
        if scanner.col > max_indent {
            max_indent = scanner.col;
        }
        if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched {
            scanner.bump_break();
            last_break = YamlLastBreakPos::At(scanner.pos);
        } else {
            break;
        }
    }
    let min_indent = scanner_chars::indent_plus_one(scanner.indent);
    let mut resolved = max_indent.max(min_indent);
    if matches!(scanner.indent, YamlIndentLevel::Col(level) if level.0 > 0_usize) {
        resolved = resolved.max(ColNum(1_usize));
    }
    YamlDetectedIndent {
        indent: resolved,
        last_break,
    }
}

/// Scan a single- or double-quoted flow scalar and enqueue its token.
pub(crate) fn fetch_flow_scalar(
    scanner: &mut YamlScanner<'_, '_>,
    quoted: YamlQuotedKind,
) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    let start_line = scanner.line;
    scanner.bump();
    scan_quoted_body(scanner, quoted, start)?;

    scanner.bump();
    let token_end = scanner.pos;
    let lines = if scanner.line == start_line {
        YamlLineSpanKind::SingleLine
    } else {
        YamlLineSpanKind::MultiLine
    };

    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    let after = scanner.peek();
    if !((scanner.flow_level.0 > 0_usize && matches!(after.0, b',' | b'}' | b']'))
        || scanner_chars::is_breakz(after) == YamlMatch::Matched
        || (after.0 == b':'
            && (scanner.flow_level.0 > 0_usize || lines == YamlLineSpanKind::SingleLine)))
    {
        return Err(scanner.syntax_error(scanner.pos));
    }

    scanner_ws::skip_to_next_token(scanner)?;
    scanner.adjacent_value_allowed_at = scanner.pos;

    let style = match quoted {
        YamlQuotedKind::Single => YamlScalarStyle::SingleQuoted,
        YamlQuotedKind::Double => YamlScalarStyle::DoubleQuoted,
    };
    let tok = scanner::make_token(
        YamlScanTokenKind::Scalar(style, YamlBlockHeaderRef::Absent),
        start,
        token_end,
        lines,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan the body of a quoted flow scalar up to its closing quote in one flat loop.
pub(crate) fn scan_quoted_body(
    scanner: &mut YamlScanner<'_, '_>,
    quoted: YamlQuotedKind,
    start: YamlScanPos,
) -> Result<(), YamlScanFailure> {
    let mut phase = YamlQuoteScanPhase::CheckLine;
    loop {
        match phase {
            YamlQuoteScanPhase::CheckLine => {
                if scanner.col.0 == 0_usize
                    && scanner.next_is_document_indicator() == YamlMatch::Matched
                {
                    return Err(scanner.syntax_error(start));
                }
                if scanner.is_eof() == YamlMatch::Matched
                    || scanner_chars::col_lt_indent(scanner.col, scanner.indent)
                        == YamlMatch::Matched
                {
                    return Err(scanner.syntax_error(start));
                }
                phase = YamlQuoteScanPhase::Content;
            }
            YamlQuoteScanPhase::Content => {
                if scanner_chars::is_blank_or_breakz(scanner.peek()) == YamlMatch::Matched {
                    phase = YamlQuoteScanPhase::Blanks;
                    continue;
                }
                match quoted {
                    YamlQuotedKind::Single => {
                        scanner.bump_class(YamlByteClass::SingleQuoteRun);
                        if scanner.peek().0 == b'\'' {
                            if scanner.peek_nth(ByteCount(1_usize)).0 == b'\'' {
                                scanner.bump();
                                scanner.bump();
                            } else {
                                break;
                            }
                        } else {
                            phase = YamlQuoteScanPhase::Blanks;
                        }
                    }
                    YamlQuotedKind::Double => {
                        scanner.bump_class(YamlByteClass::DoubleQuoteRun);
                        match scanner.peek().0 {
                            b'"' => break,
                            b'\\'
                                if scanner_chars::is_break(
                                    scanner.peek_nth(ByteCount(1_usize)),
                                ) == YamlMatch::Matched =>
                            {
                                scanner.bump();
                                scanner.bump_break();
                                phase = YamlQuoteScanPhase::Blanks;
                            }
                            b'\\' => scan_double_escape(scanner, start)?,
                            _ => phase = YamlQuoteScanPhase::Blanks,
                        }
                    }
                }
            }
            YamlQuoteScanPhase::Blanks => match scanner.peek().0 {
                b' ' => scanner.bump_space_run(),
                b'\t' => {
                    if scanner.leading_whitespace == YamlLineLead::WhitespaceOnly
                        && scanner_chars::col_lt_indent(scanner.col, scanner.indent)
                            == YamlMatch::Matched
                    {
                        return Err(scanner.syntax_error(scanner.pos));
                    }
                    scanner.bump_blank();
                }
                b'\n' | b'\r' => scanner.bump_break(),
                _ => phase = YamlQuoteScanPhase::CheckLine,
            },
        }
    }
    Ok(())
}

/// Validate and consume one double-quoted backslash escape sequence at `scanner.pos`.
pub(crate) fn scan_double_escape(
    scanner: &mut YamlScanner<'_, '_>,
    start: YamlScanPos,
) -> Result<(), YamlScanFailure> {
    let hex_len = match scanner.peek_nth(ByteCount(1_usize)).0 {
        b'0' | b'a' | b'b' | b't' | b'\t' | b'n' | b'v' | b'f' | b'r' | b'e' | b' ' | b'"'
        | b'/' | b'\\' | b'N' | b'_' | b'L' | b'P' => 0_usize,
        b'x' => 2_usize,
        b'u' => 4_usize,
        b'U' => 8_usize,
        _ => return Err(scanner.syntax_error(start)),
    };
    scanner.bump();
    scanner.bump();

    if hex_len > 0_usize {
        let mut value = 0_u32;
        for idx in 0_usize..hex_len {
            let ch = scanner.peek_nth(ByteCount(idx)).0;
            let digit = match ch {
                b'0'..=b'9' => ch.saturating_sub(b'0'),
                b'a'..=b'f' => ch.saturating_sub(b'a').saturating_add(10_u8),
                b'A'..=b'F' => ch.saturating_sub(b'A').saturating_add(10_u8),
                _ => return Err(scanner.syntax_error(start)),
            };
            value = value
                .saturating_mul(16_u32)
                .saturating_add(u32::from(digit));
        }
        if value > u32::from(char::MAX) {
            return Err(scanner.syntax_error(start));
        }
        scanner.pos = YamlScanPos(scanner.pos.0.saturating_add(hex_len));
        scanner.col = ColNum(scanner.col.0.saturating_add(hex_len));
    }
    Ok(())
}

/// Advance one byte in a tab-indented plain-scalar line, verifying it is blank/comment-only.
pub(crate) fn step_plain_tab_indent(
    scanner: &mut YamlScanner<'_, '_>,
) -> Result<YamlPlainScanPhase, YamlScanFailure> {
    match scanner.peek().0 {
        b' ' => {
            scanner.bump_space_run();
            Ok(YamlPlainScanPhase::TabIndentLine)
        }
        b'\t' => {
            scanner.bump_blank();
            Ok(YamlPlainScanPhase::TabIndentLine)
        }
        b'#' => {
            scanner_ws::eat_comment(scanner)?;
            Ok(YamlPlainScanPhase::Blanks)
        }
        b'\n' | b'\r' => {
            scanner.bump_break();
            Ok(YamlPlainScanPhase::Blanks)
        }
        byte if scanner_chars::is_breakz(YamlByte(byte)) == YamlMatch::Matched => {
            Ok(YamlPlainScanPhase::Blanks)
        }
        _ => Err(scanner.syntax_error(scanner.pos)),
    }
}

/// Scan an unquoted YAML 1.2 plain scalar and enqueue its token.
pub(crate) fn fetch_plain_scalar(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;
    scanner.unroll_non_block_indents();

    let min_indent = scanner_chars::indent_plus_one(scanner.indent);
    let start = scanner.pos;
    let flow = scanner.flow_context();
    if flow == YamlFlowContext::Flow && scanner.col < min_indent {
        return Err(scanner.syntax_error(start));
    }

    let start_line = scanner.line;
    let mut end = scanner.pos;
    let mut lines = YamlLineSpanKind::SingleLine;
    let mut progress = YamlPlainProgress::Empty;
    let mut phase = YamlPlainScanPhase::Content;

    loop {
        match phase {
            YamlPlainScanPhase::Content => {
                if (scanner.col.0 == 0_usize
                    && scanner.next_is_document_indicator() == YamlMatch::Matched)
                    || scanner.peek().0 == b'#'
                {
                    break;
                }
                let (cur, next) = (scanner.peek(), scanner.peek_nth(ByteCount(1_usize)));
                if flow == YamlFlowContext::Flow
                    && cur.0 == b'-'
                    && scanner_chars::is_flow(next) == YamlMatch::Matched
                {
                    return Err(scanner.syntax_error(scanner.pos));
                }
                if scanner_chars::is_blank_or_breakz(cur) == YamlMatch::Unmatched
                    && scanner_chars::ends_plain_scalar(cur, next, flow) == YamlMatch::Unmatched
                {
                    scanner.leading_whitespace = YamlLineLead::HasContent;
                    scanner.bump_plain_run(flow);
                    end = scanner.pos;
                    lines = if scanner.line == start_line {
                        YamlLineSpanKind::SingleLine
                    } else {
                        YamlLineSpanKind::MultiLine
                    };
                    progress = YamlPlainProgress::Consumed;
                }
                let after = scanner.peek();
                if scanner_chars::is_blank(after) == YamlMatch::Unmatched
                    && scanner_chars::is_break(after) == YamlMatch::Unmatched
                {
                    break;
                }
                phase = YamlPlainScanPhase::Blanks;
            }
            YamlPlainScanPhase::Blanks => match scanner.peek().0 {
                b' ' => scanner.bump_space_run(),
                b'\t'
                    if scanner.leading_whitespace == YamlLineLead::WhitespaceOnly
                        && scanner.col < min_indent =>
                {
                    scanner.bump_blank();
                    phase = YamlPlainScanPhase::TabIndentLine;
                }
                b'\t' => scanner.bump_blank(),
                b'\n' | b'\r' => scanner.bump_break(),
                _ => {
                    if flow == YamlFlowContext::Block && scanner.col < min_indent {
                        break;
                    }
                    phase = YamlPlainScanPhase::Content;
                }
            },
            YamlPlainScanPhase::TabIndentLine => phase = step_plain_tab_indent(scanner)?,
        }
    }

    if scanner.leading_whitespace == YamlLineLead::WhitespaceOnly {
        scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;
    }
    if progress == YamlPlainProgress::Empty {
        return Err(scanner.syntax_error(start));
    }
    let tok = scanner::make_token(
        YamlScanTokenKind::Scalar(YamlScalarStyle::Plain, YamlBlockHeaderRef::Absent),
        start,
        end,
        lines,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}
