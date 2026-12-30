//! Strictly iterative precedence-climbing parser for Bash arithmetic expressions.

use super::super::constants::{TOK_DOUBLE_MINUS, TOK_DOUBLE_PLUS, TOK_DOUBLE_RPAREN};
use super::super::types::{
    BashAsciiByte, ByteLen, ItemCount, NodeIdx, OpToken, ParseFailure, PrecLevel, SourcePos,
};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithFrame, ArithStop, CmdFrame, ExprBinOp, ExprUnaryOp, ParseFrame, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Associativity of a binary arithmetic operator.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArithAssoc {
    /// Left-associative (`+`, `-`, `*`, ...).
    Left,
    /// Right-associative (`=`, `+=`, `**`, ...).
    Right,
}

/// Match result for an arithmetic binary operator.
enum ArithOpMatch {
    /// No binary arithmetic operator at `self.pos`.
    None,
    /// Matched operator.
    Found {
        /// Vocabulary token kind.
        kind: Token,
        /// Byte length (`1..=3`).
        len: ByteLen,
        /// Precedence level (`1..=13`).
        prec: PrecLevel,
        /// Operator associativity.
        assoc: ArithAssoc,
    },
}

/// Active mode for single-loop `is_arith_command_at` lookahead.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArithProbeMode {
    /// Scanning top-level arithmetic tokens inside `(( ... ))`.
    Normal,
    /// Scanning a single- or double-quoted literal.
    Quoted {
        /// Opening quote byte (`'` or `"`).
        quote: BashAsciiByte,
    },
    /// Scanning a balanced `$(...)` or `${...}` substitution.
    Balanced {
        /// Opening delimiter (`(` or `{`).
        open: BashAsciiByte,
        /// Closing delimiter (`)` or `}`).
        close: BashAsciiByte,
        /// Nesting depth.
        depth: ItemCount,
        /// Active quote byte (`0` if unquoted, `'` or `"` if quoted).
        quote: BashAsciiByte,
    },
    /// Scanning an alphanumeric/identifier/number atom.
    Word,
}

