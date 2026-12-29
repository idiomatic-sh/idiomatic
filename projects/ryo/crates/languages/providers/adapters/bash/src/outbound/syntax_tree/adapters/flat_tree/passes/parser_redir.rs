//! Iterative parsing of Bash file redirections, here-strings, and here-documents (quoted & unquoted).

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, PendingHeredoc};
use super::parser_frames::{CmdFrame, HeredocFinishState, ParseFrame, WordContext, WordFrame};
use super::parser_word;
use super::string_decode;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::{Count, Flag};

/// Test whether `parser` sits on a redirection operator (optional leading fd digits + `<`/`>`/`&>`).
pub(super) fn is_redirect_start(parser: &BashParser<'_, '_>) -> Flag {
    let byte = parser.peek();
    if byte == b'<' || byte == b'>' {
        if parser.peek_at(1_usize) == b'(' {
            return Flag::Lowered;
        }
        return Flag::Raised;
    }
    if byte == b'&' && parser.peek_at(1_usize) == b'>' {
        return Flag::Raised;
    }
    if byte.is_ascii_digit() {
        let mut scan = parser.pos;
        while scan < parser.bytes.len()
            && parser
                .bytes
                .get(scan)
                .copied()
                .unwrap_or(0_u8)
                .is_ascii_digit()
        {
            scan = scan.saturating_add(1_usize);
        }
        let after = parser.bytes.get(scan).copied().unwrap_or(0_u8);
        if (after == b'<' || after == b'>')
            && parser.bytes.get(scan.saturating_add(1_usize)) != Some(&b'(')
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Parse one `FileRedirect`, `HeredocRedirect`, or `HerestringRedirect` and attach to `parent`.
pub(super) fn parse_redirect_into(
    parser: &mut BashParser<'_, '_>,
    parent: u32,
    field: Field,
) -> Result<(), ParseFailure> {
    let redir_start = parser.pos_u32();
    let fd_node = if parser.peek().is_ascii_digit() {
        let fd_s = parser.pos_u32();
        while parser.pos < parser.bytes.len() && parser.peek().is_ascii_digit() {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
        let fd_e = parser.pos_u32();
        parser.alloc_node(Node::FileDescriptor, fd_s, fd_e)?
    } else {
        NONE_NODE
    };

    if parser.starts_with(b"<<<") == Flag::Raised {
        return parse_herestring(parser, redir_start, fd_node, parent, field);
    }
    if parser.starts_with(b"<<") == Flag::Raised {
        return parse_heredoc_header(parser, redir_start, fd_node, parent, field);
    }
    parse_file_redirect(parser, redir_start, fd_node, parent, field)
}

/// Parse a `<<< word` here-string redirection.
fn parse_herestring(
    parser: &mut BashParser<'_, '_>,
    redir_start: u32,
    fd_node: u32,
    parent: u32,
    field: Field,
) -> Result<(), ParseFailure> {
    let op_start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(3_usize);
    let op_end = parser.pos_u32();
    parser.emit_tok(Token::HerestringOp, Field::None, op_start, op_end);
    let node = parser.alloc_node(Node::HerestringRedirect, redir_start, op_end)?;
    parser.set_op(
        node,
        OpToken::Tok {
            kind: Token::HerestringOp,
            field: Field::None,
            start: op_start,
            end: op_end,
        },
    )?;
    if fd_node != NONE_NODE {
        parser.append_child(node, fd_node, Field::Descriptor)?;
    }
    parser.append_child(parent, node, field)?;
    parser.set_end(parent, op_end)?;
    parser.skip_hspace();
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::FinishRedirectDest {
            redir_node: node,
            field: Field::None,
        }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::Normal,
    }));
    Ok(())
}

