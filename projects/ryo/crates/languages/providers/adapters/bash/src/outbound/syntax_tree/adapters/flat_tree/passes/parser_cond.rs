//! Strictly iterative precedence-climbing parser for Bash `[ ... ]` and `[[ ... ]]` test expressions.

use super::super::constants::{
    TOK_AND_AND, TOK_DOUBLE_RBRACKET, TOK_EQ_EQ, TOK_EQ_TILDE, TOK_ESC_GT, TOK_ESC_LPAREN,
    TOK_ESC_LT, TOK_ESC_RPAREN, TOK_NOT_EQ, TOK_OR_OR, TOK_TEST_AND, TOK_TEST_OR,
};
use super::super::types::{BashAsciiByte, BashBytes, ByteLen, ParseFailure, PrecLevel, SourcePos};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    CmdFrame, ExprBinOp, ExprUnaryOp, ParseFrame, TestFrame, TestStyle, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Result of checking for a unary test operator like `-f`, `-z`, `-n`.
enum UnaryTestOp {
    /// Not a unary test operator.
    None,
    /// Matched unary test operator of `ByteLen` bytes.
    Found(ByteLen),
}

/// Kind of binary test operator.
enum TestOpKind {
    /// Lexical token operator.
    Tok(Token),
    /// Named `Node::TestOperator` (`-eq`, `-ne`, `-lt`, `-le`, `-gt`, `-ge`, `-nt`, older-than, `-ef`).
    TestOperator,
}

/// Match result for a binary test operator.
enum TestOpMatch {
    /// No binary test operator at `self.pos`.
    None,
    /// Matched operator.
    Found {
        /// Operator kind.
        op: TestOpKind,
        /// Byte length.
        len: ByteLen,
        /// Precedence level.
        prec: PrecLevel,
    },
}

/// Active quote state for single-loop `=~` regex RHS scanning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RegexScanMode {
    /// Unquoted regex text.
    Normal,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
}

