//! Iterative parsing of Bash words, concatenations, strings, `$` constructs, and substitutions.

use super::super::constants::{NONE_NODE, TOK_DOUBLE_RPAREN};
use super::super::types::{ByteLen, ItemCount, NodeIdx, OpToken, ParseFailure, PrecLevel};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithExpStyle, ArithFrame, ArithStop, CmdFrame, CmdSubstStyle, ParseFrame, StmtListReq,
    StmtStop, WordContext, WordFrame,
};
use super::parser_word_atoms::BraceMatch;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Kind of `$name` vs `$?`/`$1` simple variable expansion.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SimpleVarKind {
    /// Named identifier (`$foo`).
    Named,
    /// Single-byte special/positional variable (`$?`, `$@`, `$1`).
    Special,
}

impl BashParser<'_, '_> {
    /// Dispatch all word, string, parameter expansion, command/process substitution, heredoc, and arith-exp frames.
    pub(super) fn step_word(&mut self, frame: WordFrame) -> Result<(), ParseFailure> {
        match frame {
            WordFrame::ParseWord { context } => {
                self.frames.push(ParseFrame::Word(WordFrame::WordLoop {
                    first_part: NONE_NODE,
                    concat_node: NONE_NODE,
                    context,
                }));
                self.parse_one_word_part(context)
            }
            WordFrame::WordLoop {
                first_part,
                concat_node,
                context,
            } => self.step_word_loop(first_part, concat_node, context),
            WordFrame::DoubleStringLoop { str_node } => self.step_double_string(str_node),
            WordFrame::DoubleStringAfterInterp { str_node } => {
                let interp = self.pop_value()?;
                let i_end = self.node_end(interp)?;
                self.append_child(str_node, interp, Field::None)?;
                self.set_end(str_node, i_end)?;
                self.frames
                    .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
                Ok(())
            }
            WordFrame::FinishWrappedChild { outer_node } => {
                let inner = self.pop_value()?;
                let i_end = self.node_end(inner)?;
                self.append_child(outer_node, inner, Field::None)?;
                self.set_end(outer_node, i_end)?;
                self.values.push(outer_node);
                Ok(())
            }
            WordFrame::FinishCmdSubst { subst_node, style } => {
                self.step_finish_cmd_subst(subst_node, style)
            }
            WordFrame::FinishProcSubst { proc_node } => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Word(WordFrame::FinishProcSubst { proc_node }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                if self.peek().0 != b')' {
                    return Err(self.syntax_err_here());
                }
                let start = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let end = self.pos_byte();
                self.emit_tok(Token::RParen, Field::None, start, end);
                self.set_end(proc_node, end)?;
                self.values.push(proc_node);
                Ok(())
            }
            WordFrame::ExpandLoop { exp_node, phase } => self.step_expand_loop(exp_node, phase),
            WordFrame::ArithExpLoop { exp_node, style } => {
                self.step_arith_exp_loop(exp_node, style)
            }
            WordFrame::HeredocBodyLoop {
                body_node,
                body_end,
            } => self.step_heredoc_body_loop(body_node, body_end),
            WordFrame::HeredocBodyAfterInterp {
                body_node,
                body_end,
            } => self.step_heredoc_body_after_interp(body_node, body_end),
            WordFrame::FinishHeredocBody(state) => self.step_finish_heredoc_body(state),
        }
    }

    /// Continue collecting adjacent word parts into a single part or `Node::Concatenation`.
    fn step_word_loop(
        &mut self,
        first_part: NodeIdx,
        concat_node: NodeIdx,
        context: WordContext,
    ) -> Result<(), ParseFailure> {
        let part = self.pop_value()?;
        let (next_first, next_concat) = if first_part == NONE_NODE {
            (part, NONE_NODE)
        } else if concat_node == NONE_NODE {
            let f_start = self.node_start(first_part)?;
            let p_end = self.node_end(part)?;
            let concat = self.alloc_node(Node::Concatenation, f_start, p_end)?;
            self.append_child(concat, first_part, Field::None)?;
            self.append_child(concat, part, Field::None)?;
            (first_part, concat)
        } else {
            let p_end = self.node_end(part)?;
            self.append_child(concat_node, part, Field::None)?;
            self.set_end(concat_node, p_end)?;
            (first_part, concat_node)
        };
        if self.at_word_end(context) == Flag::Raised {
            self.values.push(if next_concat == NONE_NODE {
                next_first
            } else {
                next_concat
            });
            return Ok(());
        }
        self.frames.push(ParseFrame::Word(WordFrame::WordLoop {
            first_part: next_first,
            concat_node: next_concat,
            context,
        }));
        self.parse_one_word_part(context)
    }

