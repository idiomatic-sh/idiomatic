//! Iterative parsing of Bash file redirections, here-strings, and here-documents (quoted & unquoted).

use super::super::constants::{
    NONE_NODE, TOK_HERESTRING, TOK_REDIR_BOTH, TOK_REDIR_BOTH_APPEND, TOK_REDIR_CLOBBER,
    TOK_REDIR_IN_CLOSE, TOK_REDIR_IN_DUP, TOK_REDIR_OUT_CLOSE, TOK_REDIR_OUT_DUP, TOK_REDIR_RW,
    TOK_SHL, TOK_SHR,
};
use super::super::schemas;
use super::super::types::{
    BashBytePos, BashBytes, ByteLen, NodeIdx, OpToken, ParseFailure, SliceIdx, SourcePos,
};
use super::parser_core::{self, BashParser, PendingHeredoc};
use super::parser_frames::{CmdFrame, HeredocFinishState, ParseFrame, WordContext, WordFrame};
use super::string_decode;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

/// Scanned here-document delimiter bounds and quoting status.
struct HeredocDelim {
    /// Start byte offset in source.
    start: BashBytePos,
    /// Exclusive end byte offset in source.
    end: BashBytePos,
    /// Whether any part of the delimiter was quoted or escaped.
    quoted: Flag,
}

/// Active quote state for single-loop here-document delimiter scanning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DelimScanMode {
    /// Outside quotes.
    Unquoted,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
}

/// Located byte boundaries for one here-document body and optional closing delimiter line.
struct HeredocScan {
    /// Start byte offset of body.
    body_start: BashBytePos,
    /// Exclusive end byte offset of body.
    body_end: BashBytePos,
    /// Start byte offset of closing delimiter token (when `found_end == Flag::Raised`).
    end_delim_start: BashBytePos,
    /// Exclusive end byte offset of closing delimiter token.
    end_delim_end: BashBytePos,
    /// Whether the closing delimiter line was located before EOF.
    found_end: Flag,
    /// Byte position immediately following the closing delimiter line (or EOF).
    resume_pos: SourcePos,
}

/// Active phase for single-loop line scanning in `locate_heredoc_bounds`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LineScanPhase {
    /// Skipping leading tabs on a `<<-` line.
    StripTabs,
    /// Advancing to `\n` to complete the current line.
    FindEol {
        /// First byte after stripped leading tabs.
        check: SourcePos,
    },
}

impl BashParser<'_, '_> {
    /// Parse one `FileRedirect`, `HeredocRedirect`, or `HerestringRedirect` and attach to `parent`.
    pub(super) fn parse_redirect_into(
        &mut self,
        parent: NodeIdx,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let redir_start = self.pos_byte();
        let fd_node = if self.peek().0.is_ascii_digit() {
            let fd_s = self.pos_byte();
            while self.pos.0 < self.bytes.0.len() && self.peek().0.is_ascii_digit() {
                self.pos.0 = self.pos.0.saturating_add(1_usize);
            }
            let fd_e = self.pos_byte();
            self.alloc_node(Node::FileDescriptor, fd_s, fd_e)?
        } else {
            NONE_NODE
        };

        if self.starts_with(TOK_HERESTRING) == Flag::Raised {
            return self.parse_herestring(redir_start, fd_node, parent, field);
        }
        if self.starts_with(TOK_SHL) == Flag::Raised {
            return self.parse_heredoc_header(redir_start, fd_node, parent, field);
        }
        self.parse_file_redirect(redir_start, fd_node, parent, field)
    }