impl BashParser<'_, '_> {
    /// Dispatch all arithmetic expression continuation frames exhaustively.
    pub(super) fn step_arith(&mut self, frame: ArithFrame) -> Result<(), ParseFailure> {
        match frame {
            ArithFrame::Parse { stop, min_prec } => self.step_parse_arith(stop, min_prec),
            ArithFrame::FinishUnary { op } => self.finish_unary(op),
            ArithFrame::AfterLhs { stop, min_prec } => self.step_arith_after_lhs(stop, min_prec),
            ArithFrame::FinishBinary {
                lhs,
                op,
                stop,
                min_prec,
            } => {
                let rhs = self.pop_value()?;
                let bin = self.build_binary(lhs, op, rhs)?;
                self.values.push(bin);
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
                Ok(())
            }
            ArithFrame::TernaryColon {
                cond,
                stop,
                min_prec,
            } => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Arith(ArithFrame::TernaryColon {
                            cond,
                            stop,
                            min_prec,
                        }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                let cons = self.pop_value()?;
                if self.peek().0 != b':' {
                    return Err(self.syntax_err_here());
                }
                let cs = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                self.emit_tok(Token::Colon, Field::None, cs, self.pos_byte());
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::TernaryFinish {
                        cond,
                        cons,
                        stop,
                        min_prec,
                    }));
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop,
                    min_prec: PrecLevel(2_u8),
                }));
                Ok(())
            }
            ArithFrame::TernaryFinish {
                cond,
                cons,
                stop,
                min_prec,
            } => {
                let alt = self.pop_value()?;
                let c_start = self.node_start(cond)?;
                let a_end = self.node_end(alt)?;
                let tern = self.alloc_node(Node::TernaryExpression, c_start, a_end)?;
                self.append_child(tern, cond, Field::Condition)?;
                self.append_child(tern, cons, Field::Consequence)?;
                self.append_child(tern, alt, Field::Alternative)?;
                self.values.push(tern);
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
                Ok(())
            }
            ArithFrame::FinishParen { open_start } => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Arith(ArithFrame::FinishParen { open_start }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                let inner = self.pop_value()?;
                if self.peek().0 != b')' {
                    return Err(self.syntax_err_here());
                }
                let rs = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let re = self.pos_byte();
                self.emit_tok(Token::RParen, Field::None, rs, re);
                let pnode = self.alloc_node(Node::ParenthesizedExpression, open_start, re)?;
                self.append_child(pnode, inner, Field::None)?;
                self.values.push(pnode);
                Ok(())
            }
        }
    }

    /// Build a `Node::UnaryExpression` from `op` and the top of `self.values`.
    pub(super) fn finish_unary(&mut self, op: ExprUnaryOp) -> Result<(), ParseFailure> {
        let inner = self.pop_value()?;
        let i_end = self.node_end(inner)?;
        match op {
            ExprUnaryOp::Tok { kind, start, end } => {
                let unary = self.alloc_node(Node::UnaryExpression, start, i_end)?;
                self.set_op(
                    unary,
                    OpToken::Tok {
                        kind,
                        field: Field::Operator,
                        start,
                        end,
                    },
                )?;
                self.append_child(unary, inner, Field::None)?;
                self.values.push(unary);
            }
            ExprUnaryOp::TestOp { node, start, end } => {
                let unary = self.alloc_node(Node::UnaryExpression, start, i_end)?;
                self.set_op(unary, OpToken::TestOp { start, end })?;
                self.append_child(unary, node, Field::Operator)?;
                self.append_child(unary, inner, Field::None)?;
                self.values.push(unary);
            }
        }
        Ok(())
    }

    /// Build a `Node::BinaryExpression` from `lhs`, `op`, and `rhs`.
    pub(super) fn build_binary(
        &mut self,
        lhs: NodeIdx,
        op: ExprBinOp,
        rhs: NodeIdx,
    ) -> Result<NodeIdx, ParseFailure> {
        let l_start = self.node_start(lhs)?;
        let r_end = self.node_end(rhs)?;
        let bin = self.alloc_node(Node::BinaryExpression, l_start, r_end)?;
        self.append_child(bin, lhs, Field::Left)?;
        match op {
            ExprBinOp::Tok { kind, start, end } => {
                self.set_op(
                    bin,
                    OpToken::Tok {
                        kind,
                        field: Field::Operator,
                        start,
                        end,
                    },
                )?;
            }
            ExprBinOp::TestOp { node, start, end } => {
                self.set_op(bin, OpToken::TestOp { start, end })?;
                self.append_child(bin, node, Field::Operator)?;
            }
        }
        self.append_child(bin, rhs, Field::Right)?;
        Ok(bin)
    }

    /// Whether `self.pos` sits at the arithmetic stop delimiter.
    fn at_arith_stop(&self, stop: ArithStop) -> Flag {
        if self.at_eof() == Flag::Raised {
            return Flag::Raised;
        }
        let hit = match stop {
            ArithStop::DoubleRParen => {
                self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Raised || self.peek().0 == b','
            }
            ArithStop::RBracket => self.peek().0 == b']',
            ArithStop::CForSemiOrClose => {
                self.peek().0 == b';'
                    || self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Raised
                    || self.peek().0 == b','
            }
            ArithStop::ExpansionColonOrBrace => self.peek().0 == b':' || self.peek().0 == b'}',
            ArithStop::RParen => self.peek().0 == b')',
        };
        if hit { Flag::Raised } else { Flag::Lowered }
    }

    /// Parse one arithmetic primary or unary expression, then continue with `ArithFrame::AfterLhs`.
    fn step_parse_arith(
        &mut self,
        stop: ArithStop,
        min_prec: PrecLevel,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Arith(ArithFrame::Parse { stop, min_prec }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.starts_with(TOK_DOUBLE_PLUS) == Flag::Raised
            || self.starts_with(TOK_DOUBLE_MINUS) == Flag::Raised
        {
            let start = self.pos_byte();
            let kind = if self.peek().0 == b'+' {
                Token::DoublePlus
            } else {
                Token::DoubleMinus
            };
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let end = self.pos_byte();
            self.emit_tok(kind, Field::Operator, start, end);
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            self.frames.push(ParseFrame::Arith(ArithFrame::FinishUnary {
                op: ExprUnaryOp::Tok { kind, start, end },
            }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop,
                min_prec: PrecLevel(15_u8),
            }));
            return Ok(());
        }
        if matches!(self.peek().0, b'+' | b'-' | b'~' | b'!')
            && self.peek_at(ByteLen(1_usize)).0 != b'='
        {
            let start = self.pos_byte();
            let kind = match self.peek().0 {
                b'+' => Token::Plus,
                b'-' => Token::Minus,
                b'~' => Token::Tilde,
                _ => Token::Bang,
            };
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(kind, Field::Operator, start, end);
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            self.frames.push(ParseFrame::Arith(ArithFrame::FinishUnary {
                op: ExprUnaryOp::Tok { kind, start, end },
            }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop,
                min_prec: PrecLevel(14_u8),
            }));
            return Ok(());
        }
        if self.peek().0 == b'(' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::LParen, Field::None, start, self.pos_byte());
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            self.frames.push(ParseFrame::Arith(ArithFrame::FinishParen {
                open_start: start,
            }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::RParen,
                min_prec: PrecLevel(1_u8),
            }));
            return Ok(());
        }
        self.parse_arith_atom(stop, min_prec)
    }

    /// Parse an arithmetic primary atom (expansion, string, number, variable, or subscript).
    fn parse_arith_atom(
        &mut self,
        stop: ArithStop,
        min_prec: PrecLevel,
    ) -> Result<(), ParseFailure> {
        let first = self.peek().0;
        if first == b'$' {
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return self.start_dollar_construct();
        }
        if first == b'`' {
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return self.start_backtick();
        }
        if first == b'"' {
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return self.start_double_string();
        }
        if first == b'\'' {
            let raw_str = self.scan_raw_string()?;
            self.values.push(raw_str);
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return Ok(());
        }
        if first.is_ascii_digit() {
            let start = self.pos_byte();
            while self.pos.0 < self.bytes.0.len()
                && (self.peek().0.is_ascii_alphanumeric()
                    || matches!(self.peek().0, b'#' | b'_' | b'@'))
            {
                self.pos.0 = self.pos.0.saturating_add(1_usize);
            }
            if self.peek().0 == b'$' {
                let num = self.alloc_node(Node::Number, start, self.pos_byte())?;
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
                self.frames
                    .push(ParseFrame::Word(WordFrame::FinishWrappedChild {
                        outer_node: num,
                    }));
                return self.start_dollar_construct();
            }
            let end = self.pos_byte();
            let num = self.alloc_node(Node::Number, start, end)?;
            self.values.push(num);
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return Ok(());
        }
        if parser_core::is_ident_start(BashAsciiByte(first)) == Flag::Raised {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            while self.pos.0 < self.bytes.0.len()
                && parser_core::is_ident_cont(self.peek()) == Flag::Raised
            {
                self.pos.0 = self.pos.0.saturating_add(1_usize);
            }
            let end = self.pos_byte();
            let var = self.alloc_node(Node::VariableName, start, end)?;
            if self.peek().0 == b'[' {
                let lb_s = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let lb_e = self.pos_byte();
                self.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
                let sub = self.alloc_node(Node::Subscript, start, lb_e)?;
                self.append_child(sub, var, Field::Name)?;
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
                self.frames
                    .push(ParseFrame::Cmd(CmdFrame::FinishSubscript { sub_node: sub }));
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop: ArithStop::RBracket,
                    min_prec: PrecLevel(1_u8),
                }));
                return Ok(());
            }
            self.values.push(var);
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            return Ok(());
        }
        Err(self.syntax_err_here())
    }

    /// Check for postfix `++`/`--`, ternary `? :`, or binary arithmetic operators after LHS.
    fn step_arith_after_lhs(
        &mut self,
        stop: ArithStop,
        min_prec: PrecLevel,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        let mut lhs = self.pop_value()?;
        if self.starts_with(TOK_DOUBLE_PLUS) == Flag::Raised
            || self.starts_with(TOK_DOUBLE_MINUS) == Flag::Raised
        {
            let op_s = self.pos_byte();
            let kind = if self.peek().0 == b'+' {
                Token::DoublePlus
            } else {
                Token::DoubleMinus
            };
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let op_e = self.pos_byte();
            self.emit_tok(kind, Field::Operator, op_s, op_e);
            let l_start = self.node_start(lhs)?;
            let post = self.alloc_node(Node::PostfixExpression, l_start, op_e)?;
            self.set_op(
                post,
                OpToken::Tok {
                    kind,
                    field: Field::Operator,
                    start: op_s,
                    end: op_e,
                },
            )?;
            self.append_child(post, lhs, Field::None)?;
            lhs = post;
            if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                self.values.push(lhs);
                self.frames
                    .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
                self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
        }
        if self.at_arith_stop(stop) == Flag::Raised {
            self.values.push(lhs);
            return Ok(());
        }
        if self.peek().0 == b'?' && min_prec.0 <= 2_u8 {
            let qs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Question, Field::None, qs, self.pos_byte());
            self.frames
                .push(ParseFrame::Arith(ArithFrame::TernaryColon {
                    cond: lhs,
                    stop,
                    min_prec,
                }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop,
                min_prec: PrecLevel(1_u8),
            }));
            return Ok(());
        }
        let ArithOpMatch::Found {
            kind,
            len,
            prec,
            assoc,
        } = self.peek_arith_binop()
        else {
            self.values.push(lhs);
            return Ok(());
        };
        if prec < min_prec {
            self.values.push(lhs);
            return Ok(());
        }
        let op_s = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(len.0);
        let op_e = self.pos_byte();
        self.emit_tok(kind, Field::Operator, op_s, op_e);
        let rhs_prec = match assoc {
            ArithAssoc::Right => prec,
            ArithAssoc::Left => PrecLevel(prec.0.saturating_add(1_u8)),
        };
        self.frames
            .push(ParseFrame::Arith(ArithFrame::FinishBinary {
                lhs,
                op: ExprBinOp::Tok {
                    kind,
                    start: op_s,
                    end: op_e,
                },
                stop,
                min_prec,
            }));
        self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop,
            min_prec: rhs_prec,
        }));
        Ok(())
    }

    /// Peek a binary arithmetic operator at `self.pos`.
    fn peek_arith_binop(&self) -> ArithOpMatch {
        let first = self.peek().0;
        let second = self.peek_at(ByteLen(1_usize)).0;
        let third = self.peek_at(ByteLen(2_usize)).0;
        let (kind, len, prec, assoc) = match (first, second, third) {
            (b'*', b'*', b'=') => (Token::DoubleStarEq, 3_usize, 1_u8, ArithAssoc::Right),
            (b'<', b'<', b'=') => (Token::ShlEq, 3_usize, 1_u8, ArithAssoc::Right),
            (b'>', b'>', b'=') => (Token::ShrEq, 3_usize, 1_u8, ArithAssoc::Right),
            (b'+', b'=', _) => (Token::PlusEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'-', b'=', _) => (Token::MinusEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'*', b'=', _) => (Token::StarEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'/', b'=', _) => (Token::SlashEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'%', b'=', _) => (Token::PercentEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'&', b'=', _) => (Token::AmpEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'|', b'=', _) => (Token::PipeEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'^', b'=', _) => (Token::CaretEq, 2_usize, 1_u8, ArithAssoc::Right),
            (b'|', b'|', _) => (Token::OrOr, 2_usize, 3_u8, ArithAssoc::Left),
            (b'&', b'&', _) => (Token::AndAnd, 2_usize, 4_u8, ArithAssoc::Left),
            (b'=', b'=', _) => (Token::EqEq, 2_usize, 8_u8, ArithAssoc::Left),
            (b'!', b'=', _) => (Token::NotEq, 2_usize, 8_u8, ArithAssoc::Left),
            (b'<', b'=', _) => (Token::Le, 2_usize, 9_u8, ArithAssoc::Left),
            (b'>', b'=', _) => (Token::Ge, 2_usize, 9_u8, ArithAssoc::Left),
            (b'<', b'<', _) => (Token::Shl, 2_usize, 10_u8, ArithAssoc::Left),
            (b'>', b'>', _) => (Token::Shr, 2_usize, 10_u8, ArithAssoc::Left),
            (b'*', b'*', _) => (Token::DoubleStar, 2_usize, 13_u8, ArithAssoc::Right),
            (b'=', _, _) => (Token::Eq, 1_usize, 1_u8, ArithAssoc::Right),
            (b'|', _, _) => (Token::Pipe, 1_usize, 5_u8, ArithAssoc::Left),
            (b'^', _, _) => (Token::Caret, 1_usize, 6_u8, ArithAssoc::Left),
            (b'&', _, _) => (Token::Amp, 1_usize, 7_u8, ArithAssoc::Left),
            (b'<', _, _) => (Token::Lt, 1_usize, 9_u8, ArithAssoc::Left),
            (b'>', _, _) => (Token::Gt, 1_usize, 9_u8, ArithAssoc::Left),
            (b'+', _, _) => (Token::Plus, 1_usize, 11_u8, ArithAssoc::Left),
            (b'-', _, _) => (Token::Minus, 1_usize, 11_u8, ArithAssoc::Left),
            (b'*', _, _) => (Token::Star, 1_usize, 12_u8, ArithAssoc::Left),
            (b'/', _, _) => (Token::Slash, 1_usize, 12_u8, ArithAssoc::Left),
            (b'%', _, _) => (Token::Percent, 1_usize, 12_u8, ArithAssoc::Left),
            _ => return ArithOpMatch::None,
        };
        ArithOpMatch::Found {
            kind,
            len: ByteLen(len),
            prec: PrecLevel(prec),
            assoc,
        }
    }

    /// Decide in amortized O(1) (total O(N)) via a single flat loop whether `((` is an arithmetic command.
    pub(super) fn is_arith_command_at(&mut self) -> Flag {
        if self.pos < self.non_arith_paren_until {
            return Flag::Lowered;
        }
        let mut scan = self.pos.0.saturating_add(2_usize);
        let mut inner_depth = 0_usize;
        let mut last_was_word = Flag::Lowered;
        let mut saw_space_after_word = Flag::Lowered;
        let mut mode = ArithProbeMode::Normal;
        while scan < self.bytes.0.len() {
            let byte = self.byte_at(SourcePos(scan));
            match mode {
                ArithProbeMode::Quoted { quote } => {
                    if quote.0 == b'"' && byte.0 == b'\\' {
                        scan = scan.saturating_add(2_usize);
                    } else {
                        scan = scan.saturating_add(1_usize);
                        if byte == quote {
                            mode = ArithProbeMode::Normal;
                            last_was_word = Flag::Raised;
                            saw_space_after_word = Flag::Lowered;
                        }
                    }
                }
                ArithProbeMode::Word => {
                    if byte.0.is_ascii_alphanumeric() || matches!(byte.0, b'_' | b'#' | b'@') {
                        scan = scan.saturating_add(1_usize);
                    } else {
                        mode = ArithProbeMode::Normal;
                        last_was_word = Flag::Raised;
                        saw_space_after_word = Flag::Lowered;
                    }
                }
                ArithProbeMode::Balanced {
                    open,
                    close,
                    mut depth,
                    mut quote,
                } => {
                    if quote.0 != 0_u8 {
                        if quote.0 == b'"' && byte.0 == b'\\' {
                            scan = scan.saturating_add(2_usize);
                        } else {
                            scan = scan.saturating_add(1_usize);
                            if byte == quote {
                                quote = BashAsciiByte(0_u8);
                            }
                        }
                    } else if byte.0 == b'\\' {
                        scan = scan.saturating_add(2_usize);
                    } else if byte.0 == b'\'' || byte.0 == b'"' {
                        quote = byte;
                        scan = scan.saturating_add(1_usize);
                    } else if byte == open {
                        depth.0 = depth.0.saturating_add(1_u32);
                        scan = scan.saturating_add(1_usize);
                    } else if byte == close {
                        depth.0 = depth.0.saturating_sub(1_u32);
                        scan = scan.saturating_add(1_usize);
                    } else {
                        scan = scan.saturating_add(1_usize);
                    }
                    if depth.0 == 0_u32 {
                        mode = ArithProbeMode::Normal;
                        last_was_word = Flag::Raised;
                        saw_space_after_word = Flag::Lowered;
                    } else {
                        mode = ArithProbeMode::Balanced {
                            open,
                            close,
                            depth,
                            quote,
                        };
                    }
                }
                ArithProbeMode::Normal => match byte.0 {
                    b' ' | b'\t' | b'\r' | b'\n' => {
                        if last_was_word == Flag::Raised {
                            saw_space_after_word = Flag::Raised;
                        }
                        scan = scan.saturating_add(1_usize);
                    }
                    b';' => break,
                    b'[' if last_was_word == Flag::Lowered => break,
                    b'\\' => scan = scan.saturating_add(2_usize),
                    b'\'' | b'"' => {
                        if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                            break;
                        }
                        scan = scan.saturating_add(1_usize);
                        mode = ArithProbeMode::Quoted { quote: byte };
                    }
                    b'$' if matches!(
                        self.bytes.0.get(scan.saturating_add(1_usize)),
                        Some(b'(' | b'{')
                    ) =>
                    {
                        if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                            break;
                        }
                        let open = self.byte_at(SourcePos(scan.saturating_add(1_usize)));
                        let close = if open.0 == b'(' { b')' } else { b'}' };
                        scan = scan.saturating_add(2_usize);
                        mode = ArithProbeMode::Balanced {
                            open,
                            close: BashAsciiByte(close),
                            depth: ItemCount(1_u32),
                            quote: BashAsciiByte(0_u8),
                        };
                    }
                    b'(' => {
                        inner_depth = inner_depth.saturating_add(1_usize);
                        scan = scan.saturating_add(1_usize);
                        last_was_word = Flag::Lowered;
                        saw_space_after_word = Flag::Lowered;
                    }
                    b')' => {
                        if inner_depth == 0_usize {
                            if self.bytes.0.get(scan.saturating_add(1_usize)) == Some(&b')') {
                                return Flag::Raised;
                            }
                            break;
                        }
                        inner_depth = inner_depth.saturating_sub(1_usize);
                        scan = scan.saturating_add(1_usize);
                        last_was_word = Flag::Raised;
                        saw_space_after_word = Flag::Lowered;
                    }
                    _ if byte.0.is_ascii_alphanumeric() || byte.0 == b'_' => {
                        if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                            break;
                        }
                        scan = scan.saturating_add(1_usize);
                        mode = ArithProbeMode::Word;
                    }
                    _ => {
                        last_was_word = Flag::Lowered;
                        saw_space_after_word = Flag::Lowered;
                        scan = scan.saturating_add(1_usize);
                    }
                },
            }
        }
        let mut end = self.pos.0;
        while self.bytes.0.get(end) == Some(&b'(') {
            end = end.saturating_add(1_usize);
        }
        self.non_arith_paren_until = SourcePos(self.non_arith_paren_until.0.max(end));
        Flag::Lowered
    }
}