    /// Finish a `CommandSubstitution` expecting closing `)` or `` ` ``.
    fn step_finish_cmd_subst(
        &mut self,
        subst_node: NodeIdx,
        style: CmdSubstStyle,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
                    subst_node,
                    style,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        match style {
            CmdSubstStyle::DollarParen => {
                if self.peek().0 != b')' {
                    return Err(self.syntax_err_here());
                }
                let start = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let end = self.pos_byte();
                self.emit_tok(Token::RParen, Field::None, start, end);
                self.set_end(subst_node, end)?;
            }
            CmdSubstStyle::Backtick | CmdSubstStyle::DollarBacktick => {
                if self.peek().0 != b'`' {
                    return Err(self.syntax_err_here());
                }
                self.backtick_depth.0 = self.backtick_depth.0.saturating_sub(1_u32);
                let start = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let end = self.pos_byte();
                self.emit_tok(Token::Backtick, Field::None, start, end);
                self.set_end(subst_node, end)?;
            }
        }
        self.values.push(subst_node);
        Ok(())
    }

    /// Parse one contiguous part of a Bash word.
    fn parse_one_word_part(&mut self, context: WordContext) -> Result<(), ParseFailure> {
        let byte = self.peek().0;
        if byte == b'\'' {
            let node = self.scan_raw_string()?;
            self.values.push(node);
            return Ok(());
        }
        if byte == b'"' {
            return self.start_double_string();
        }
        if byte == b'$' {
            return self.start_dollar_construct();
        }
        if byte == b'`' {
            return self.start_backtick();
        }
        if context != WordContext::SubscriptKey
            && (byte == b'<' || byte == b'>')
            && self.peek_at(ByteLen(1_usize)).0 == b'('
        {
            let start = self.pos_byte();
            let op_tok = if byte == b'<' {
                Token::ProcSubIn
            } else {
                Token::ProcSubOut
            };
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let end = self.pos_byte();
            self.emit_tok(op_tok, Field::None, start, end);
            let pnode = self.alloc_node(Node::ProcessSubstitution, start, end)?;
            self.frames
                .push(ParseFrame::Word(WordFrame::FinishProcSubst {
                    proc_node: pnode,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
                parent: pnode,
                stop: StmtStop::RParen,
                field: Field::None,
                req: StmtListReq::AllowEmpty,
                count: ItemCount(0_u32),
            }));
            return Ok(());
        }
        if context != WordContext::SubscriptKey
            && byte == b'{'
            && let BraceMatch::Matched(bnode) = self.try_scan_brace_range()?
        {
            self.values.push(bnode);
            return Ok(());
        }
        if context != WordContext::SubscriptKey
            && matches!(byte, b'@' | b'!' | b'?' | b'+' | b'*')
            && self.peek_at(ByteLen(1_usize)).0 == b'('
        {
            let extglob = self.scan_extglob()?;
            self.values.push(extglob);
            return Ok(());
        }
        let node = self.scan_plain_word_chunk(context)?;
        self.values.push(node);
        Ok(())
    }