impl BashParser<'_, '_> {
    /// Dispatch all test expression continuation frames exhaustively.
    pub(super) fn step_test(&mut self, frame: TestFrame) -> Result<(), ParseFailure> {
        match frame {
            TestFrame::Parse { style, min_prec } => self.step_parse_test(style, min_prec),
            TestFrame::FinishUnary { op } => self.finish_unary(op),
            TestFrame::AfterLhs { style, min_prec } => self.step_test_after_lhs(style, min_prec),
            TestFrame::FinishBinary {
                lhs,
                op,
                style,
                min_prec,
            } => {
                let rhs = self.pop_value()?;
                let bin = self.build_binary(lhs, op, rhs)?;
                self.values.push(bin);
                self.frames
                    .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
                Ok(())
            }
            TestFrame::FinishParen { open_start, style } => {
                if self.skip_test_ws(style) == Flag::Raised {
                    self.frames.push(ParseFrame::Test(TestFrame::FinishParen {
                        open_start,
                        style,
                    }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                let inner = self.pop_value()?;
                let close_end = if self.peek().0 == b')' {
                    let start = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    let end = self.pos_byte();
                    self.emit_tok(Token::RParen, Field::None, start, end);
                    end
                } else if style == TestStyle::SingleBracket
                    && self.starts_with(TOK_ESC_RPAREN) == Flag::Raised
                {
                    let start = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(2_usize);
                    let end = self.pos_byte();
                    self.emit_tok(Token::RParen, Field::None, start, end);
                    end
                } else {
                    return Err(self.syntax_err_here());
                };
                let pnode =
                    self.alloc_node(Node::ParenthesizedExpression, open_start, close_end)?;
                self.append_child(pnode, inner, Field::None)?;
                self.values.push(pnode);
                Ok(())
            }
        }
    }

    /// Whether `self.pos` sits at the closing delimiter of `[ ... ]` or `[[ ... ]]`.
    fn at_test_stop(&self, style: TestStyle) -> Flag {
        if self.at_eof() == Flag::Raised {
            return Flag::Raised;
        }
        let hit = match style {
            TestStyle::SingleBracket => {
                (self.peek().0 == b']'
                    && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised)
                    || self.starts_with(TOK_ESC_RPAREN) == Flag::Raised
                    || self.peek().0 == b')'
                    || self.peek().0 == b'\n'
            }
            TestStyle::DoubleBracket => {
                self.starts_with(TOK_DOUBLE_RBRACKET) == Flag::Raised || self.peek().0 == b')'
            }
        };
        if hit { Flag::Raised } else { Flag::Lowered }
    }

    /// Skip whitespace appropriate for `style`, returning `Flag::Raised` if paused for heredocs.
    fn skip_test_ws(&mut self, style: TestStyle) -> Flag {
        if style == TestStyle::DoubleBracket {
            self.skip_ws_and_newlines_or_pause()
        } else {
            self.skip_hspace();
            Flag::Lowered
        }
    }

    /// Parse one test primary or unary expression inside `[ ... ]` or `[[ ... ]]`.
    fn step_parse_test(
        &mut self,
        style: TestStyle,
        min_prec: PrecLevel,
    ) -> Result<(), ParseFailure> {
        if self.skip_test_ws(style) == Flag::Raised {
            self.frames
                .push(ParseFrame::Test(TestFrame::Parse { style, min_prec }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek().0 == b'!'
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::Bang, Field::Operator, start, end);
            self.frames
                .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
            self.frames.push(ParseFrame::Test(TestFrame::FinishUnary {
                op: ExprUnaryOp::Tok {
                    kind: Token::Bang,
                    start,
                    end,
                },
            }));
            self.frames.push(ParseFrame::Test(TestFrame::Parse {
                style,
                min_prec: PrecLevel(4_u8),
            }));
            return Ok(());
        }
        if self.peek().0 == b'('
            || (style == TestStyle::SingleBracket
                && self.starts_with(TOK_ESC_LPAREN) == Flag::Raised)
        {
            let start = self.pos_byte();
            let len = if self.peek().0 == b'\\' {
                2_usize
            } else {
                1_usize
            };
            self.pos.0 = self.pos.0.saturating_add(len);
            self.emit_tok(Token::LParen, Field::None, start, self.pos_byte());
            self.frames
                .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
            self.frames.push(ParseFrame::Test(TestFrame::FinishParen {
                open_start: start,
                style,
            }));
            self.frames.push(ParseFrame::Test(TestFrame::Parse {
                style,
                min_prec: PrecLevel(1_u8),
            }));
            return Ok(());
        }
        if let UnaryTestOp::Found(len) = self.peek_unary_test_op(style) {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(len.0);
            let end = self.pos_byte();
            let op_node = self.alloc_node(Node::TestOperator, start, end)?;
            self.frames
                .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
            self.frames.push(ParseFrame::Test(TestFrame::FinishUnary {
                op: ExprUnaryOp::TestOp {
                    node: op_node,
                    start,
                    end,
                },
            }));
            self.frames.push(ParseFrame::Test(TestFrame::Parse {
                style,
                min_prec: PrecLevel(6_u8),
            }));
            return Ok(());
        }
        let context = if style == TestStyle::DoubleBracket {
            WordContext::DoubleTest
        } else {
            WordContext::SingleTest
        };
        self.frames
            .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
        self.frames
            .push(ParseFrame::Word(WordFrame::ParseWord { context }));
        Ok(())
    }

    /// Check for binary test operators after LHS.
    fn step_test_after_lhs(
        &mut self,
        style: TestStyle,
        min_prec: PrecLevel,
    ) -> Result<(), ParseFailure> {
        if self.skip_test_ws(style) == Flag::Raised {
            self.frames
                .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        let lhs = self.pop_value()?;
        if self.at_test_stop(style) == Flag::Raised {
            self.values.push(lhs);
            return Ok(());
        }
        let TestOpMatch::Found { op, len, prec } = self.peek_test_binop(style) else {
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
        let is_regex_op = matches!(op, TestOpKind::Tok(Token::EqTilde));
        let bin_op = match op {
            TestOpKind::Tok(kind) => {
                self.emit_tok(kind, Field::Operator, op_s, op_e);
                ExprBinOp::Tok {
                    kind,
                    start: op_s,
                    end: op_e,
                }
            }
            TestOpKind::TestOperator => {
                let op_node = self.alloc_node(Node::TestOperator, op_s, op_e)?;
                ExprBinOp::TestOp {
                    node: op_node,
                    start: op_s,
                    end: op_e,
                }
            }
        };
        self.frames.push(ParseFrame::Test(TestFrame::FinishBinary {
            lhs,
            op: bin_op,
            style,
            min_prec,
        }));
        if is_regex_op {
            if self.skip_test_ws(style) == Flag::Raised {
                self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            }
            if self.peek().0 == b'"'
                && self.is_standalone_quoted_regex(BashAsciiByte(b'"')) == Flag::Raised
            {
                return self.start_double_string();
            }
            if self.peek().0 == b'\''
                && self.is_standalone_quoted_regex(BashAsciiByte(b'\'')) == Flag::Raised
            {
                let raw_str = self.scan_raw_string()?;
                self.values.push(raw_str);
                return Ok(());
            }
            let start = self.pos_byte();
            self.advance_regex_rhs();
            let end = self.pos_byte();
            if end == start {
                return Err(self.syntax_err_here());
            }
            let reg = self.alloc_node(Node::Regex, start, end)?;
            self.values.push(reg);
            return Ok(());
        }
        self.frames.push(ParseFrame::Test(TestFrame::Parse {
            style,
            min_prec: PrecLevel(prec.0.saturating_add(1_u8)),
        }));
        Ok(())
    }

    /// Check if a quoted regex RHS ends immediately at whitespace or test delimiter.
    fn is_standalone_quoted_regex(&self, quote: BashAsciiByte) -> Flag {
        let mut scan = self.pos.0.saturating_add(1_usize);
        while scan < self.bytes.0.len() {
            let byte = self.byte_at(SourcePos(scan)).0;
            if quote.0 == b'"' && byte == b'\\' {
                scan = scan.saturating_add(2_usize);
                continue;
            }
            if byte == quote.0 {
                let next = scan.saturating_add(1_usize);
                let after = self.byte_at(SourcePos(next)).0;
                let is_end = after == 0_u8
                    || matches!(after, b' ' | b'\t' | b'\n' | b'\r' | b';' | b')')
                    || self.bytes.0.get(next..next.saturating_add(2_usize))
                        == Some(TOK_DOUBLE_RBRACKET.0)
                    || self.bytes.0.get(next..next.saturating_add(2_usize)) == Some(TOK_AND_AND.0)
                    || self.bytes.0.get(next..next.saturating_add(2_usize)) == Some(TOK_OR_OR.0);
                return if is_end { Flag::Raised } else { Flag::Lowered };
            }
            scan = scan.saturating_add(1_usize);
        }
        Flag::Lowered
    }

    /// Advance `self.pos` across an unquoted or mixed-quote `=~` regex RHS in a single flat loop.
    fn advance_regex_rhs(&mut self) {
        let mut paren_depth = 0_usize;
        let mut bracket_depth = 0_usize;
        let mut mode = RegexScanMode::Normal;
        while self.pos.0 < self.bytes.0.len() {
            let byte = self.peek().0;
            match mode {
                RegexScanMode::Single => {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    if byte == b'\'' {
                        mode = RegexScanMode::Normal;
                    }
                }
                RegexScanMode::Double => {
                    if byte == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    } else {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        if byte == b'"' {
                            mode = RegexScanMode::Normal;
                        }
                    }
                }
                RegexScanMode::Normal => {
                    if byte == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    } else if bracket_depth == 0_usize && byte == b'\'' {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = RegexScanMode::Single;
                    } else if bracket_depth == 0_usize && byte == b'"' {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = RegexScanMode::Double;
                    } else if paren_depth == 0_usize
                        && bracket_depth == 0_usize
                        && (matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b';' | b')')
                            || self.starts_with(TOK_DOUBLE_RBRACKET) == Flag::Raised
                            || self.starts_with(TOK_AND_AND) == Flag::Raised
                            || self.starts_with(TOK_OR_OR) == Flag::Raised)
                    {
                        break;
                    } else {
                        match byte {
                            b'(' if bracket_depth == 0_usize => {
                                paren_depth = paren_depth.saturating_add(1_usize);
                            }
                            b')' if bracket_depth == 0_usize && paren_depth > 0_usize => {
                                paren_depth = paren_depth.saturating_sub(1_usize);
                            }
                            b'[' => bracket_depth = bracket_depth.saturating_add(1_usize),
                            b']' if bracket_depth > 0_usize => {
                                bracket_depth = bracket_depth.saturating_sub(1_usize);
                            }
                            _ => {}
                        }
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    }
                }
            }
        }
    }

    /// Peek a unary test flag (`-a`..`-z`, `-G`, `-L`, `-N`, `-O`, `-R`, `-S`) followed by an operand.
    fn peek_unary_test_op(&self, style: TestStyle) -> UnaryTestOp {
        if self.peek().0 != b'-' {
            return UnaryTestOp::None;
        }
        let ch = self.peek_at(ByteLen(1_usize)).0;
        let is_unary_letter = matches!(
            ch,
            b'a' | b'b'
                | b'c'
                | b'd'
                | b'e'
                | b'f'
                | b'g'
                | b'h'
                | b'k'
                | b'n'
                | b'o'
                | b'p'
                | b'r'
                | b's'
                | b't'
                | b'u'
                | b'v'
                | b'w'
                | b'x'
                | b'z'
                | b'G'
                | b'L'
                | b'N'
                | b'O'
                | b'R'
                | b'S'
        );
        if !is_unary_letter || !matches!(self.peek_at(ByteLen(2_usize)).0, b' ' | b'\t') {
            return UnaryTestOp::None;
        }
        let mut scan = self.pos.0.saturating_add(2_usize);
        while matches!(self.bytes.0.get(scan), Some(b' ' | b'\t')) {
            scan = scan.saturating_add(1_usize);
        }
        let after = self.byte_at(SourcePos(scan)).0;
        if after == 0_u8
            || (style == TestStyle::SingleBracket && after == b']')
            || (style == TestStyle::DoubleBracket
                && self.bytes.0.get(scan..scan.saturating_add(2_usize))
                    == Some(TOK_DOUBLE_RBRACKET.0))
            || matches!(after, b'=' | b'!')
        {
            return UnaryTestOp::None;
        }
        UnaryTestOp::Found(ByteLen(2_usize))
    }

    /// Peek a binary test operator at `self.pos`.
    fn peek_test_binop(&self, style: TestStyle) -> TestOpMatch {
        let (op, len, prec) = if self.starts_with(TOK_OR_OR) == Flag::Raised {
            (TestOpKind::Tok(Token::OrOr), 2_usize, 2_u8)
        } else if self.starts_with(TOK_AND_AND) == Flag::Raised {
            (TestOpKind::Tok(Token::AndAnd), 2_usize, 3_u8)
        } else if style == TestStyle::SingleBracket
            && self.peek_keyword(TOK_TEST_OR) == Flag::Raised
        {
            (TestOpKind::Tok(Token::TestOr), 2_usize, 2_u8)
        } else if style == TestStyle::SingleBracket
            && self.peek_keyword(TOK_TEST_AND) == Flag::Raised
        {
            (TestOpKind::Tok(Token::TestAnd), 2_usize, 3_u8)
        } else if self.starts_with(TOK_EQ_TILDE) == Flag::Raised {
            (TestOpKind::Tok(Token::EqTilde), 2_usize, 5_u8)
        } else if self.starts_with(TOK_EQ_EQ) == Flag::Raised {
            (TestOpKind::Tok(Token::EqEq), 2_usize, 5_u8)
        } else if self.starts_with(TOK_NOT_EQ) == Flag::Raised {
            (TestOpKind::Tok(Token::NotEq), 2_usize, 5_u8)
        } else if self.peek().0 == b'=' {
            (TestOpKind::Tok(Token::Eq), 1_usize, 5_u8)
        } else if self.peek().0 == b'<'
            || (style == TestStyle::SingleBracket && self.starts_with(TOK_ESC_LT) == Flag::Raised)
        {
            let op_len = if self.peek().0 == b'\\' {
                2_usize
            } else {
                1_usize
            };
            (TestOpKind::Tok(Token::Lt), op_len, 5_u8)
        } else if self.peek().0 == b'>'
            || (style == TestStyle::SingleBracket && self.starts_with(TOK_ESC_GT) == Flag::Raised)
        {
            let op_len = if self.peek().0 == b'\\' {
                2_usize
            } else {
                1_usize
            };
            (TestOpKind::Tok(Token::Gt), op_len, 5_u8)
        } else if let Some(kw) = self
            .bytes
            .0
            .get(self.pos.0..)
            .and_then(|tail| tail.first_chunk::<3>())
            && matches!(
                kw,
                [b'-', b'e', b'q' | b'f']
                    | [b'-', b'l' | b'g' | b'n', b'e' | b't']
                    | [b'-', b'o', b't']
            )
            && self.peek_keyword(BashBytes(kw)) == Flag::Raised
        {
            (TestOpKind::TestOperator, kw.len(), 5_u8)
        } else {
            return TestOpMatch::None;
        };
        TestOpMatch::Found {
            op,
            len: ByteLen(len),
            prec: PrecLevel(prec),
        }
    }
}