/// Parse a `<<DELIM` or `<<-DELIM` here-document header and queue its body scan for the next newline.
fn parse_heredoc_header(
    parser: &mut BashParser<'_, '_>,
    redir_start: u32,
    fd_node: u32,
    parent: u32,
    field: Field,
) -> Result<(), ParseFailure> {
    let op_start = parser.pos_u32();
    let strip_tabs = if parser.peek_at(2_usize) == b'-' {
        parser.pos = parser.pos.saturating_add(3_usize);
        Flag::Raised
    } else {
        parser.pos = parser.pos.saturating_add(2_usize);
        Flag::Lowered
    };
    let op_tok = if strip_tabs == Flag::Raised {
        Token::HeredocStripOp
    } else {
        Token::Shl
    };
    let op_end = parser.pos_u32();
    parser.emit_tok(op_tok, Field::None, op_start, op_end);
    let node = parser.alloc_node(Node::HeredocRedirect, redir_start, op_end)?;
    parser.set_op(
        node,
        OpToken::Tok {
            kind: op_tok,
            field: Field::None,
            start: op_start,
            end: op_end,
        },
    )?;
    if fd_node != NONE_NODE {
        parser.append_child(node, fd_node, Field::Descriptor)?;
    }
    parser.skip_hspace();
    let delim = scan_heredoc_delim(parser)?;
    let hstart = parser.alloc_node(Node::HeredocStart, delim.start, delim.end)?;
    parser.append_child(node, hstart, Field::None)?;
    parser.set_end(node, delim.end)?;
    parser.append_child(parent, node, field)?;
    parser.set_end(parent, delim.end)?;
    parser.heredocs.push(PendingHeredoc {
        redir_node: node,
        delim_start: delim.start,
        delim_end: delim.end,
        strip_tabs,
        quoted: delim.quoted,
    });
    Ok(())
}

/// Parse a standard file I/O redirection (`<`, `>`, `>>`, `>|`, `<&`, `>&`, `<&-`, `>&-`, `&>`, `&>>`, `<>`).
fn parse_file_redirect(
    parser: &mut BashParser<'_, '_>,
    redir_start: u32,
    fd_node: u32,
    parent: u32,
    field: Field,
) -> Result<(), ParseFailure> {
    let op_start = parser.pos_u32();
    let (op_tok, op_len, is_close_fd) = if parser.starts_with(b"&>>") == Flag::Raised {
        if parser.version == BashVersion::Bash3 {
            let err_end = schemas::to_offset(parser.pos.saturating_add(3_usize)).0;
            return Err(BashParser::syntax_err_span(op_start, err_end));
        }
        (Token::RedirectBothAppend, 3_usize, Flag::Lowered)
    } else if parser.starts_with(b"<&-") == Flag::Raised {
        (Token::RedirectInClose, 3_usize, Flag::Raised)
    } else if parser.starts_with(b">&-") == Flag::Raised {
        (Token::RedirectOutClose, 3_usize, Flag::Raised)
    } else if parser.starts_with(b"&>") == Flag::Raised {
        (Token::RedirectBoth, 2_usize, Flag::Lowered)
    } else if parser.starts_with(b">>") == Flag::Raised {
        (Token::Shr, 2_usize, Flag::Lowered)
    } else if parser.starts_with(b">|") == Flag::Raised {
        (Token::RedirectClobber, 2_usize, Flag::Lowered)
    } else if parser.starts_with(b"<&") == Flag::Raised {
        (Token::RedirectInDup, 2_usize, Flag::Lowered)
    } else if parser.starts_with(b">&") == Flag::Raised {
        (Token::RedirectOutDup, 2_usize, Flag::Lowered)
    } else if parser.starts_with(b"<>") == Flag::Raised {
        (Token::PunctLex, 2_usize, Flag::Lowered)
    } else if parser.peek() == b'>' {
        (Token::Gt, 1_usize, Flag::Lowered)
    } else if parser.peek() == b'<' {
        (Token::Lt, 1_usize, Flag::Lowered)
    } else {
        return Err(parser.syntax_err_here());
    };
    parser.pos = parser.pos.saturating_add(op_len);
    let op_end = parser.pos_u32();
    parser.emit_tok(op_tok, Field::None, op_start, op_end);
    let node = parser.alloc_node(Node::FileRedirect, redir_start, op_end)?;
    parser.set_op(
        node,
        OpToken::Tok {
            kind: op_tok,
            field: Field::None,
            start: op_start,
            end: op_end,
        },
    )?;
    if fd_node != NONE_NODE {
        parser.append_child(node, fd_node, Field::Descriptor)?;
    }
    parser.append_child(parent, node, field)?;
    parser.set_end(parent, op_end)?;
    if is_close_fd == Flag::Raised {
        return Ok(());
    }
    parser.skip_hspace();
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::FinishRedirectDest {
            redir_node: node,
            field: Field::Destination,
        }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::Normal,
    }));
    Ok(())
}