    /// Start a double-quoted `"..."` `Node::String`.
    pub(super) fn start_double_string(&mut self) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::DoubleQuote, Field::None, start, end);
        let str_node = self.alloc_node(Node::String, start, end)?;
        self.frames
            .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
        Ok(())
    }

    /// Step a double-quoted `"..."` string iteratively, scanning `StringContent` and interpolations.
    fn step_double_string(&mut self, str_node: NodeIdx) -> Result<(), ParseFailure> {
        if self.at_eof() == Flag::Raised {
            return Err(self.syntax_err_here());
        }
        if self.peek().0 == b'"' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::DoubleQuote, Field::None, start, end);
            self.set_end(str_node, end)?;
            self.values.push(str_node);
            return Ok(());
        }
        if self.peek().0 == b'$'
            && parser_core::starts_double_string_interp(self.peek_at(ByteLen(1_usize)))
                == Flag::Raised
        {
            self.frames
                .push(ParseFrame::Word(WordFrame::DoubleStringAfterInterp {
                    str_node,
                }));
            return self.start_dollar_construct();
        }
        if self.peek().0 == b'`' {
            self.frames
                .push(ParseFrame::Word(WordFrame::DoubleStringAfterInterp {
                    str_node,
                }));
            return self.start_backtick();
        }
        let chunk_s = self.pos_byte();
        while self.pos.0 < self.bytes.0.len() {
            let byte = self.peek().0;
            if byte == b'"' || byte == b'`' {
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
                if self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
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
            let content = self.alloc_node(Node::StringContent, chunk_s, chunk_e)?;
            self.append_child(str_node, content, Field::None)?;
            self.set_end(str_node, chunk_e)?;
        }
        self.frames
            .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
        Ok(())
    }

    /// Dispatch `$...` constructs (`$'...'`, `$"..."`, `$((...))`, `$[...]`, `$(...)`, `${...}`, `` $`...` ``, `$var`).
    pub(super) fn start_dollar_construct(&mut self) -> Result<(), ParseFailure> {
        let next = self.peek_at(ByteLen(1_usize));
        if next.0 == b'\'' {
            let node = self.scan_ansi_c_string()?;
            self.values.push(node);
            return Ok(());
        }
        if next.0 == b'"' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::Dollar, Field::None, start, end);
            let trans = self.alloc_node(Node::TranslatedString, start, end)?;
            self.frames
                .push(ParseFrame::Word(WordFrame::FinishWrappedChild {
                    outer_node: trans,
                }));
            return self.start_double_string();
        }
        if next.0 == b'(' && self.peek_at(ByteLen(2_usize)).0 == b'(' {
            return self.start_arith_expansion(ArithExpStyle::DoubleParen);
        }
        if next.0 == b'[' {
            return self.start_arith_expansion(ArithExpStyle::LegacyBracket);
        }
        if next.0 == b'(' {
            return self.start_dollar_cmd_subst(CmdSubstStyle::DollarParen);
        }
        if next.0 == b'`' {
            return self.start_dollar_cmd_subst(CmdSubstStyle::DollarBacktick);
        }
        if next.0 == b'{' {
            return self.start_param_expansion();
        }
        if parser_core::is_ident_start(next) == Flag::Raised {
            return self.scan_simple_var_expansion(SimpleVarKind::Named);
        }
        if parser_core::is_special_var(next) == Flag::Raised {
            return self.scan_simple_var_expansion(SimpleVarKind::Special);
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        let word = self.alloc_node(Node::Word, start, end)?;
        self.values.push(word);
        Ok(())
    }

    /// Start `$(( ... ))` or `$[ ... ]` arithmetic expansion.
    fn start_arith_expansion(&mut self, style: ArithExpStyle) -> Result<(), ParseFailure> {
        let (len, tok, stop) = match style {
            ArithExpStyle::LegacyBracket => (2_usize, Token::DollarLBracket, ArithStop::RBracket),
            ArithExpStyle::DoubleParen => {
                (3_usize, Token::DollarDoubleLParen, ArithStop::DoubleRParen)
            }
        };
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(len);
        let end = self.pos_byte();
        self.emit_tok(tok, Field::None, start, end);
        let exp = self.alloc_node(Node::ArithmeticExpansion, start, end)?;
        self.set_op(
            exp,
            OpToken::Tok {
                kind: tok,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames.push(ParseFrame::Word(WordFrame::ArithExpLoop {
            exp_node: exp,
            style,
        }));
        let paused = self.skip_ws_and_newlines_or_pause();
        let is_empty = paused == Flag::Lowered
            && match style {
                ArithExpStyle::LegacyBracket => self.peek().0 == b']',
                ArithExpStyle::DoubleParen => self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Raised,
            };
        if !is_empty {
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop,
                min_prec: PrecLevel(1_u8),
            }));
            if paused == Flag::Raised {
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
                self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            }
        }
        Ok(())
    }

    /// Start `$( ... )` or `` $` ... ` `` command substitution.
    fn start_dollar_cmd_subst(&mut self, style: CmdSubstStyle) -> Result<(), ParseFailure> {
        let (tok, stop) = match style {
            CmdSubstStyle::DollarParen => (Token::DollarLParen, StmtStop::RParen),
            CmdSubstStyle::DollarBacktick | CmdSubstStyle::Backtick => {
                self.backtick_depth.0 = self.backtick_depth.0.saturating_add(1_u32);
                (Token::DollarBacktick, StmtStop::Backtick)
            }
        };
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(tok, Field::None, start, end);
        let subst = self.alloc_node(Node::CommandSubstitution, start, end)?;
        self.set_op(
            subst,
            OpToken::Tok {
                kind: tok,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
                subst_node: subst,
                style,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: subst,
            stop,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }

    /// Scan `$name` or `$?`/`$1`/`$@` into `Node::SimpleExpansion`.
    fn scan_simple_var_expansion(&mut self, kind: SimpleVarKind) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let d_end = self.pos_byte();
        self.emit_tok(Token::Dollar, Field::None, start, d_end);
        let v_start = d_end;
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let child_kind = match kind {
            SimpleVarKind::Special => Node::SpecialVariableName,
            SimpleVarKind::Named => {
                while self.pos.0 < self.bytes.0.len()
                    && parser_core::is_ident_cont(self.peek()) == Flag::Raised
                {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                Node::VariableName
            }
        };
        let v_end = self.pos_byte();
        let child = self.alloc_node(child_kind, v_start, v_end)?;
        let exp = self.alloc_node(Node::SimpleExpansion, start, v_end)?;
        self.append_child(exp, child, Field::None)?;
        self.values.push(exp);
        Ok(())
    }

    /// Start a backtick command substitution `` `...` ``.
    pub(super) fn start_backtick(&mut self) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::Backtick, Field::None, start, end);
        self.backtick_depth.0 = self.backtick_depth.0.saturating_add(1_u32);
        let subst = self.alloc_node(Node::CommandSubstitution, start, end)?;
        self.set_op(
            subst,
            OpToken::Tok {
                kind: Token::Backtick,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
                subst_node: subst,
                style: CmdSubstStyle::Backtick,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: subst,
            stop: StmtStop::Backtick,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }
}