    /// Parse a `<<< word` here-string redirection.
    fn parse_herestring(
        &mut self,
        redir_start: BashBytePos,
        fd_node: NodeIdx,
        parent: NodeIdx,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let op_start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(3_usize);
        let op_end = self.pos_byte();
        self.emit_tok(Token::HerestringOp, Field::None, op_start, op_end);
        let node = self.alloc_node(Node::HerestringRedirect, redir_start, op_end)?;
        self.set_op(
            node,
            OpToken::Tok {
                kind: Token::HerestringOp,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        if fd_node != NONE_NODE {
            self.append_child(node, fd_node, Field::Descriptor)?;
        }
        self.append_child(parent, node, field)?;
        self.set_end(parent, op_end)?;
        self.skip_hspace();
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::FinishRedirectDest {
                redir_node: node,
                field: Field::None,
            }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::Normal,
        }));
        Ok(())
    }

    /// Parse a `<<DELIM` or `<<-DELIM` here-document header and queue its body scan for the next newline.
    fn parse_heredoc_header(
        &mut self,
        redir_start: BashBytePos,
        fd_node: NodeIdx,
        parent: NodeIdx,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let op_start = self.pos_byte();
        let strip_tabs = if self.peek_at(ByteLen(2_usize)).0 == b'-' {
            self.pos.0 = self.pos.0.saturating_add(3_usize);
            Flag::Raised
        } else {
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            Flag::Lowered
        };
        let op_tok = if strip_tabs == Flag::Raised {
            Token::HeredocStripOp
        } else {
            Token::Shl
        };
        let op_end = self.pos_byte();
        self.emit_tok(op_tok, Field::None, op_start, op_end);
        let node = self.alloc_node(Node::HeredocRedirect, redir_start, op_end)?;
        self.set_op(
            node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        if fd_node != NONE_NODE {
            self.append_child(node, fd_node, Field::Descriptor)?;
        }
        self.skip_hspace();
        let delim = self.scan_heredoc_delim()?;
        let hstart = self.alloc_node(Node::HeredocStart, delim.start, delim.end)?;
        self.append_child(node, hstart, Field::None)?;
        self.set_end(node, delim.end)?;
        self.append_child(parent, node, field)?;
        self.set_end(parent, delim.end)?;
        self.heredocs.push(PendingHeredoc {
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
        &mut self,
        redir_start: BashBytePos,
        fd_node: NodeIdx,
        parent: NodeIdx,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let op_start = self.pos_byte();
        let (op_tok, op_len, is_close_fd) =
            if self.starts_with(TOK_REDIR_BOTH_APPEND) == Flag::Raised {
                if self.version == BashVersion::Bash3 {
                    let err_end = schemas::to_byte_pos(self.pos.0.saturating_add(3_usize));
                    return Err(Self::syntax_err_span(op_start, err_end));
                }
                (Token::RedirectBothAppend, 3_usize, Flag::Lowered)
            } else if self.starts_with(TOK_REDIR_IN_CLOSE) == Flag::Raised {
                (Token::RedirectInClose, 3_usize, Flag::Raised)
            } else if self.starts_with(TOK_REDIR_OUT_CLOSE) == Flag::Raised {
                (Token::RedirectOutClose, 3_usize, Flag::Raised)
            } else if self.starts_with(TOK_REDIR_BOTH) == Flag::Raised {
                (Token::RedirectBoth, 2_usize, Flag::Lowered)
            } else if self.starts_with(TOK_SHR) == Flag::Raised {
                (Token::Shr, 2_usize, Flag::Lowered)
            } else if self.starts_with(TOK_REDIR_CLOBBER) == Flag::Raised {
                (Token::RedirectClobber, 2_usize, Flag::Lowered)
            } else if self.starts_with(TOK_REDIR_IN_DUP) == Flag::Raised {
                (Token::RedirectInDup, 2_usize, Flag::Lowered)
            } else if self.starts_with(TOK_REDIR_OUT_DUP) == Flag::Raised {
                (Token::RedirectOutDup, 2_usize, Flag::Lowered)
            } else if self.starts_with(TOK_REDIR_RW) == Flag::Raised {
                (Token::PunctLex, 2_usize, Flag::Lowered)
            } else if self.peek().0 == b'>' {
                (Token::Gt, 1_usize, Flag::Lowered)
            } else if self.peek().0 == b'<' {
                (Token::Lt, 1_usize, Flag::Lowered)
            } else {
                return Err(self.syntax_err_here());
            };
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_end = self.pos_byte();
        self.emit_tok(op_tok, Field::None, op_start, op_end);
        let node = self.alloc_node(Node::FileRedirect, redir_start, op_end)?;
        self.set_op(
            node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        if fd_node != NONE_NODE {
            self.append_child(node, fd_node, Field::Descriptor)?;
        }
        self.append_child(parent, node, field)?;
        self.set_end(parent, op_end)?;
        if is_close_fd == Flag::Raised {
            return Ok(());
        }
        self.skip_hspace();
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::FinishRedirectDest {
                redir_node: node,
                field: Field::Destination,
            }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::Normal,
        }));
        Ok(())
    }

    /// Scan a here-document delimiter word (`'EOF'`, `"EOF"`, `\EOF`, `EOF`) in a single flat loop.
    fn scan_heredoc_delim(&mut self) -> Result<HeredocDelim, ParseFailure> {
        let start = self.pos_byte();
        let mut quoted = Flag::Lowered;
        let mut mode = DelimScanMode::Unquoted;
        while self.pos.0 < self.bytes.0.len() {
            let byte = self.peek().0;
            match mode {
                DelimScanMode::Single => {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    if byte == b'\'' {
                        mode = DelimScanMode::Unquoted;
                    }
                }
                DelimScanMode::Double => {
                    if byte == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    } else {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        if byte == b'"' {
                            mode = DelimScanMode::Unquoted;
                        }
                    }
                }
                DelimScanMode::Unquoted => {
                    if matches!(
                        byte,
                        b' ' | b'\t'
                            | b'\n'
                            | b'\r'
                            | b';'
                            | b'&'
                            | b'|'
                            | b'('
                            | b')'
                            | b'<'
                            | b'>'
                    ) {
                        break;
                    }
                    if byte == b'\'' {
                        quoted = Flag::Raised;
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = DelimScanMode::Single;
                    } else if byte == b'"' {
                        quoted = Flag::Raised;
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = DelimScanMode::Double;
                    } else if byte == b'\\' {
                        quoted = Flag::Raised;
                        self.pos.0 = self.pos.0.saturating_add(2_usize).min(self.bytes.0.len());
                    } else {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    }
                }
            }
        }
        if mode != DelimScanMode::Unquoted {
            return Err(self.syntax_err_here());
        }
        let end = self.pos_byte();
        if end == start {
            return Err(self.syntax_err_here());
        }
        Ok(HeredocDelim { start, end, quoted })
    }

    /// Scan lines starting at `self.pos` in a single flat loop to locate the closing delimiter of `heredoc`.
    fn locate_heredoc_bounds(
        &mut self,
        heredoc: PendingHeredoc,
    ) -> Result<HeredocScan, ParseFailure> {
        let delim_s = SourcePos(schemas::u32_to_usize(heredoc.delim_start.0));
        let delim_e = SourcePos(schemas::u32_to_usize(heredoc.delim_end.0));
        let target = string_decode::unquote_heredoc_delim(self.source_slice(delim_s, delim_e)?);
        let target_bytes = target.0.as_bytes();
        let body_start = self.pos_byte();
        let mut scan = self.pos.0;
        let mut found_end = Flag::Lowered;
        let mut end_delim_start = body_start;
        let mut end_delim_end = body_start;
        let mut phase = if heredoc.strip_tabs == Flag::Raised {
            LineScanPhase::StripTabs
        } else {
            LineScanPhase::FindEol {
                check: SourcePos(scan),
            }
        };

        while scan < self.bytes.0.len() {
            match phase {
                LineScanPhase::StripTabs => {
                    if self.bytes.0.get(scan) == Some(&b'\t') {
                        scan = scan.saturating_add(1_usize);
                    } else {
                        phase = LineScanPhase::FindEol {
                            check: SourcePos(scan),
                        };
                    }
                }
                LineScanPhase::FindEol { check } => {
                    if self.bytes.0.get(scan) != Some(&b'\n') {
                        scan = scan.saturating_add(1_usize);
                        if scan < self.bytes.0.len() {
                            continue;
                        }
                    }
                    let line_end = scan;
                    let trimmed_end = if line_end > check.0
                        && self.bytes.0.get(line_end.saturating_sub(1_usize)) == Some(&b'\r')
                    {
                        line_end.saturating_sub(1_usize)
                    } else {
                        line_end
                    };
                    let next_pos = if self.bytes.0.get(line_end) == Some(&b'\n') {
                        line_end.saturating_add(1_usize)
                    } else {
                        line_end
                    };
                    let line_slice = self.byte_slice(check, SourcePos(trimmed_end))?;
                    if line_slice.0 == target_bytes {
                        end_delim_start = schemas::to_byte_pos(check.0);
                        end_delim_end = schemas::to_byte_pos(trimmed_end);
                        scan = next_pos;
                        found_end = Flag::Raised;
                        break;
                    }
                    scan = next_pos;
                    phase = if heredoc.strip_tabs == Flag::Raised {
                        LineScanPhase::StripTabs
                    } else {
                        LineScanPhase::FindEol {
                            check: SourcePos(scan),
                        }
                    };
                }
            }
        }

        let body_end = if found_end == Flag::Raised {
            end_delim_start
        } else {
            schemas::to_byte_pos(scan)
        };
        Ok(HeredocScan {
            body_start,
            body_end,
            end_delim_start,
            end_delim_end,
            found_end,
            resume_pos: SourcePos(scan),
        })
    }

    /// Flush one pending here-document at `next` and schedule continuation via `FlushHeredocsFrom`.
    pub(super) fn step_flush_heredocs(&mut self, next: SliceIdx) -> Result<(), ParseFailure> {
        let Some(&heredoc) = self.heredocs.get(next.0) else {
            self.heredocs.truncate(self.heredoc_floor.0);
            return Ok(());
        };
        let next_after = SliceIdx(next.0.saturating_add(1_usize));
        let bounds = self.locate_heredoc_bounds(heredoc)?;
        let body_node = self.alloc_node(Node::HeredocBody, bounds.body_start, bounds.body_end)?;
        self.append_child(heredoc.redir_node, body_node, Field::None)?;
        if heredoc.quoted == Flag::Raised || bounds.body_start == bounds.body_end {
            if bounds.body_end > bounds.body_start {
                let content =
                    self.alloc_node(Node::HeredocContent, bounds.body_start, bounds.body_end)?;
                self.append_child(body_node, content, Field::None)?;
            }
            if bounds.found_end == Flag::Raised {
                let hend = self.alloc_node(
                    Node::HeredocEnd,
                    bounds.end_delim_start,
                    bounds.end_delim_end,
                )?;
                self.append_child(heredoc.redir_node, hend, Field::None)?;
                self.set_end(heredoc.redir_node, bounds.end_delim_end)?;
            } else {
                self.set_end(heredoc.redir_node, bounds.body_end)?;
            }
            self.pos = bounds.resume_pos;
            if next_after.0 < self.heredocs.len() {
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::FlushHeredocsFrom {
                        next: next_after,
                    }));
            } else {
                self.heredocs.truncate(self.heredoc_floor.0);
            }
            return Ok(());
        }
        let body_start_usize = schemas::u32_to_usize(bounds.body_start.0);
        let body_end_usize = schemas::u32_to_usize(bounds.body_end.0);
        let saved_bytes_len = SourcePos(self.bytes.0.len());
        let saved_heredoc_floor = self.heredoc_floor;
        let Some(bounded_bytes) = self.source.0.as_bytes().get(..body_end_usize) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        self.bytes = BashBytes(bounded_bytes);
        self.pos = SourcePos(body_start_usize);
        self.heredoc_floor = SliceIdx(self.heredocs.len());
        self.frames
            .push(ParseFrame::Word(WordFrame::FinishHeredocBody(
                HeredocFinishState {
                    redir_node: heredoc.redir_node,
                    end_delim_start: bounds.end_delim_start,
                    end_delim_end: bounds.end_delim_end,
                    found_end: bounds.found_end,
                    resume_pos: bounds.resume_pos,
                    saved_bytes_len,
                    saved_heredoc_floor,
                    next_heredoc: next_after,
                },
            )));
        self.frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
                body_node,
                body_end: SourcePos(body_end_usize),
            }));
        Ok(())
    }

    /// Step an unquoted here-document body, emitting `HeredocContent` chunks and expansion children.
    pub(super) fn step_heredoc_body_loop(
        &mut self,
        body_node: NodeIdx,
        body_end: SourcePos,
    ) -> Result<(), ParseFailure> {
        if self.pos >= body_end {
            return Ok(());
        }
        if self.peek().0 == b'$'
            && parser_core::starts_double_string_interp(self.peek_at(ByteLen(1_usize)))
                == Flag::Raised
        {
            self.frames
                .push(ParseFrame::Word(WordFrame::HeredocBodyAfterInterp {
                    body_node,
                    body_end,
                }));
            return self.start_dollar_construct();
        }
        if self.peek().0 == b'`' {
            self.frames
                .push(ParseFrame::Word(WordFrame::HeredocBodyAfterInterp {
                    body_node,
                    body_end,
                }));
            return self.start_backtick();
        }
        let chunk_s = self.pos_byte();
        while self.pos < body_end {
            let byte = self.peek().0;
            if byte == b'`' {
                break;
            }
            if byte == b'$' {
                if parser_core::starts_double_string_interp(self.peek_at(ByteLen(1_usize)))
                    == Flag::Raised
                {
                    break;
                }
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                continue;
            }
            if byte == b'\\' {
                let next = self.peek_at(ByteLen(1_usize)).0;
                if self.pos.0.saturating_add(1_usize) < body_end.0
                    && matches!(next, b'$' | b'`' | b'\\' | b'\n')
                {
                    self.pos.0 = self.pos.0.saturating_add(2_usize);
                } else {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                continue;
            }
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let chunk_e = self.pos_byte();
        if chunk_e > chunk_s {
            let content = self.alloc_node(Node::HeredocContent, chunk_s, chunk_e)?;
            self.append_child(body_node, content, Field::None)?;
            self.set_end(body_node, chunk_e)?;
        }
        self.frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
                body_node,
                body_end,
            }));
        Ok(())
    }

    /// Attach a completed interpolation inside an unquoted here-document and resume scanning.
    pub(super) fn step_heredoc_body_after_interp(
        &mut self,
        body_node: NodeIdx,
        body_end: SourcePos,
    ) -> Result<(), ParseFailure> {
        let interp = self.pop_value()?;
        let i_end = self.node_end(interp)?;
        self.append_child(body_node, interp, Field::None)?;
        self.set_end(body_node, i_end)?;
        self.frames
            .push(ParseFrame::Word(WordFrame::HeredocBodyLoop {
                body_node,
                body_end,
            }));
        Ok(())
    }

    /// Restore outer parser bounds, attach `HeredocEnd`, and resume flushing remaining heredocs.
    pub(super) fn step_finish_heredoc_body(
        &mut self,
        state: HeredocFinishState,
    ) -> Result<(), ParseFailure> {
        let Some(restored) = self.source.0.as_bytes().get(..state.saved_bytes_len.0) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        self.bytes = BashBytes(restored);
        self.heredoc_floor = state.saved_heredoc_floor;
        if state.found_end == Flag::Raised {
            let hend =
                self.alloc_node(Node::HeredocEnd, state.end_delim_start, state.end_delim_end)?;
            self.append_child(state.redir_node, hend, Field::None)?;
            self.set_end(state.redir_node, state.end_delim_end)?;
        } else {
            self.set_end(state.redir_node, schemas::to_byte_pos(state.resume_pos.0))?;
        }
        self.pos = state.resume_pos;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::FlushHeredocsFrom {
                next: state.next_heredoc,
            }));
        Ok(())
    }
}