/// Scanned here-document delimiter bounds and quoting status.
struct HeredocDelim {
    /// Start byte offset in source.
    start: u32,
    /// Exclusive end byte offset in source.
    end: u32,
    /// Whether any part of the delimiter was quoted or escaped.
    quoted: Flag,
}

/// Scan a here-document delimiter word (supporting `'EOF'`, `"EOF"`, `\EOF`, `EOF`).
fn scan_heredoc_delim(parser: &mut BashParser<'_, '_>) -> Result<HeredocDelim, ParseFailure> {
    let start = parser.pos_u32();
    let mut quoted = Flag::Lowered;
    while parser.pos < parser.bytes.len() {
        let byte = parser.peek();
        if matches!(
            byte,
            b' ' | b'\t' | b'\n' | b'\r' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>'
        ) {
            break;
        }
        if byte == b'\'' {
            quoted = Flag::Raised;
            parser.pos = parser.pos.saturating_add(1_usize);
            while parser.pos < parser.bytes.len() && parser.peek() != b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            if parser.peek() == b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else {
                return Err(parser.syntax_err_here());
            }
        } else if byte == b'"' {
            quoted = Flag::Raised;
            parser.pos = parser.pos.saturating_add(1_usize);
            while parser.pos < parser.bytes.len() && parser.peek() != b'"' {
                if parser.peek() == b'\\' && parser.pos.saturating_add(1_usize) < parser.bytes.len()
                {
                    parser.pos = parser.pos.saturating_add(2_usize);
                } else {
                    parser.pos = parser.pos.saturating_add(1_usize);
                }
            }
            if parser.peek() == b'"' {
                parser.pos = parser.pos.saturating_add(1_usize);
            } else {
                return Err(parser.syntax_err_here());
            }
        } else if byte == b'\\' {
            quoted = Flag::Raised;
            parser.pos = parser.pos.saturating_add(2_usize).min(parser.bytes.len());
        } else {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
    }
    let end = parser.pos_u32();
    if end == start {
        return Err(parser.syntax_err_here());
    }
    Ok(HeredocDelim { start, end, quoted })
}

/// Located byte boundaries for one here-document body and optional closing delimiter line.
struct HeredocScan {
    /// Start byte offset of body.
    body_start: u32,
    /// Exclusive end byte offset of body.
    body_end: u32,
    /// Start byte offset of closing delimiter token (when `found_end == Flag::Raised`).
    end_delim_start: u32,
    /// Exclusive end byte offset of closing delimiter token.
    end_delim_end: u32,
    /// Whether the closing delimiter line was located before EOF.
    found_end: Flag,
    /// Byte position immediately following the closing delimiter line (or EOF).
    resume_pos: usize,
}

/// Scan lines starting at `parser.pos` to locate the closing delimiter of `heredoc`.
fn locate_heredoc_bounds(
    parser: &mut BashParser<'_, '_>,
    heredoc: PendingHeredoc,
) -> Result<HeredocScan, ParseFailure> {
    let delim_s = schemas::u32_to_usize(heredoc.delim_start);
    let delim_e = schemas::u32_to_usize(heredoc.delim_end);
    let target = string_decode::unquote_heredoc_delim(parser.source_slice(delim_s, delim_e)?);
    let target_bytes = target.as_bytes();
    let body_start = parser.pos_u32();
    let mut scan = parser.pos;
    let mut found_end = Flag::Lowered;
    let mut end_delim_start = body_start;
    let mut end_delim_end = body_start;

    while scan < parser.bytes.len() {
        let line_start = scan;
        let mut check = line_start;
        if heredoc.strip_tabs == Flag::Raised {
            while parser.bytes.get(check) == Some(&b'\t') {
                check = check.saturating_add(1_usize);
            }
        }
        let mut line_end = line_start;
        while line_end < parser.bytes.len() && parser.bytes.get(line_end) != Some(&b'\n') {
            line_end = line_end.saturating_add(1_usize);
        }
        let trimmed_end = if line_end > check
            && parser.bytes.get(line_end.saturating_sub(1_usize)) == Some(&b'\r')
        {
            line_end.saturating_sub(1_usize)
        } else {
            line_end
        };
        let next_pos = if parser.bytes.get(line_end) == Some(&b'\n') {
            line_end.saturating_add(1_usize)
        } else {
            line_end
        };
        let line_slice = parser.byte_slice(check, trimmed_end)?;
        if line_slice == target_bytes {
            end_delim_start = schemas::to_offset(check).0;
            end_delim_end = schemas::to_offset(trimmed_end).0;
            scan = next_pos;
            found_end = Flag::Raised;
            break;
        }
        scan = next_pos;
    }

    let body_end = if found_end == Flag::Raised {
        end_delim_start
    } else {
        schemas::to_offset(scan).0
    };
    Ok(HeredocScan {
        body_start,
        body_end,
        end_delim_start,
        end_delim_end,
        found_end,
        resume_pos: scan,
    })
}

/// Flush a FIFO batch, resuming after expansions without shifting its tail.
/// Nested bodies append their own entries after the suspended batch.
pub(super) fn step_flush_heredocs(
    parser: &mut BashParser<'_, '_>,
    mut next: Count,
) -> Result<(), ParseFailure> {
    while let Some(&heredoc) = parser.heredocs.get(next.0) {
        next.0 += 1;
        let bounds = locate_heredoc_bounds(parser, heredoc)?;
        let body_node = parser.alloc_node(Node::HeredocBody, bounds.body_start, bounds.body_end)?;
        parser.append_child(heredoc.redir_node, body_node, Field::None)?;
        if heredoc.quoted == Flag::Raised || bounds.body_start == bounds.body_end {
            if bounds.body_end > bounds.body_start {
                let content =
                    parser.alloc_node(Node::HeredocContent, bounds.body_start, bounds.body_end)?;
                parser.append_child(body_node, content, Field::None)?;
            }
            if bounds.found_end == Flag::Raised {
                let hend = parser.alloc_node(
                    Node::HeredocEnd,
                    bounds.end_delim_start,
                    bounds.end_delim_end,
                )?;
                parser.append_child(heredoc.redir_node, hend, Field::None)?;
                parser.set_end(heredoc.redir_node, bounds.end_delim_end)?;
            } else {
                parser.set_end(heredoc.redir_node, bounds.body_end)?;
            }
            parser.pos = bounds.resume_pos;
            continue;
        }
        let body_start_usize = schemas::u32_to_usize(bounds.body_start);
        let body_end_usize = schemas::u32_to_usize(bounds.body_end);
        let saved_bytes_len = parser.bytes.len();
        let saved_heredoc_floor = parser.heredoc_floor;
        let Some(bounded_bytes) = parser.source.as_bytes().get(..body_end_usize) else {
            parser.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        parser.bytes = bounded_bytes;
        parser.pos = body_start_usize;
        parser.heredoc_floor = parser.heredocs.len();
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::FinishHeredocBody(
                HeredocFinishState {
                    redir_node: heredoc.redir_node,
                    end_delim_start: bounds.end_delim_start,
                    end_delim_end: bounds.end_delim_end,
                    found_end: bounds.found_end,
                    resume_pos: bounds.resume_pos,
                    saved_bytes_len,
                    saved_heredoc_floor,
                    next_heredoc: next,
                },
            )));
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
                body_node,
                body_end: body_end_usize,
            }));
        return Ok(());
    }
    parser.heredocs.truncate(parser.heredoc_floor);
    Ok(())
}

