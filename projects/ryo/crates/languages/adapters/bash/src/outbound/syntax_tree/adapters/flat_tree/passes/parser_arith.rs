//! Strictly iterative precedence-climbing parser for Bash arithmetic expressions.

use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, is_ident_cont, is_ident_start};
use super::parser_frames::{
    ArithFrame, ArithStop, CmdFrame, ExprBinOp, ExprUnaryOp, ParseFrame, WordFrame,
};
use super::parser_word;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Dispatch all arithmetic expression continuation frames exhaustively.
pub(super) fn step_arith(
    parser: &mut BashParser<'_, '_>,
    frame: ArithFrame,
) -> Result<(), ParseFailure> {
    match frame {
        ArithFrame::Parse { stop, min_prec } => step_parse_arith(parser, stop, min_prec),
        ArithFrame::FinishUnary { op } => finish_unary(parser, op),
        ArithFrame::AfterLhs { stop, min_prec } => step_arith_after_lhs(parser, stop, min_prec),
        ArithFrame::FinishBinary {
            lhs,
            op,
            stop,
            min_prec,
        } => {
            let rhs = parser.pop_value()?;
            let bin = build_binary(parser, lhs, op, rhs)?;
            parser.values.push(bin);
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            Ok(())
        }
        ArithFrame::TernaryColon {
            cond,
            stop,
            min_prec,
        } => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Arith(ArithFrame::TernaryColon {
                        cond,
                        stop,
                        min_prec,
                    }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            let cons = parser.pop_value()?;
            if parser.peek() != b':' {
                return Err(parser.syntax_err_here());
            }
            let cs = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            parser.emit_tok(Token::Colon, Field::None, cs, parser.pos_u32());
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::TernaryFinish {
                    cond,
                    cons,
                    stop,
                    min_prec,
                }));
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop,
                min_prec: 2_u8,
            }));
            Ok(())
        }
        ArithFrame::TernaryFinish {
            cond,
            cons,
            stop,
            min_prec,
        } => {
            let alt = parser.pop_value()?;
            let c_start = parser.node_start(cond)?;
            let a_end = parser.node_end(alt)?;
            let tern = parser.alloc_node(Node::TernaryExpression, c_start, a_end)?;
            parser.append_child(tern, cond, Field::Condition)?;
            parser.append_child(tern, cons, Field::Consequence)?;
            parser.append_child(tern, alt, Field::Alternative)?;
            parser.values.push(tern);
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            Ok(())
        }
        ArithFrame::FinishParen { open_start } => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Arith(ArithFrame::FinishParen { open_start }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            let inner = parser.pop_value()?;
            if parser.peek() != b')' {
                return Err(parser.syntax_err_here());
            }
            let rs = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let re = parser.pos_u32();
            parser.emit_tok(Token::RParen, Field::None, rs, re);
            let pnode = parser.alloc_node(Node::ParenthesizedExpression, open_start, re)?;
            parser.append_child(pnode, inner, Field::None)?;
            parser.values.push(pnode);
            Ok(())
        }
    }
}

/// Build a `Node::UnaryExpression` from `op` and the top of `parser.values`.
pub(super) fn finish_unary(
    parser: &mut BashParser<'_, '_>,
    op: ExprUnaryOp,
) -> Result<(), ParseFailure> {
    let inner = parser.pop_value()?;
    let i_end = parser.node_end(inner)?;
    match op {
        ExprUnaryOp::Tok { kind, start, end } => {
            let unary = parser.alloc_node(Node::UnaryExpression, start, i_end)?;
            parser.set_op(
                unary,
                OpToken::Tok {
                    kind,
                    field: Field::Operator,
                    start,
                    end,
                },
            )?;
            parser.append_child(unary, inner, Field::None)?;
            parser.values.push(unary);
        }
        ExprUnaryOp::TestOp { node, start, end } => {
            let unary = parser.alloc_node(Node::UnaryExpression, start, i_end)?;
            parser.set_op(unary, OpToken::TestOp { start, end })?;
            parser.append_child(unary, node, Field::Operator)?;
            parser.append_child(unary, inner, Field::None)?;
            parser.values.push(unary);
        }
    }
    Ok(())
}

