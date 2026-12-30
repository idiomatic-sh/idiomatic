//! Iterative parsing of Bash statement lists, `&&`/`||` lists, pipelines, and command dispatch.

use super::super::constants::{
    KW_DO, KW_DONE, KW_ELIF, KW_ELSE, KW_ESAC, KW_FI, KW_THEN, NONE_NODE, TOK_AND_AND,
    TOK_DOUBLE_SEMI, TOK_DOUBLE_SEMI_AMP, TOK_OR_OR, TOK_PIPE_AMP, TOK_SEMI_AMP,
};
use super::super::schemas;
use super::super::types::{BashBytePos, ByteLen, ItemCount, NodeIdx, OpToken, ParseFailure};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    CmdFrame, ParseFrame, SimpleCmdKind, SimpleCmdState, StmtListReq, StmtStop,
};
use super::parser_simple::DeclMatch;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

/// Active mode for single-loop statement terminator consumption.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TermSkipMode {
    /// Skipping horizontal whitespace, line continuations, `;`, `&`, and newlines.
    Normal,
    /// Scanning a `# ...` comment until `\n` or `\r`.
    Comment {
        /// Inclusive byte start of the `#` comment.
        start: BashBytePos,
    },
}

impl BashParser<'_, '_> {
    /// Dispatch statement, list, pipeline, simple-command, assignment, array, and redirection frames.
    pub(super) fn step_cmd(&mut self, frame: CmdFrame) -> Result<(), ParseFailure> {
        match frame {
            CmdFrame::StmtList {
                parent,
                stop,
                field,
                req,
                count,
            } => self.step_stmt_list(parent, stop, field, req, count),
            CmdFrame::StmtListAfter {
                parent,
                stop,
                field,
                count,
            } => self.step_stmt_list_after(parent, stop, field, count),
            CmdFrame::ParseList { stop } => {
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::ListTail { stop }));
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
                Ok(())
            }
            CmdFrame::ListTail { stop } => self.step_list_tail(stop),
            CmdFrame::ListJoin {
                lhs,
                op_tok,
                op_start,
                op_end,
                stop,
            } => self.step_list_join(lhs, op_tok, op_start, op_end, stop),
            CmdFrame::ParsePipeline { stop } => {
                self.step_parse_pipeline(stop);
                Ok(())
            }
            CmdFrame::PipelineTail { pipe_node, stop } => self.step_pipeline_tail(pipe_node, stop),
            CmdFrame::ParseCommand { stop } => self.step_parse_command(stop),
            CmdFrame::FinishNegated {
                bang_start,
                bang_end,
            } => {
                let inner = self.pop_value()?;
                let end = self.node_end(inner)?;
                let neg = self.alloc_node(Node::NegatedCommand, bang_start, end.max(bang_end))?;
                self.append_child(neg, inner, Field::None)?;
                self.values.push(neg);
                Ok(())
            }
            CmdFrame::MaybeTrailingRedirects { stop } => self.step_maybe_trailing_redirects(stop),
            CmdFrame::TrailingRedirectsLoop { redir_stmt, stop } => {
                self.step_trailing_redirects_loop(redir_stmt, stop)
            }
            CmdFrame::SimpleCmdLoop(state) => self.step_simple_cmd_loop(state),
            CmdFrame::SimpleCmdAfterArg(state) => self.step_simple_cmd_after_arg(state),
            CmdFrame::FinishAssign { assign_node } => {
                let val = self.pop_value()?;
                let v_end = self.node_end(val)?;
                self.append_child(assign_node, val, Field::Value)?;
                self.set_end(assign_node, v_end)?;
                Ok(())
            }
            CmdFrame::FinishSubscript { sub_node } => self.step_finish_subscript(sub_node),
            CmdFrame::FinishAssignSubscript {
                assign_node,
                sub_node,
                index_state,
            } => self.step_finish_assign_subscript(assign_node, sub_node, index_state),
            CmdFrame::SkipWsAndNewlines => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                }
                Ok(())
            }
            CmdFrame::FlushHeredocs => self.step_flush_heredocs(self.heredoc_floor),
            CmdFrame::FlushHeredocsFrom { next } => self.step_flush_heredocs(next),
            CmdFrame::ArrayLoop { arr_node } => self.step_array_loop(arr_node),
            CmdFrame::ArrayAfterElem { arr_node } => {
                let elem = self.pop_value()?;
                let e_end = self.node_end(elem)?;
                self.append_child(arr_node, elem, Field::None)?;
                self.set_end(arr_node, e_end)?;
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
                Ok(())
            }
            CmdFrame::FinishRedirectDest { redir_node, field } => {
                let dest = self.pop_value()?;
                let d_end = self.node_end(dest)?;
                self.append_child(redir_node, dest, field)?;
                self.set_end(redir_node, d_end)?;
                Ok(())
            }
        }
    }

    /// Attach a completed statement to `parent`, eat terminators, and resume `StmtList`.
    fn step_stmt_list_after(
        &mut self,
        parent: NodeIdx,
        stop: StmtStop,
        field: Field,
        count: ItemCount,
    ) -> Result<(), ParseFailure> {
        let stmt = self.pop_value()?;
        self.append_child(parent, stmt, field)?;
        let stmt_end = self.node_end(stmt)?;
        self.set_end(parent, stmt_end)?;
        let paused = self.eat_stmt_terminators(stop);
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent,
            stop,
            field,
            req: StmtListReq::AllowEmpty,
            count,
        }));
        if paused == Flag::Raised {
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        }
        Ok(())
    }

    /// Join completed RHS onto LHS with `&&` or `||` to form a left-associative `Node::List`.
    fn step_list_join(
        &mut self,
        lhs: NodeIdx,
        op_tok: Token,
        op_start: BashBytePos,
        op_end: BashBytePos,
        stop: StmtStop,
    ) -> Result<(), ParseFailure> {
        let rhs = self.pop_value()?;
        let l_start = self.node_start(lhs)?;
        let r_end = self.node_end(rhs)?;
        let list = self.alloc_node(Node::List, l_start, r_end)?;
        self.set_op(
            list,
            OpToken::Tok {
                kind: op_tok,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        self.append_child(list, lhs, Field::None)?;
        self.append_child(list, rhs, Field::None)?;
        self.values.push(list);
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ListTail { stop }));
        Ok(())
    }

    /// Start parsing a pipeline, wrapping the ENTIRE completed pipeline in `NegatedCommand` on `!`.
    fn step_parse_pipeline(&mut self, stop: StmtStop) {
        self.skip_hspace_and_comment();
        if self.peek().0 == b'!'
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::Bang, Field::None, start, end);
            self.frames.push(ParseFrame::Cmd(CmdFrame::FinishNegated {
                bang_start: start,
                bang_end: end,
            }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
            return;
        }
        self.frames.push(ParseFrame::Cmd(CmdFrame::PipelineTail {
            pipe_node: NONE_NODE,
            stop,
        }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
    }

    /// Optionally wrap a completed compound command in `Node::RedirectedStatement`.
    fn step_maybe_trailing_redirects(&mut self, stop: StmtStop) -> Result<(), ParseFailure> {
        let body = self.pop_value()?;
        self.skip_hspace();
        if self.is_redirect_start() == Flag::Raised {
            let b_start = self.node_start(body)?;
            let b_end = self.node_end(body)?;
            let rstmt = self.alloc_node(Node::RedirectedStatement, b_start, b_end)?;
            self.append_child(rstmt, body, Field::Body)?;
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::TrailingRedirectsLoop {
                    redir_stmt: rstmt,
                    stop,
                }));
        } else {
            self.values.push(body);
        }
        Ok(())
    }

    /// Loop attaching trailing redirections onto `redir_stmt`.
    fn step_trailing_redirects_loop(
        &mut self,
        redir_stmt: NodeIdx,
        stop: StmtStop,
    ) -> Result<(), ParseFailure> {
        self.skip_hspace();
        if self.is_redirect_start() == Flag::Raised {
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::TrailingRedirectsLoop {
                    redir_stmt,
                    stop,
                }));
            self.parse_redirect_into(redir_stmt, Field::Redirect)
        } else {
            self.values.push(redir_stmt);
            Ok(())
        }
    }

    /// Finish an array subscript `[idx]` after its index expression completes.
    fn step_finish_subscript(&mut self, sub_node: NodeIdx) -> Result<(), ParseFailure> {
        let idx = self.pop_value()?;
        self.append_child(sub_node, idx, Field::Index)?;
        self.skip_hspace();
        if self.peek().0 == b']' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::RBracket, Field::None, start, end);
            self.set_end(sub_node, end)?;
            self.values.push(sub_node);
            Ok(())
        } else {
            Err(self.syntax_err_here())
        }
    }

    /// Test whether the parser is currently positioned at the stop delimiter for `stop`.
    pub(super) fn at_stmt_stop(&self, stop: StmtStop) -> Flag {
        if self.at_eof() == Flag::Raised {
            return Flag::Raised;
        }
        let hit = match stop {
            StmtStop::Eof => false,
            StmtStop::RParen => self.peek().0 == b')',
            StmtStop::Backtick => self.peek().0 == b'`',
            StmtStop::RBrace => {
                self.peek().0 == b'}'
                    && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
            }
            StmtStop::Then => self.peek_keyword(KW_THEN) == Flag::Raised,
            StmtStop::ElifElseFi => {
                self.peek_keyword(KW_ELIF) == Flag::Raised
                    || self.peek_keyword(KW_ELSE) == Flag::Raised
                    || self.peek_keyword(KW_FI) == Flag::Raised
            }
            StmtStop::Fi => self.peek_keyword(KW_FI) == Flag::Raised,
            StmtStop::Do => self.peek_keyword(KW_DO) == Flag::Raised,
            StmtStop::Done => self.peek_keyword(KW_DONE) == Flag::Raised,
            StmtStop::CaseItemEnd => {
                self.starts_with(TOK_DOUBLE_SEMI_AMP) == Flag::Raised
                    || self.starts_with(TOK_DOUBLE_SEMI) == Flag::Raised
                    || self.starts_with(TOK_SEMI_AMP) == Flag::Raised
                    || self.peek_keyword(KW_ESAC) == Flag::Raised
            }
        };
        if hit { Flag::Raised } else { Flag::Lowered }
    }

    /// Consume statement terminators (`;`, `&`, `\n`) in a single flat loop, pausing on heredocs.
    fn eat_stmt_terminators(&mut self, stop: StmtStop) -> Flag {
        let mut paused = Flag::Lowered;
        let mut mode = TermSkipMode::Normal;
        loop {
            match mode {
                TermSkipMode::Comment { start } => {
                    if self.pos.0 < self.bytes.0.len() && !matches!(self.peek().0, b'\n' | b'\r') {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else {
                        let end = self.pos_byte();
                        self.record_comment_span(start, end);
                        mode = TermSkipMode::Normal;
                    }
                }
                TermSkipMode::Normal => match self.peek().0 {
                    b' ' | b'\t' | b'\r' | b'\x0c' | b'\x0b' => {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    }
                    b'\\' if self.peek_at(ByteLen(1_usize)).0 == b'\n' => {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    }
                    b'\\'
                        if self.peek_at(ByteLen(1_usize)).0 == b'\r'
                            && self.peek_at(ByteLen(2_usize)).0 == b'\n' =>
                    {
                        self.pos.0 = self.pos.0.saturating_add(3_usize);
                    }
                    b'#' => {
                        mode = TermSkipMode::Comment {
                            start: self.pos_byte(),
                        };
                    }
                    b'\n' => {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        if self.has_pending_heredocs() == Flag::Raised {
                            paused = Flag::Raised;
                            break;
                        }
                    }
                    b';' => {
                        if self.starts_with(TOK_DOUBLE_SEMI) == Flag::Raised
                            || self.starts_with(TOK_SEMI_AMP) == Flag::Raised
                        {
                            break;
                        }
                        let start = self.pos_byte();
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        self.emit_tok(Token::Semi, Field::None, start, self.pos_byte());
                    }
                    b'&' if self.peek_at(ByteLen(1_usize)).0 != b'&'
                        && self.peek_at(ByteLen(1_usize)).0 != b'>' =>
                    {
                        let start = self.pos_byte();
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        self.emit_tok(Token::Amp, Field::None, start, self.pos_byte());
                    }
                    _ => break,
                },
            }
        }
        match stop {
            StmtStop::Eof
            | StmtStop::RParen
            | StmtStop::Backtick
            | StmtStop::RBrace
            | StmtStop::Then
            | StmtStop::ElifElseFi
            | StmtStop::Fi
            | StmtStop::Do
            | StmtStop::Done
            | StmtStop::CaseItemEnd => {}
        }
        paused
    }

    /// Step a `StmtList` frame.
    fn step_stmt_list(
        &mut self,
        parent: NodeIdx,
        stop: StmtStop,
        field: Field,
        req: StmtListReq,
        count: ItemCount,
    ) -> Result<(), ParseFailure> {
        if self.eat_stmt_terminators(stop) == Flag::Raised {
            self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
                parent,
                stop,
                field,
                req,
                count,
            }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.at_stmt_stop(stop) == Flag::Raised {
            if req == StmtListReq::NonEmpty && count.0 == 0_u32 {
                return Err(self.syntax_err_here());
            }
            return Ok(());
        }
        if stop == StmtStop::Eof
            && (self.peek().0 == b')'
                || self.starts_with(TOK_DOUBLE_SEMI) == Flag::Raised
                || self.peek_keyword(KW_FI) == Flag::Raised
                || self.peek_keyword(KW_DONE) == Flag::Raised
                || self.peek_keyword(KW_ESAC) == Flag::Raised
                || self.peek_keyword(KW_THEN) == Flag::Raised
                || self.peek_keyword(KW_ELIF) == Flag::Raised
                || self.peek_keyword(KW_ELSE) == Flag::Raised)
        {
            return Err(self.syntax_err_here());
        }
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtListAfter {
            parent,
            stop,
            field,
            count: ItemCount(count.0.saturating_add(1_u32)),
        }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParseList { stop }));
        Ok(())
    }

    /// Step `ListTail`: check for `&&` or `||` joining another pipeline.
    fn step_list_tail(&mut self, stop: StmtStop) -> Result<(), ParseFailure> {
        let lhs = self.pop_value()?;
        self.skip_hspace();
        let (op_tok, op_len) = if self.starts_with(TOK_AND_AND) == Flag::Raised {
            (Token::AndAnd, 2_usize)
        } else if self.starts_with(TOK_OR_OR) == Flag::Raised {
            (Token::OrOr, 2_usize)
        } else {
            self.values.push(lhs);
            return Ok(());
        };
        let op_start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_end = self.pos_byte();
        self.emit_tok(op_tok, Field::None, op_start, op_end);
        self.frames.push(ParseFrame::Cmd(CmdFrame::ListJoin {
            lhs,
            op_tok,
            op_start,
            op_end,
            stop,
        }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        Ok(())
    }

    /// Step `PipelineTail`: check for `|` or `|&` extending a pipeline.
    fn step_pipeline_tail(
        &mut self,
        pipe_node: NodeIdx,
        stop: StmtStop,
    ) -> Result<(), ParseFailure> {
        let cmd = self.pop_value()?;
        let active_pipe = if pipe_node == NONE_NODE {
            NONE_NODE
        } else {
            self.append_child(pipe_node, cmd, Field::None)?;
            let c_end = self.node_end(cmd)?;
            self.set_end(pipe_node, c_end)?;
            pipe_node
        };
        self.skip_hspace();
        let (op_tok, op_len) = if self.starts_with(TOK_PIPE_AMP) == Flag::Raised {
            if self.version == BashVersion::Bash3 {
                let err_s = self.pos_byte();
                let err_e = schemas::to_byte_pos(self.pos.0.saturating_add(2_usize));
                return Err(Self::syntax_err_span(err_s, err_e));
            }
            (Token::PipeAmp, 2_usize)
        } else if self.peek().0 == b'|' && self.peek_at(ByteLen(1_usize)).0 != b'|' {
            (Token::Pipe, 1_usize)
        } else {
            self.values.push(if active_pipe == NONE_NODE {
                cmd
            } else {
                active_pipe
            });
            return Ok(());
        };
        let op_start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_end = self.pos_byte();
        self.emit_tok(op_tok, Field::None, op_start, op_end);
        let next_pipe = if active_pipe == NONE_NODE {
            let c_start = self.node_start(cmd)?;
            let pipe = self.alloc_node(Node::Pipeline, c_start, op_end)?;
            self.set_op(
                pipe,
                OpToken::Tok {
                    kind: op_tok,
                    field: Field::None,
                    start: op_start,
                    end: op_end,
                },
            )?;
            self.append_child(pipe, cmd, Field::None)?;
            pipe
        } else {
            active_pipe
        };
        self.frames.push(ParseFrame::Cmd(CmdFrame::PipelineTail {
            pipe_node: next_pipe,
            stop,
        }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        Ok(())
    }

    /// Dispatch the start of a command, compound command, declaration, unset, test, or function.
    fn step_parse_command(&mut self, stop: StmtStop) -> Result<(), ParseFailure> {
        self.skip_hspace_and_comment();
        if self.peek().0 == b'!'
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            return Err(self.syntax_err_here());
        }
        if self.try_start_compound(stop)? == Flag::Raised {
            return Ok(());
        }
        if let DeclMatch::Matched(kw_len, kw_tok) = self.match_decl_keyword() {
            return self.start_keyword_cmd(kw_len, kw_tok, SimpleCmdKind::Declaration, stop);
        }
        if let DeclMatch::Matched(kw_len, kw_tok) = self.match_unset_keyword() {
            return self.start_keyword_cmd(kw_len, kw_tok, SimpleCmdKind::Unset, stop);
        }
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(SimpleCmdState {
                cmd_node: NONE_NODE,
                redir_stmt: NONE_NODE,
                kind: SimpleCmdKind::Simple,
                saw_name: Flag::Lowered,
                assign_count: ItemCount(0_u32),
                first_assign: NONE_NODE,
                stop,
            })));
        Ok(())
    }
}