/// Step an unquoted here-document body, emitting `HeredocContent` chunks and expansion children.
pub(super) fn step_heredoc_body_loop(
    parser: &mut BashParser<'_, '_>,
    body_node: u32,
    body_end: usize,
) -> Result<(), ParseFailure> {
    if parser.pos >= body_end {
        return Ok(());
    }
    if parser.peek() == b'$'
        && parser_word::starts_double_string_interp(parser.peek_at(1_usize)) == Flag::Raised
    {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyAfterInterp {
                body_node,
                body_end,
            }));
        return parser_word::start_dollar_construct(parser);
    }
    if parser.peek() == b'`' {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyAfterInterp {
                body_node,
                body_end,
            }));
        return parser_word::start_backtick(parser);
    }
    let chunk_s = parser.pos_u32();
    while parser.pos < body_end {
        let byte = parser.peek();
        if byte == b'`' {
            break;
        }
        if byte == b'$' {
            if parser_word::starts_double_string_interp(parser.peek_at(1_usize)) == Flag::Raised {
                break;
            }
            parser.pos = parser.pos.saturating_add(1_usize);
            continue;
        }
        if byte == b'\\' {
            let next = parser.peek_at(1_usize);
            if parser.pos.saturating_add(1_usize) < body_end
                && matches!(next, b'$' | b'`' | b'\\' | b'\n')
            {
                parser.pos = parser.pos.saturating_add(2_usize);
            } else {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            continue;
        }
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let chunk_e = parser.pos_u32();
    if chunk_e > chunk_s {
        let content = parser.alloc_node(Node::HeredocContent, chunk_s, chunk_e)?;
        parser.append_child(body_node, content, Field::None)?;
        parser.set_end(body_node, chunk_e)?;
    }
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
            body_node,
            body_end,
        }));
    Ok(())
}