/// Build a `Node::BinaryExpression` from `lhs`, `op`, and `rhs`.
pub(super) fn build_binary(
    parser: &mut BashParser<'_, '_>,
    lhs: u32,
    op: ExprBinOp,
    rhs: u32,
) -> Result<u32, ParseFailure> {
    let l_start = parser.node_start(lhs)?;
    let r_end = parser.node_end(rhs)?;
    let bin = parser.alloc_node(Node::BinaryExpression, l_start, r_end)?;
    parser.append_child(bin, lhs, Field::Left)?;
    match op {
        ExprBinOp::Tok { kind, start, end } => {
            parser.set_op(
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
            parser.set_op(bin, OpToken::TestOp { start, end })?;
            parser.append_child(bin, node, Field::Operator)?;
        }
    }
    parser.append_child(bin, rhs, Field::Right)?;
    Ok(bin)
}

/// Whether `parser.pos` sits at the arithmetic stop delimiter.
fn at_arith_stop(parser: &BashParser<'_, '_>, stop: ArithStop) -> Flag {
    if parser.at_eof() == Flag::Raised {
        return Flag::Raised;
    }
    let hit = match stop {
        ArithStop::DoubleRParen => {
            parser.starts_with(b"))") == Flag::Raised || parser.peek() == b','
        }
        ArithStop::RBracket => parser.peek() == b']',
        ArithStop::CForSemiOrClose => {
            parser.peek() == b';'
                || parser.starts_with(b"))") == Flag::Raised
                || parser.peek() == b','
        }
        ArithStop::ExpansionColonOrBrace => parser.peek() == b':' || parser.peek() == b'}',
        ArithStop::RParen => parser.peek() == b')',
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Parse one arithmetic primary or unary expression, then continue with `ArithFrame::AfterLhs`.
fn step_parse_arith(
    parser: &mut BashParser<'_, '_>,
    stop: ArithStop,
    min_prec: u8,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::Parse { stop, min_prec }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.starts_with(b"++") == Flag::Raised || parser.starts_with(b"--") == Flag::Raised {
        let start = parser.pos_u32();
        let kind = if parser.peek() == b'+' {
            Token::DoublePlus
        } else {
            Token::DoubleMinus
        };
        parser.pos = parser.pos.saturating_add(2_usize);
        let end = parser.pos_u32();
        parser.emit_tok(kind, Field::Operator, start, end);
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::FinishUnary {
                op: ExprUnaryOp::Tok { kind, start, end },
            }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop,
            min_prec: 15_u8,
        }));
        return Ok(());
    }
    if matches!(parser.peek(), b'+' | b'-' | b'~' | b'!') && parser.peek_at(1_usize) != b'=' {
        let start = parser.pos_u32();
        let kind = match parser.peek() {
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'~' => Token::Tilde,
            _ => Token::Bang,
        };
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(kind, Field::Operator, start, end);
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::FinishUnary {
                op: ExprUnaryOp::Tok { kind, start, end },
            }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop,
            min_prec: 14_u8,
        }));
        return Ok(());
    }
    if parser.peek() == b'(' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::LParen, Field::None, start, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::FinishParen {
                open_start: start,
            }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop: ArithStop::RParen,
            min_prec: 1_u8,
        }));
        return Ok(());
    }
    parse_arith_atom(parser, stop, min_prec)
}

/// Parse an arithmetic primary atom (expansion, string, number, variable, or subscript).
fn parse_arith_atom(
    parser: &mut BashParser<'_, '_>,
    stop: ArithStop,
    min_prec: u8,
) -> Result<(), ParseFailure> {
    if parser.peek() == b'$' {
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return parser_word::start_dollar_construct(parser);
    }
    if parser.peek() == b'`' {
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return parser_word::start_backtick(parser);
    }
    if parser.peek() == b'"' {
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return parser_word::start_double_string(parser);
    }
    if parser.peek() == b'\'' {
        let raw_str = parser_word::scan_raw_string(parser)?;
        parser.values.push(raw_str);
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return Ok(());
    }
    if parser.peek().is_ascii_digit() {
        let start = parser.pos_u32();
        while parser.pos < parser.bytes.len()
            && (parser.peek().is_ascii_alphanumeric()
                || matches!(parser.peek(), b'#' | b'_' | b'@'))
        {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
        if parser.peek() == b'$' {
            let num = parser.alloc_node(Node::Number, start, parser.pos_u32())?;
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            parser
                .frames
                .push(ParseFrame::Word(WordFrame::FinishWrappedChild {
                    outer_node: num,
                }));
            return parser_word::start_dollar_construct(parser);
        }
        let end = parser.pos_u32();
        let num = parser.alloc_node(Node::Number, start, end)?;
        parser.values.push(num);
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return Ok(());
    }
    if is_ident_start(parser.peek()) == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        while parser.pos < parser.bytes.len() && is_ident_cont(parser.peek()) == Flag::Raised {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
        let end = parser.pos_u32();
        let var = parser.alloc_node(Node::VariableName, start, end)?;
        if parser.peek() == b'[' {
            let lb_s = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let lb_e = parser.pos_u32();
            parser.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
            let sub = parser.alloc_node(Node::Subscript, start, lb_e)?;
            parser.append_child(sub, var, Field::Name)?;
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::FinishSubscript { sub_node: sub }));
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::RBracket,
                min_prec: 1_u8,
            }));
            return Ok(());
        }
        parser.values.push(var);
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        return Ok(());
    }
    Err(parser.syntax_err_here())
}

