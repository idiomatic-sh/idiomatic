//! Strictly iterative precedence-climbing parser for Bash `[ ... ]` and `[[ ... ]]` test expressions.

use super::super::types::ParseFailure;
use super::parser::{BashParser, is_kw_boundary};
use super::parser_arith;
use super::parser_frames::{
    CmdFrame, ExprBinOp, ExprUnaryOp, ParseFrame, TestFrame, TestStyle, WordContext, WordFrame,
};
use super::parser_word;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Dispatch all test expression continuation frames exhaustively.
pub(super) fn step_test(
    parser: &mut BashParser<'_, '_>,
    frame: TestFrame,
) -> Result<(), ParseFailure> {
    match frame {
        TestFrame::Parse { style, min_prec } => step_parse_test(parser, style, min_prec),
        TestFrame::FinishUnary { op } => parser_arith::finish_unary(parser, op),
        TestFrame::AfterLhs { style, min_prec } => step_test_after_lhs(parser, style, min_prec),
        TestFrame::FinishBinary {
            lhs,
            op,
            style,
            min_prec,
        } => {
            let rhs = parser.pop_value()?;
            let bin = parser_arith::build_binary(parser, lhs, op, rhs)?;
            parser.values.push(bin);
            parser
                .frames
                .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
            Ok(())
        }
        TestFrame::FinishParen { open_start, style } => {
            if skip_test_ws(parser, style) == Flag::Raised {
                parser.frames.push(ParseFrame::Test(TestFrame::FinishParen {
                    open_start,
                    style,
                }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            let inner = parser.pop_value()?;
            let close_end = if parser.peek() == b')' {
                let start = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                let end = parser.pos_u32();
                parser.emit_tok(Token::RParen, Field::None, start, end);
                end
            } else if style == TestStyle::SingleBracket
                && parser.starts_with(b"\\)") == Flag::Raised
            {
                let start = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(2_usize);
                let end = parser.pos_u32();
                parser.emit_tok(Token::RParen, Field::None, start, end);
                end
            } else {
                return Err(parser.syntax_err_here());
            };
            let pnode = parser.alloc_node(Node::ParenthesizedExpression, open_start, close_end)?;
            parser.append_child(pnode, inner, Field::None)?;
            parser.values.push(pnode);
            Ok(())
        }
    }
}

/// Whether `parser.pos` sits at the closing delimiter of `[ ... ]` or `[[ ... ]]`.
fn at_test_stop(parser: &BashParser<'_, '_>, style: TestStyle) -> Flag {
    if parser.at_eof() == Flag::Raised {
        return Flag::Raised;
    }
    let hit = match style {
        TestStyle::SingleBracket => {
            (parser.peek() == b']' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised)
                || parser.starts_with(b"\\)") == Flag::Raised
                || parser.peek() == b')'
                || parser.peek() == b'\n'
        }
        TestStyle::DoubleBracket => {
            parser.starts_with(b"]]") == Flag::Raised || parser.peek() == b')'
        }
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Skip whitespace appropriate for `style`, returning `Flag::Raised` if paused for heredocs.
fn skip_test_ws(parser: &mut BashParser<'_, '_>, style: TestStyle) -> Flag {
    if style == TestStyle::DoubleBracket {
        parser.skip_ws_and_newlines_or_pause()
    } else {
        parser.skip_hspace();
        Flag::Lowered
    }
}

/// Parse one test primary or unary expression inside `[ ... ]` or `[[ ... ]]`.
fn step_parse_test(
    parser: &mut BashParser<'_, '_>,
    style: TestStyle,
    min_prec: u8,
) -> Result<(), ParseFailure> {
    if skip_test_ws(parser, style) == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Test(TestFrame::Parse { style, min_prec }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() == b'!' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::Bang, Field::Operator, start, end);
        parser
            .frames
            .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
        parser.frames.push(ParseFrame::Test(TestFrame::FinishUnary {
            op: ExprUnaryOp::Tok {
                kind: Token::Bang,
                start,
                end,
            },
        }));
        parser.frames.push(ParseFrame::Test(TestFrame::Parse {
            style,
            min_prec: 4_u8,
        }));
        return Ok(());
    }
    if parser.peek() == b'('
        || (style == TestStyle::SingleBracket && parser.starts_with(b"\\(") == Flag::Raised)
    {
        let start = parser.pos_u32();
        let len = if parser.peek() == b'\\' {
            2_usize
        } else {
            1_usize
        };
        parser.pos = parser.pos.saturating_add(len);
        parser.emit_tok(Token::LParen, Field::None, start, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
        parser.frames.push(ParseFrame::Test(TestFrame::FinishParen {
            open_start: start,
            style,
        }));
        parser.frames.push(ParseFrame::Test(TestFrame::Parse {
            style,
            min_prec: 1_u8,
        }));
        return Ok(());
    }
    if let UnaryTestOp::Found(len) = peek_unary_test_op(parser, style) {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(len);
        let end = parser.pos_u32();
        let op_node = parser.alloc_node(Node::TestOperator, start, end)?;
        parser
            .frames
            .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
        parser.frames.push(ParseFrame::Test(TestFrame::FinishUnary {
            op: ExprUnaryOp::TestOp {
                node: op_node,
                start,
                end,
            },
        }));
        parser.frames.push(ParseFrame::Test(TestFrame::Parse {
            style,
            min_prec: 6_u8,
        }));
        return Ok(());
    }
    let context = if style == TestStyle::DoubleBracket {
        WordContext::DoubleTest
    } else {
        WordContext::SingleTest
    };
    parser
        .frames
        .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::ParseWord { context }));
    Ok(())
}

/// Check for binary test operators after LHS.
fn step_test_after_lhs(
    parser: &mut BashParser<'_, '_>,
    style: TestStyle,
    min_prec: u8,
) -> Result<(), ParseFailure> {
    if skip_test_ws(parser, style) == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Test(TestFrame::AfterLhs { style, min_prec }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    let lhs = parser.pop_value()?;
    if at_test_stop(parser, style) == Flag::Raised {
        parser.values.push(lhs);
        return Ok(());
    }
    let TestOpMatch::Found { op, len, prec } = peek_test_binop(parser, style) else {
        parser.values.push(lhs);
        return Ok(());
    };
    if prec < min_prec {
        parser.values.push(lhs);
        return Ok(());
    }
    let op_s = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(len);
    let op_e = parser.pos_u32();
    let is_regex_op = matches!(op, TestOpKind::Tok(Token::EqTilde));
    let bin_op = match op {
        TestOpKind::Tok(kind) => {
            parser.emit_tok(kind, Field::Operator, op_s, op_e);
            ExprBinOp::Tok {
                kind,
                start: op_s,
                end: op_e,
            }
        }
        TestOpKind::TestOperator => {
            let op_node = parser.alloc_node(Node::TestOperator, op_s, op_e)?;
            ExprBinOp::TestOp {
                node: op_node,
                start: op_s,
                end: op_e,
            }
        }
    };
    parser
        .frames
        .push(ParseFrame::Test(TestFrame::FinishBinary {
            lhs,
            op: bin_op,
            style,
            min_prec,
        }));
    if is_regex_op {
        if skip_test_ws(parser, style) == Flag::Raised {
            parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        }
        return parse_regex_rhs(parser);
    }
    parser.frames.push(ParseFrame::Test(TestFrame::Parse {
        style,
        min_prec: prec.saturating_add(1_u8),
    }));
    Ok(())
}

/// Check if a quoted regex RHS ends immediately at whitespace or test delimiter.
fn is_standalone_quoted_regex(parser: &BashParser<'_, '_>, quote: u8) -> Flag {
    let mut scan = parser.pos.saturating_add(1_usize);
    while scan < parser.bytes.len() {
        let byte = parser.bytes.get(scan).copied().unwrap_or(0_u8);
        if quote == b'"' && byte == b'\\' {
            scan = scan.saturating_add(2_usize);
            continue;
        }
        if byte == quote {
            let next = scan.saturating_add(1_usize);
            let after = parser.bytes.get(next).copied().unwrap_or(0_u8);
            let is_end = after == 0_u8
                || matches!(after, b' ' | b'\t' | b'\n' | b'\r' | b';' | b')')
                || parser.bytes.get(next..next.saturating_add(2_usize)) == Some(b"]]")
                || parser.bytes.get(next..next.saturating_add(2_usize)) == Some(b"&&")
                || parser.bytes.get(next..next.saturating_add(2_usize)) == Some(b"||");
            return if is_end { Flag::Raised } else { Flag::Lowered };
        }
        scan = scan.saturating_add(1_usize);
    }
    Flag::Lowered
}

/// Parse the RHS of `=~`: standalone quoted `String`/`RawString` or unquoted/mixed `Node::Regex`.
fn parse_regex_rhs(parser: &mut BashParser<'_, '_>) -> Result<(), ParseFailure> {
    if parser.peek() == b'"' && is_standalone_quoted_regex(parser, b'"') == Flag::Raised {
        return parser_word::start_double_string(parser);
    }
    if parser.peek() == b'\'' && is_standalone_quoted_regex(parser, b'\'') == Flag::Raised {
        let raw_str = parser_word::scan_raw_string(parser)?;
        parser.values.push(raw_str);
        return Ok(());
    }
    let start = parser.pos_u32();
    advance_regex_rhs(parser);
    let end = parser.pos_u32();
    if end == start {
        return Err(parser.syntax_err_here());
    }
    let reg = parser.alloc_node(Node::Regex, start, end)?;
    parser.values.push(reg);
    Ok(())
}

/// Advance `parser.pos` across an unquoted or mixed-quote `=~` regex RHS.
fn advance_regex_rhs(parser: &mut BashParser<'_, '_>) {
    let mut paren_depth = 0_usize;
    let mut bracket_depth = 0_usize;
    while parser.pos < parser.bytes.len() {
        let byte = parser.peek();
        if byte == b'\\' && parser.pos.saturating_add(1_usize) < parser.bytes.len() {
            parser.pos = parser.pos.saturating_add(2_usize);
        } else if bracket_depth == 0_usize && byte == b'\'' {
            parser.pos = parser.pos.saturating_add(1_usize);
            while parser.pos < parser.bytes.len() && parser.peek() != b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            if parser.peek() == b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
        } else if bracket_depth == 0_usize && byte == b'"' {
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
            }
        } else if paren_depth == 0_usize
            && bracket_depth == 0_usize
            && (matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b';' | b')')
                || parser.starts_with(b"]]") == Flag::Raised
                || parser.starts_with(b"&&") == Flag::Raised
                || parser.starts_with(b"||") == Flag::Raised)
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
            parser.pos = parser.pos.saturating_add(1_usize);
        }
    }
}

/// Result of checking for a unary test operator like `-f`, `-z`, `-n`.
enum UnaryTestOp {
    /// Not a unary test operator.
    None,
    /// Matched unary test operator of `usize` bytes.
    Found(usize),
}

/// Peek a unary test flag (`-a`..`-z`, `-G`, `-L`, `-N`, `-O`, `-R`, `-S`) followed by an operand.
fn peek_unary_test_op(parser: &BashParser<'_, '_>, style: TestStyle) -> UnaryTestOp {
    if parser.peek() != b'-' {
        return UnaryTestOp::None;
    }
    let ch = parser.peek_at(1_usize);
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
    if !is_unary_letter || !matches!(parser.peek_at(2_usize), b' ' | b'\t') {
        return UnaryTestOp::None;
    }
    let mut scan = parser.pos.saturating_add(2_usize);
    while matches!(parser.bytes.get(scan), Some(b' ' | b'\t')) {
        scan = scan.saturating_add(1_usize);
    }
    let after = parser.bytes.get(scan).copied().unwrap_or(0_u8);
    if after == 0_u8
        || (style == TestStyle::SingleBracket && after == b']')
        || (style == TestStyle::DoubleBracket
            && parser.bytes.get(scan..scan.saturating_add(2_usize)) == Some(b"]]"))
        || matches!(after, b'=' | b'!')
    {
        return UnaryTestOp::None;
    }
    UnaryTestOp::Found(2_usize)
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
    /// No binary test operator at `parser.pos`.
    None,
    /// Matched operator.
    Found {
        /// Operator kind.
        op: TestOpKind,
        /// Byte length.
        len: usize,
        /// Precedence level.
        prec: u8,
    },
}

/// Peek a binary test operator at `parser.pos`.
fn peek_test_binop(parser: &BashParser<'_, '_>, style: TestStyle) -> TestOpMatch {
    if parser.starts_with(b"||") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::OrOr), 2_usize, 2_u8);
    }
    if parser.starts_with(b"&&") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::AndAnd), 2_usize, 3_u8);
    }
    if style == TestStyle::SingleBracket && parser.peek_keyword(b"-o") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::TestOr), 2_usize, 2_u8);
    }
    if style == TestStyle::SingleBracket && parser.peek_keyword(b"-a") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::TestAnd), 2_usize, 3_u8);
    }
    if parser.starts_with(b"=~") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::EqTilde), 2_usize, 5_u8);
    }
    if parser.starts_with(b"==") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::EqEq), 2_usize, 5_u8);
    }
    if parser.starts_with(b"!=") == Flag::Raised {
        return test_op(TestOpKind::Tok(Token::NotEq), 2_usize, 5_u8);
    }
    if parser.peek() == b'=' {
        return test_op(TestOpKind::Tok(Token::Eq), 1_usize, 5_u8);
    }
    if parser.peek() == b'<'
        || (style == TestStyle::SingleBracket && parser.starts_with(b"\\<") == Flag::Raised)
    {
        let len = if parser.peek() == b'\\' {
            2_usize
        } else {
            1_usize
        };
        return test_op(TestOpKind::Tok(Token::Lt), len, 5_u8);
    }
    if parser.peek() == b'>'
        || (style == TestStyle::SingleBracket && parser.starts_with(b"\\>") == Flag::Raised)
    {
        let len = if parser.peek() == b'\\' {
            2_usize
        } else {
            1_usize
        };
        return test_op(TestOpKind::Tok(Token::Gt), len, 5_u8);
    }
    if parser.peek() == b'-' {
        const OLDER_THAN_OP: [u8; 3] = [b'-', b'o', b't'];
        let ops: &[&[u8]] = &[
            b"-eq",
            b"-ne",
            b"-lt",
            b"-le",
            b"-gt",
            b"-ge",
            b"-ef",
            b"-nt",
            &OLDER_THAN_OP,
        ];
        for &kw in ops {
            if parser.peek_keyword(kw) == Flag::Raised {
                return test_op(TestOpKind::TestOperator, kw.len(), 5_u8);
            }
        }
    }
    TestOpMatch::None
}

/// Helper constructing a `TestOpMatch::Found` compactly.
#[inline]
const fn test_op(op: TestOpKind, len: usize, prec: u8) -> TestOpMatch {
    TestOpMatch::Found { op, len, prec }
}