/// Attach a completed interpolation inside an unquoted here-document and resume scanning.
pub(super) fn step_heredoc_body_after_interp(
    parser: &mut BashParser<'_, '_>,
    body_node: u32,
    body_end: usize,
) -> Result<(), ParseFailure> {
    let interp = parser.pop_value()?;
    let i_end = parser.node_end(interp)?;
    parser.append_child(body_node, interp, Field::None)?;
    parser.set_end(body_node, i_end)?;
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
            body_node,
            body_end,
        }));
    Ok(())
}

/// Restore outer parser bounds, attach `HeredocEnd`, and resume flushing remaining heredocs.
pub(super) fn step_finish_heredoc_body(
    parser: &mut BashParser<'_, '_>,
    state: HeredocFinishState,
) -> Result<(), ParseFailure> {
    let Some(restored) = parser.source.as_bytes().get(..state.saved_bytes_len) else {
        parser.invariant_broken = Flag::Raised;
        return Err(ParseFailure::Library);
    };
    parser.bytes = restored;
    parser.heredoc_floor = state.saved_heredoc_floor;
    if state.found_end == Flag::Raised {
        let hend =
            parser.alloc_node(Node::HeredocEnd, state.end_delim_start, state.end_delim_end)?;
        parser.append_child(state.redir_node, hend, Field::None)?;
        parser.set_end(state.redir_node, state.end_delim_end)?;
    } else {
        parser.set_end(state.redir_node, schemas::to_offset(state.resume_pos).0)?;
    }
    parser.pos = state.resume_pos;
    step_flush_heredocs(parser, state.next_heredoc)
}