/// Check for postfix `++`/`--`, ternary `? :`, or binary arithmetic operators after LHS.
fn step_arith_after_lhs(
    parser: &mut BashParser<'_, '_>,
    stop: ArithStop,
    min_prec: u8,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    let mut lhs = parser.pop_value()?;
    if parser.starts_with(b"++") == Flag::Raised || parser.starts_with(b"--") == Flag::Raised {
        let op_s = parser.pos_u32();
        let kind = if parser.peek() == b'+' {
            Token::DoublePlus
        } else {
            Token::DoubleMinus
        };
        parser.pos = parser.pos.saturating_add(2_usize);
        let op_e = parser.pos_u32();
        parser.emit_tok(kind, Field::Operator, op_s, op_e);
        let l_start = parser.node_start(lhs)?;
        let post = parser.alloc_node(Node::PostfixExpression, l_start, op_e)?;
        parser.set_op(
            post,
            OpToken::Tok {
                kind,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        parser.append_child(post, lhs, Field::None)?;
        lhs = post;
        if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
            parser.values.push(lhs);
            parser
                .frames
                .push(ParseFrame::Arith(ArithFrame::AfterLhs { stop, min_prec }));
            parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
    }
    if at_arith_stop(parser, stop) == Flag::Raised {
        parser.values.push(lhs);
        return Ok(());
    }
    if parser.peek() == b'?' && min_prec <= 2_u8 {
        let qs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Question, Field::None, qs, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Arith(ArithFrame::TernaryColon {
                cond: lhs,
                stop,
                min_prec,
            }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop,
            min_prec: 1_u8,
        }));
        return Ok(());
    }
    let ArithOpMatch::Found {
        kind,
        len,
        prec,
        assoc,
    } = peek_arith_binop(parser)
    else {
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
    parser.emit_tok(kind, Field::Operator, op_s, op_e);
    let rhs_prec = match assoc {
        ArithAssoc::Right => prec,
        ArithAssoc::Left => prec.saturating_add(1_u8),
    };
    parser
        .frames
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
    parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
        stop,
        min_prec: rhs_prec,
    }));
    Ok(())
}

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
    /// No binary arithmetic operator at `parser.pos`.
    None,
    /// Matched operator.
    Found {
        /// Vocabulary token kind.
        kind: Token,
        /// Byte length (`1..=3`).
        len: usize,
        /// Precedence level (`1..=13`).
        prec: u8,
        /// Operator associativity.
        assoc: ArithAssoc,
    },
}

