//! Leaf word, string literal, brace range, and extglob scanners for the Bash parser.

use super::super::schemas;
use super::super::types::ParseFailure;
use super::parser::{BashParser, is_bash_number};
use super::parser_frames::WordContext;
use super::parser_word::at_word_end;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Result of attempting to scan `{digits..digits}`.
pub(super) enum BraceMatch {
    /// Not a numeric brace range.
    None,
    /// Scanned `Node::BraceExpression`.
    Matched(u32),
}

/// Scan single-quoted `'...'` into `Node::RawString`.
pub(super) fn scan_raw_string(parser: &mut BashParser<'_, '_>) -> Result<u32, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    while parser.pos < parser.bytes.len() && parser.peek() != b'\'' {
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    if parser.peek() != b'\'' {
        return Err(parser.syntax_err_here());
    }
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.alloc_node(Node::RawString, start, end)
}

/// Scan ANSI-C `$'...'` into `Node::AnsiCString`.
pub(super) fn scan_ansi_c_string(parser: &mut BashParser<'_, '_>) -> Result<u32, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    while parser.pos < parser.bytes.len() && parser.peek() != b'\'' {
        if parser.peek() == b'\\' && parser.pos.saturating_add(1_usize) < parser.bytes.len() {
            parser.pos = parser.pos.saturating_add(2_usize);
        } else {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
    }
    if parser.peek() != b'\'' {
        return Err(parser.syntax_err_here());
    }
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.alloc_node(Node::AnsiCString, start, end)
}

/// Try to scan `{digits..digits}` into `Node::BraceExpression`.
pub(super) fn try_scan_brace_range(
    parser: &mut BashParser<'_, '_>,
) -> Result<BraceMatch, ParseFailure> {
    let mut scan = parser.pos.saturating_add(1_usize);
    let n1_s = scan;
    while parser
        .bytes
        .get(scan)
        .copied()
        .unwrap_or(0_u8)
        .is_ascii_digit()
    {
        scan = scan.saturating_add(1_usize);
    }
    let n1_e = scan;
    if n1_e == n1_s || parser.bytes.get(scan..scan.saturating_add(2_usize)) != Some(b"..") {
        return Ok(BraceMatch::None);
    }
    let dd_s = scan;
    scan = scan.saturating_add(2_usize);
    let dd_e = scan;
    let n2_s = scan;
    while parser
        .bytes
        .get(scan)
        .copied()
        .unwrap_or(0_u8)
        .is_ascii_digit()
    {
        scan = scan.saturating_add(1_usize);
    }
    let n2_e = scan;
    if n2_e == n2_s || parser.bytes.get(scan) != Some(&b'}') {
        return Ok(BraceMatch::None);
    }
    let lb_s = parser.pos_u32();
    let lb_e = schemas::to_offset(parser.pos.saturating_add(1_usize)).0;
    let rb_s = schemas::to_offset(scan).0;
    let rb_e = schemas::to_offset(scan.saturating_add(1_usize)).0;
    parser.pos = scan.saturating_add(1_usize);
    parser.emit_tok(Token::LBrace, Field::None, lb_s, lb_e);
    parser.emit_tok(
        Token::DotDot,
        Field::None,
        schemas::to_offset(dd_s).0,
        schemas::to_offset(dd_e).0,
    );
    parser.emit_tok(Token::RBrace, Field::None, rb_s, rb_e);
    let bnode = parser.alloc_node(Node::BraceExpression, lb_s, rb_e)?;
    let n1 = parser.alloc_node(
        Node::Number,
        schemas::to_offset(n1_s).0,
        schemas::to_offset(n1_e).0,
    )?;
    let n2 = parser.alloc_node(
        Node::Number,
        schemas::to_offset(n2_s).0,
        schemas::to_offset(n2_e).0,
    )?;
    parser.append_child(bnode, n1, Field::None)?;
    parser.append_child(bnode, n2, Field::None)?;
    Ok(BraceMatch::Matched(bnode))
}

/// Scan an extglob pattern (`@(...)`, `!(...)`, `?(...)`, `+(...)`, `*(...)`) iteratively.
pub(super) fn scan_extglob(parser: &mut BashParser<'_, '_>) -> Result<u32, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let mut depth = 1_usize;
    while parser.pos < parser.bytes.len() && depth > 0_usize {
        match parser.peek() {
            b'\\' => parser.pos = parser.pos.saturating_add(2_usize).min(parser.bytes.len()),
            b'(' => {
                depth = depth.saturating_add(1_usize);
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            b')' => {
                depth = depth.saturating_sub(1_usize);
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            _ => parser.pos = parser.pos.saturating_add(1_usize),
        }
    }
    if depth != 0_usize {
        return Err(parser.syntax_err_here());
    }
    let end = parser.pos_u32();
    parser.alloc_node(Node::ExtglobPattern, start, end)
}

/// Scan an unquoted plain word chunk into `Node::Number` or `Node::Word`.
pub(super) fn scan_plain_word_chunk(
    parser: &mut BashParser<'_, '_>,
    context: WordContext,
) -> Result<u32, ParseFailure> {
    let start = parser.pos_u32();
    while parser.pos < parser.bytes.len() {
        let byte = parser.peek();
        if matches!(byte, b'\'' | b'"' | b'$' | b'`') {
            break;
        }
        if at_word_end(parser, context) == Flag::Raised {
            break;
        }
        if context != WordContext::SubscriptKey
            && matches!(byte, b'@' | b'!' | b'?' | b'+' | b'*')
            && parser.peek_at(1_usize) == b'('
        {
            break;
        }
        if byte == b'\\' {
            if parser.pos.saturating_add(1_usize) < parser.bytes.len() {
                parser.pos = parser.pos.saturating_add(2_usize);
            } else {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            continue;
        }
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let end = parser.pos_u32();
    if end == start {
        return Err(parser.syntax_err_here());
    }
    let slice = parser.source_slice(schemas::u32_to_usize(start), schemas::u32_to_usize(end))?;
    let kind = if is_bash_number(slice) == Flag::Raised {
        Node::Number
    } else {
        Node::Word
    };
    parser.alloc_node(kind, start, end)
}
