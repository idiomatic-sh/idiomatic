//! Iterative parsing of Bash compound commands (`if`, `while`, `function`, `{ }`, `(( ))`, `( )`, `[ ]`, `[[ ]]`).

use super::super::constants::{
    KW_CASE, KW_ELIF, KW_ELSE, KW_FI, KW_FOR, KW_FUNCTION, KW_IF, KW_SELECT, KW_THEN, KW_UNTIL,
    KW_WHILE, NONE_NODE, TOK_DOUBLE_LBRACKET, TOK_DOUBLE_LPAREN, TOK_DOUBLE_RBRACKET,
    TOK_DOUBLE_RPAREN,
};
use super::super::types::{
    BashAsciiByte, ByteLen, ItemCount, NodeIdx, OpToken, ParseFailure, PrecLevel,
};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithFrame, ArithStop, CasePhase, CmdFrame, CompoundFrame, ParseFrame, StmtListReq, StmtStop,
    TestFrame, TestStyle, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Byte length of a POSIX function name before `()`.
enum FuncNameLen {
    /// Not a function definition.
    None,
    /// Valid function name of `ByteLen` bytes.
    Found(ByteLen),
}

impl BashParser<'_, '_> {
    /// Try to start a compound command or function definition at `self.pos`.
    pub(super) fn try_start_compound(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        if self.peek_keyword(KW_IF) == Flag::Raised {
            return self.start_if(stop);
        }
        if self.peek_keyword(KW_WHILE) == Flag::Raised
            || self.peek_keyword(KW_UNTIL) == Flag::Raised
        {
            return self.start_while(stop);
        }
        if self.peek_keyword(KW_FOR) == Flag::Raised || self.peek_keyword(KW_SELECT) == Flag::Raised
        {
            return self.start_for_or_select(stop);
        }
        if self.peek_keyword(KW_CASE) == Flag::Raised {
            return self.start_case(stop);
        }
        if self.peek_keyword(KW_FUNCTION) == Flag::Raised {
            return self.start_function_with_kw(stop);
        }
        if self.peek().0 == b'{'
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            return self.start_brace_group(stop);
        }
        if self.starts_with(TOK_DOUBLE_LPAREN) == Flag::Raised
            && self.is_arith_command_at() == Flag::Raised
        {
            return self.start_arith_command(stop);
        }
        if self.peek().0 == b'(' {
            return self.start_subshell(stop);
        }
        if self.starts_with(TOK_DOUBLE_LBRACKET) == Flag::Raised
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(2_usize))) == Flag::Raised
        {
            return self.start_test_command(TestStyle::DoubleBracket, stop);
        }
        if self.peek().0 == b'['
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            return self.start_test_command(TestStyle::SingleBracket, stop);
        }
        if let FuncNameLen::Found(name_len) = self.peek_func_def_name() {
            return self.start_posix_function(name_len, stop);
        }
        Ok(Flag::Lowered)
    }

    /// Start an `if ... then ... fi` statement.
    fn start_if(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::KwIf, Field::None, start, end);
        let if_node = self.alloc_node(Node::IfStatement, start, end)?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterCond { if_node }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: if_node,
            stop: StmtStop::Then,
            field: Field::Condition,
            req: StmtListReq::NonEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(Flag::Raised)
    }

    /// Start a `while` or `until` loop statement.
    fn start_while(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let kw_tok = if self.peek().0 == b'u' {
            Token::KwUntil
        } else {
            Token::KwWhile
        };
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(5_usize);
        let end = self.pos_byte();
        self.emit_tok(kw_tok, Field::None, start, end);
        let wnode = self.alloc_node(Node::WhileStatement, start, end)?;
        self.set_op(
            wnode,
            OpToken::Tok {
                kind: kw_tok,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
                while_node: wnode,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: wnode,
            stop: StmtStop::Do,
            field: Field::Condition,
            req: StmtListReq::NonEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(Flag::Raised)
    }

    /// Start a `case word in ... esac` statement.
    fn start_case(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(4_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::KwCase, Field::None, start, end);
        let cnode = self.alloc_node(Node::CaseStatement, start, end)?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                case_node: cnode,
                phase: CasePhase::ExpectIn,
            }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::Normal,
        }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        Ok(Flag::Raised)
    }

    /// Start a `{ ...; }` braced `CompoundStatement`.
    fn start_brace_group(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::LBrace, Field::None, start, end);
        let cnode = self.alloc_node(Node::CompoundStatement, start, end)?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishBraceGroup {
                node: cnode,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: cnode,
            stop: StmtStop::RBrace,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(Flag::Raised)
    }

    /// Start an arithmetic `(( expr, ... ))` `CompoundStatement`.
    fn start_arith_command(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::DoubleLParen, Field::None, start, end);
        let cnode = self.alloc_node(Node::CompoundStatement, start, end)?;
        self.set_op(
            cnode,
            OpToken::Tok {
                kind: Token::DoubleLParen,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop {
                node: cnode,
            }));
        let paused = self.skip_ws_and_newlines_or_pause();
        if paused == Flag::Lowered && self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Lowered {
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::DoubleRParen,
                min_prec: PrecLevel(1_u8),
            }));
        } else if paused == Flag::Raised {
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::DoubleRParen,
                min_prec: PrecLevel(1_u8),
            }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        } else {
            // Empty `(( ))` arithmetic command.
        }
        Ok(Flag::Raised)
    }

    /// Start a `( ... )` `Subshell`.
    fn start_subshell(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::LParen, Field::None, start, end);
        let snode = self.alloc_node(Node::Subshell, start, end)?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishSubshell {
                node: snode,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: snode,
            stop: StmtStop::RParen,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(Flag::Raised)
    }

    /// Start a `[ ... ]` or `[[ ... ]]` `TestCommand`.
    fn start_test_command(
        &mut self,
        style: TestStyle,
        stop: StmtStop,
    ) -> Result<Flag, ParseFailure> {
        let (len, tok) = match style {
            TestStyle::SingleBracket => (1_usize, Token::LBracket),
            TestStyle::DoubleBracket => (2_usize, Token::DoubleLBracket),
        };
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(len);
        let end = self.pos_byte();
        self.emit_tok(tok, Field::None, start, end);
        let tnode = self.alloc_node(Node::TestCommand, start, end)?;
        self.set_op(
            tnode,
            OpToken::Tok {
                kind: tok,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishTestCommand {
                test_node: tnode,
                style,
            }));
        if style == TestStyle::SingleBracket {
            self.skip_hspace();
            if self.peek().0 == b']' {
                return Ok(Flag::Raised);
            }
        }
        self.frames.push(ParseFrame::Test(TestFrame::Parse {
            style,
            min_prec: PrecLevel(1_u8),
        }));
        Ok(Flag::Raised)
    }

    /// Start a POSIX `name () body` function definition.
    fn start_posix_function(
        &mut self,
        name_len: ByteLen,
        stop: StmtStop,
    ) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(name_len.0);
        let name_end = self.pos_byte();
        let name_node = self.alloc_node(Node::Word, start, name_end)?;
        self.skip_hspace();
        let lp_s = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        self.emit_tok(Token::LParen, Field::None, lp_s, self.pos_byte());
        self.skip_hspace();
        let rp_s = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let rp_e = self.pos_byte();
        self.emit_tok(Token::RParen, Field::None, rp_s, rp_e);
        let fn_node = self.alloc_node(Node::FunctionDefinition, start, rp_e)?;
        self.append_child(fn_node, name_node, Field::Name)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishFunction {
                fn_node,
                stop,
            }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        Ok(Flag::Raised)
    }

    /// Peek whether `self` starts a POSIX `name ()` function definition.
    fn peek_func_def_name(&self) -> FuncNameLen {
        let first = self.peek().0;
        if !(first.is_ascii_alphabetic()
            || first == b'_'
            || first == b':'
            || first == b'-'
            || first == b'.')
        {
            return FuncNameLen::None;
        }
        let mut len = 1_usize;
        while let Some(&byte) = self.bytes.0.get(self.pos.0.saturating_add(len)) {
            if byte.is_ascii_alphanumeric()
                || matches!(byte, b'_' | b'-' | b'.' | b':' | b'/' | b'@')
            {
                len = len.saturating_add(1_usize);
            } else {
                break;
            }
        }
        if self.is_func_def_after(ByteLen(len)) == Flag::Raised {
            FuncNameLen::Found(ByteLen(len))
        } else {
            FuncNameLen::None
        }
    }

    /// Start `function name [()] body`.
    fn start_function_with_kw(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(8_usize);
        let kw_e = self.pos_byte();
        self.emit_tok(Token::KwFunction, Field::None, start, kw_e);
        self.skip_hspace();
        let name_s = self.pos_byte();
        while self.pos.0 < self.bytes.0.len()
            && !matches!(
                self.peek().0,
                b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b'{' | b';'
            )
        {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let name_e = self.pos_byte();
        if name_e == name_s {
            return Err(self.syntax_err_here());
        }
        let name_node = self.alloc_node(Node::Word, name_s, name_e)?;
        self.skip_hspace();
        if self.peek().0 == b'(' {
            let lp_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::LParen, Field::None, lp_s, self.pos_byte());
            self.skip_hspace();
            if self.peek().0 != b')' {
                return Err(self.syntax_err_here());
            }
            let rp_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::RParen, Field::None, rp_s, self.pos_byte());
        }
        let fn_node = self.alloc_node(Node::FunctionDefinition, start, self.pos_byte())?;
        self.append_child(fn_node, name_node, Field::Name)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishFunction {
                fn_node,
                stop,
            }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        Ok(Flag::Raised)
    }

    /// Dispatch all compound-statement continuation frames exhaustively.
    pub(super) fn step_compound(&mut self, frame: CompoundFrame) -> Result<(), ParseFailure> {
        match frame {
            CompoundFrame::FinishSubshell { node } => {
                self.finish_delimited(node, BashAsciiByte(b')'), Token::RParen, frame)
            }
            CompoundFrame::FinishBraceGroup { node } => {
                self.finish_delimited(node, BashAsciiByte(b'}'), Token::RBrace, frame)
            }
            CompoundFrame::ArithCmdLoop { node } => self.step_arith_cmd_loop(node),
            CompoundFrame::IfAfterCond { if_node } => self.step_if_after_cond(if_node),
            CompoundFrame::IfAfterBody { if_node, elif_node } => {
                self.step_if_after_body(if_node, elif_node)
            }
            CompoundFrame::ElifAfterCond { if_node, elif_node } => {
                self.step_elif_after_cond(if_node, elif_node)
            }
            CompoundFrame::IfAfterElse { if_node, else_node } => {
                self.step_if_after_else(if_node, else_node)
            }
            CompoundFrame::WhileAfterCond { while_node } => self.start_do_group(while_node),
            CompoundFrame::FinishDoGroup { do_node, loop_node } => {
                self.step_finish_do_group(do_node, loop_node)
            }
            CompoundFrame::ForLoop { for_node, phase } => self.step_for_loop(for_node, phase),
            CompoundFrame::ForAfterVal { for_node } => self.step_for_after_val(for_node),
            CompoundFrame::CForLoop { for_node, phase } => self.step_cfor_loop(for_node, phase),
            CompoundFrame::CForAfterPart { for_node, phase } => {
                self.step_cfor_after(for_node, phase)
            }
            CompoundFrame::CaseLoop { case_node, phase } => self.step_case_loop(case_node, phase),
            CompoundFrame::CaseItemAfterBody {
                case_node,
                item_node,
            } => self.step_case_item_after_body(case_node, item_node),
            CompoundFrame::CaseItemAfterPat {
                case_node,
                item_node,
            } => self.step_case_item_after_pat(case_node, item_node),
            CompoundFrame::FinishFunction { fn_node, stop } => {
                let body = self.pop_value()?;
                let b_end = self.node_end(body)?;
                self.append_child(fn_node, body, Field::Body)?;
                self.set_end(fn_node, b_end)?;
                self.values.push(fn_node);
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
                Ok(())
            }
            CompoundFrame::FinishTestCommand { test_node, style } => {
                self.step_finish_test_command(test_node, style)
            }
        }
    }

    /// Expect single-byte closing delimiter (`)` or `}`) and complete `node`.
    fn finish_delimited(
        &mut self,
        node: NodeIdx,
        expected: BashAsciiByte,
        tok: Token,
        retry_frame: CompoundFrame,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames.push(ParseFrame::Compound(retry_frame));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek() != expected {
            return Err(self.syntax_err_here());
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(tok, Field::None, start, end);
        self.set_end(node, end)?;
        self.values.push(node);
        Ok(())
    }

    /// Continue parsing comma-separated expressions inside `(( ... ))`.
    fn step_arith_cmd_loop(&mut self, node: NodeIdx) -> Result<(), ParseFailure> {
        if let Some(expr) = self.values.pop() {
            let e_end = self.node_end(expr)?;
            self.append_child(node, expr, Field::None)?;
            self.set_end(node, e_end)?;
        }
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop { node }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek().0 == b',' {
            let cs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Comma, Field::None, cs, self.pos_byte());
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop { node }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::DoubleRParen,
                min_prec: PrecLevel(1_u8),
            }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            return Ok(());
        }
        if self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::DoubleRParen, Field::None, start, end);
        self.set_end(node, end)?;
        self.values.push(node);
        Ok(())
    }

    /// Expect `then` after `if` condition and push `if` body.
    fn step_if_after_cond(&mut self, if_node: NodeIdx) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::IfAfterCond { if_node }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.eat_keyword(KW_THEN, Token::KwThen) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
                if_node,
                elif_node: NONE_NODE,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: if_node,
            stop: StmtStop::ElifElseFi,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }

    /// Handle `elif`, `else`, or `fi` following an `if`/`elif` body.
    fn step_if_after_body(
        &mut self,
        if_node: NodeIdx,
        elif_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        if elif_node != NONE_NODE {
            let e_end = self.node_end(elif_node)?;
            self.set_end(if_node, e_end)?;
        }
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
                    if_node,
                    elif_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek_keyword(KW_ELIF) == Flag::Raised {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(4_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::KwElif, Field::None, start, end);
            let next_elif = self.alloc_node(Node::ElifClause, start, end)?;
            self.append_child(if_node, next_elif, Field::None)?;
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::ElifAfterCond {
                    if_node,
                    elif_node: next_elif,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
                parent: next_elif,
                stop: StmtStop::Then,
                field: Field::None,
                req: StmtListReq::NonEmpty,
                count: ItemCount(0_u32),
            }));
            return Ok(());
        }
        if self.peek_keyword(KW_ELSE) == Flag::Raised {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(4_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::KwElse, Field::None, start, end);
            let else_node = self.alloc_node(Node::ElseClause, start, end)?;
            self.append_child(if_node, else_node, Field::None)?;
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::IfAfterElse {
                    if_node,
                    else_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
                parent: else_node,
                stop: StmtStop::Fi,
                field: Field::None,
                req: StmtListReq::AllowEmpty,
                count: ItemCount(0_u32),
            }));
            return Ok(());
        }
        if self.eat_keyword(KW_FI, Token::KwFi) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        self.set_end(if_node, self.pos_byte())?;
        self.values.push(if_node);
        Ok(())
    }

    /// Expect `then` after `elif` condition and push `elif` body.
    fn step_elif_after_cond(
        &mut self,
        if_node: NodeIdx,
        elif_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::ElifAfterCond {
                    if_node,
                    elif_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.eat_keyword(KW_THEN, Token::KwThen) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
                if_node,
                elif_node,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: elif_node,
            stop: StmtStop::ElifElseFi,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }

    /// Expect `fi` after `else` body.
    fn step_if_after_else(
        &mut self,
        if_node: NodeIdx,
        else_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        let e_end = self.node_end(else_node)?;
        self.set_end(if_node, e_end)?;
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::IfAfterElse {
                    if_node,
                    else_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.eat_keyword(KW_FI, Token::KwFi) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        self.set_end(if_node, self.pos_byte())?;
        self.values.push(if_node);
        Ok(())
    }

    /// Finish `[ ... ]` or `[[ ... ]]` expecting closing `]` or `]]`.
    fn step_finish_test_command(
        &mut self,
        test_node: NodeIdx,
        style: TestStyle,
    ) -> Result<(), ParseFailure> {
        if let Some(expr) = self.values.pop() {
            let e_end = self.node_end(expr)?;
            self.append_child(test_node, expr, Field::None)?;
            self.set_end(test_node, e_end)?;
        }
        match style {
            TestStyle::SingleBracket => {
                self.skip_hspace();
                if self.peek().0 != b']' {
                    return Err(self.syntax_err_here());
                }
                let start = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let end = self.pos_byte();
                self.emit_tok(Token::RBracket, Field::None, start, end);
                self.set_end(test_node, end)?;
            }
            TestStyle::DoubleBracket => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Compound(CompoundFrame::FinishTestCommand {
                            test_node,
                            style,
                        }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                if self.starts_with(TOK_DOUBLE_RBRACKET) == Flag::Lowered {
                    return Err(self.syntax_err_here());
                }
                let start = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(2_usize);
                let end = self.pos_byte();
                self.emit_tok(Token::DoubleRBracket, Field::None, start, end);
                self.set_end(test_node, end)?;
            }
        }
        self.values.push(test_node);
        Ok(())
    }
}