/// Peek a binary arithmetic operator at `parser.pos`.
fn peek_arith_binop(parser: &BashParser<'_, '_>) -> ArithOpMatch {
    let first = parser.peek();
    let second = parser.peek_at(1_usize);
    let third = parser.peek_at(2_usize);
    if first == b'*' && second == b'*' && third == b'=' {
        return arith_op(Token::DoubleStarEq, 3_usize, 1_u8, ArithAssoc::Right);
    }
    if first == b'<' && second == b'<' && third == b'=' {
        return arith_op(Token::ShlEq, 3_usize, 1_u8, ArithAssoc::Right);
    }
    if first == b'>' && second == b'>' && third == b'=' {
        return arith_op(Token::ShrEq, 3_usize, 1_u8, ArithAssoc::Right);
    }
    match (first, second) {
        (b'+', b'=') => arith_op(Token::PlusEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'-', b'=') => arith_op(Token::MinusEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'*', b'=') => arith_op(Token::StarEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'/', b'=') => arith_op(Token::SlashEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'%', b'=') => arith_op(Token::PercentEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'&', b'=') => arith_op(Token::AmpEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'|', b'=') => arith_op(Token::PipeEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'^', b'=') => arith_op(Token::CaretEq, 2_usize, 1_u8, ArithAssoc::Right),
        (b'|', b'|') => arith_op(Token::OrOr, 2_usize, 3_u8, ArithAssoc::Left),
        (b'&', b'&') => arith_op(Token::AndAnd, 2_usize, 4_u8, ArithAssoc::Left),
        (b'=', b'=') => arith_op(Token::EqEq, 2_usize, 8_u8, ArithAssoc::Left),
        (b'!', b'=') => arith_op(Token::NotEq, 2_usize, 8_u8, ArithAssoc::Left),
        (b'<', b'=') => arith_op(Token::Le, 2_usize, 9_u8, ArithAssoc::Left),
        (b'>', b'=') => arith_op(Token::Ge, 2_usize, 9_u8, ArithAssoc::Left),
        (b'<', b'<') => arith_op(Token::Shl, 2_usize, 10_u8, ArithAssoc::Left),
        (b'>', b'>') => arith_op(Token::Shr, 2_usize, 10_u8, ArithAssoc::Left),
        (b'*', b'*') => arith_op(Token::DoubleStar, 2_usize, 13_u8, ArithAssoc::Right),
        _ => match first {
            b'=' => arith_op(Token::Eq, 1_usize, 1_u8, ArithAssoc::Right),
            b'|' => arith_op(Token::Pipe, 1_usize, 5_u8, ArithAssoc::Left),
            b'^' => arith_op(Token::Caret, 1_usize, 6_u8, ArithAssoc::Left),
            b'&' => arith_op(Token::Amp, 1_usize, 7_u8, ArithAssoc::Left),
            b'<' => arith_op(Token::Lt, 1_usize, 9_u8, ArithAssoc::Left),
            b'>' => arith_op(Token::Gt, 1_usize, 9_u8, ArithAssoc::Left),
            b'+' => arith_op(Token::Plus, 1_usize, 11_u8, ArithAssoc::Left),
            b'-' => arith_op(Token::Minus, 1_usize, 11_u8, ArithAssoc::Left),
            b'*' => arith_op(Token::Star, 1_usize, 12_u8, ArithAssoc::Left),
            b'/' => arith_op(Token::Slash, 1_usize, 12_u8, ArithAssoc::Left),
            b'%' => arith_op(Token::Percent, 1_usize, 12_u8, ArithAssoc::Left),
            _ => ArithOpMatch::None,
        },
    }
}

/// Helper constructing an `ArithOpMatch::Found` compactly.
#[inline]
const fn arith_op(kind: Token, len: usize, prec: u8, assoc: ArithAssoc) -> ArithOpMatch {
    ArithOpMatch::Found {
        kind,
        len,
        prec,
        assoc,
    }
}

/// Advance past one quoted, `$()`, `${}`, or word/number atom during `is_arith_command_at`.
fn skip_arith_probe_atom(bytes: &[u8], start: usize, byte: u8) -> usize {
    match byte {
        b'\'' | b'"' => skip_quoted_in_arith_probe(bytes, start, byte),
        b'$' if bytes.get(start.saturating_add(1_usize)) == Some(&b'(') => {
            skip_balanced_in_arith_probe(bytes, start.saturating_add(2_usize), b'(', b')')
        }
        b'$' if bytes.get(start.saturating_add(1_usize)) == Some(&b'{') => {
            skip_balanced_in_arith_probe(bytes, start.saturating_add(2_usize), b'{', b'}')
        }
        _ => {
            let mut scan = start;
            while scan < bytes.len()
                && (bytes
                    .get(scan)
                    .copied()
                    .unwrap_or(0_u8)
                    .is_ascii_alphanumeric()
                    || matches!(bytes.get(scan), Some(b'_' | b'#' | b'@')))
            {
                scan = scan.saturating_add(1_usize);
            }
            scan
        }
    }
}

/// Decide in amortized O(1) (total O(N)) whether `((` at `parser.pos` is an arithmetic command.
///
/// Accepts multiline arithmetic expressions (`(( x = 1 +\n 2 ))`) while rejecting nested
/// subshells containing `;`, command-argument whitespace runs (`(( echo hi ))`), or unmatched `)`.
pub(super) fn is_arith_command_at(parser: &mut BashParser<'_, '_>) -> Flag {
    if parser.pos < parser.non_arith_paren_until {
        return Flag::Lowered;
    }
    let mut scan = parser.pos.saturating_add(2_usize);
    let mut inner_depth = 0_usize;
    let mut last_was_word = Flag::Lowered;
    let mut saw_space_after_word = Flag::Lowered;
    while scan < parser.bytes.len() {
        let byte = parser.bytes.get(scan).copied().unwrap_or(0_u8);
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                if last_was_word == Flag::Raised {
                    saw_space_after_word = Flag::Raised;
                }
                scan = scan.saturating_add(1_usize);
            }
            b';' => {
                mark_non_arith_run(parser);
                return Flag::Lowered;
            }
            b'[' if last_was_word == Flag::Lowered => {
                mark_non_arith_run(parser);
                return Flag::Lowered;
            }
            b'\\' => scan = scan.saturating_add(2_usize),
            b'\'' | b'"' => {
                if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                    mark_non_arith_run(parser);
                    return Flag::Lowered;
                }
                scan = skip_arith_probe_atom(parser.bytes, scan, byte);
                last_was_word = Flag::Raised;
                saw_space_after_word = Flag::Lowered;
            }
            b'$' if matches!(
                parser.bytes.get(scan.saturating_add(1_usize)),
                Some(b'(' | b'{')
            ) =>
            {
                if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                    mark_non_arith_run(parser);
                    return Flag::Lowered;
                }
                scan = skip_arith_probe_atom(parser.bytes, scan, byte);
                last_was_word = Flag::Raised;
                saw_space_after_word = Flag::Lowered;
            }
            b'(' => {
                inner_depth = inner_depth.saturating_add(1_usize);
                scan = scan.saturating_add(1_usize);
                last_was_word = Flag::Lowered;
                saw_space_after_word = Flag::Lowered;
            }
            b')' => {
                if inner_depth == 0_usize {
                    if parser.bytes.get(scan.saturating_add(1_usize)) == Some(&b')') {
                        return Flag::Raised;
                    }
                    mark_non_arith_run(parser);
                    return Flag::Lowered;
                }
                inner_depth = inner_depth.saturating_sub(1_usize);
                scan = scan.saturating_add(1_usize);
                last_was_word = Flag::Raised;
                saw_space_after_word = Flag::Lowered;
            }
            _ if byte.is_ascii_alphanumeric() || byte == b'_' => {
                if last_was_word == Flag::Raised && saw_space_after_word == Flag::Raised {
                    mark_non_arith_run(parser);
                    return Flag::Lowered;
                }
                scan = skip_arith_probe_atom(parser.bytes, scan, byte);
                last_was_word = Flag::Raised;
                saw_space_after_word = Flag::Lowered;
            }
            _ => {
                last_was_word = Flag::Lowered;
                saw_space_after_word = Flag::Lowered;
                scan = scan.saturating_add(1_usize);
            }
        }
    }
    mark_non_arith_run(parser);
    Flag::Lowered
}

/// Advance past a single- or double-quoted literal during `is_arith_command_at` lookahead.
fn skip_quoted_in_arith_probe(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut scan = start.saturating_add(1_usize);
    while scan < bytes.len() && bytes.get(scan) != Some(&quote) {
        if quote == b'"' && bytes.get(scan) == Some(&b'\\') {
            scan = scan.saturating_add(2_usize);
        } else {
            scan = scan.saturating_add(1_usize);
        }
    }
    scan.saturating_add(1_usize)
}

/// Advance past a balanced `$(...)` or `${...}` substitution during `is_arith_command_at`.
fn skip_balanced_in_arith_probe(bytes: &[u8], start: usize, open: u8, close: u8) -> usize {
    let mut scan = start;
    let mut depth = 1_usize;
    while scan < bytes.len() && depth > 0_usize {
        let byte = bytes.get(scan).copied().unwrap_or(0_u8);
        if byte == b'\\' {
            scan = scan.saturating_add(2_usize);
        } else if byte == b'\'' || byte == b'"' {
            scan = skip_quoted_in_arith_probe(bytes, scan, byte);
        } else if byte == open {
            depth = depth.saturating_add(1_usize);
            scan = scan.saturating_add(1_usize);
        } else if byte == close {
            depth = depth.saturating_sub(1_usize);
            scan = scan.saturating_add(1_usize);
        } else {
            scan = scan.saturating_add(1_usize);
        }
    }
    scan
}

/// Memoize the entire contiguous leading `(` run starting at `parser.pos` as non-arithmetic subshells.
fn mark_non_arith_run(parser: &mut BashParser<'_, '_>) {
    let mut end = parser.pos;
    while parser.bytes.get(end) == Some(&b'(') {
        end = end.saturating_add(1_usize);
    }
    parser.non_arith_paren_until = parser.non_arith_paren_until.max(end);
}
