//! Iterative parsing of Bash compound commands (`if`, `while`, `function`, `{ }`, `(( ))`, `( )`, `[ ]`, `[[ ]]`).

use super::super::constants::NONE_NODE;
use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, is_kw_boundary};
use super::parser_arith;
use super::parser_case_for;
use super::parser_cmd::is_func_def_after;
use super::parser_frames::{
    ArithFrame, ArithStop, CasePhase, CmdFrame, CompoundFrame, ParseFrame, StmtListReq, StmtStop,
    TestFrame, TestStyle, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Try to start a compound command or function definition at `parser.pos`.
pub(super) fn try_start_compound(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    if parser.peek_keyword(b"if") == Flag::Raised {
        return start_if(parser, stop);
    }
    if parser.peek_keyword(b"while") == Flag::Raised
        || parser.peek_keyword(b"until") == Flag::Raised
    {
        return start_while(parser, stop);
    }
    if parser.peek_keyword(b"for") == Flag::Raised || parser.peek_keyword(b"select") == Flag::Raised
    {
        return parser_case_for::start_for_or_select(parser, stop);
    }
    if parser.peek_keyword(b"case") == Flag::Raised {
        return start_case(parser, stop);
    }
    if parser.peek_keyword(b"function") == Flag::Raised {
        return start_function_with_kw(parser, stop);
    }
    if parser.peek() == b'{' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        return start_brace_group(parser, stop);
    }
    if parser.starts_with(b"((") == Flag::Raised
        && parser_arith::is_arith_command_at(parser) == Flag::Raised
    {
        return start_arith_command(parser, stop);
    }
    if parser.peek() == b'(' {
        return start_subshell(parser, stop);
    }
    if parser.starts_with(b"[[") == Flag::Raised
        && is_kw_boundary(parser.peek_at(2_usize)) == Flag::Raised
    {
        return start_test_command(parser, TestStyle::DoubleBracket, stop);
    }
    if parser.peek() == b'[' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        return start_test_command(parser, TestStyle::SingleBracket, stop);
    }
    if let FuncNameLen::Found(name_len) = peek_func_def_name(parser) {
        return start_posix_function(parser, name_len, stop);
    }
    Ok(Flag::Lowered)
}

/// Start an `if ... then ... fi` statement.
fn start_if(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::KwIf, Field::None, start, end);
    let if_node = parser.alloc_node(Node::IfStatement, start, end)?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::IfAfterCond { if_node }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: if_node,
        stop: StmtStop::Then,
        field: Field::Condition,
        req: StmtListReq::NonEmpty,
        count: 0_u32,
    }));
    Ok(Flag::Raised)
}

/// Start a `while` or `until` loop statement.
fn start_while(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<Flag, ParseFailure> {
    let kw_tok = if parser.peek() == b'u' {
        Token::KwUntil
    } else {
        Token::KwWhile
    };
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(5_usize);
    let end = parser.pos_u32();
    parser.emit_tok(kw_tok, Field::None, start, end);
    let wnode = parser.alloc_node(Node::WhileStatement, start, end)?;
    parser.set_op(
        wnode,
        OpToken::Tok {
            kind: kw_tok,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
            while_node: wnode,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: wnode,
        stop: StmtStop::Do,
        field: Field::Condition,
        req: StmtListReq::NonEmpty,
        count: 0_u32,
    }));
    Ok(Flag::Raised)
}

/// Start a `case word in ... esac` statement.
fn start_case(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(4_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::KwCase, Field::None, start, end);
    let cnode = parser.alloc_node(Node::CaseStatement, start, end)?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
            case_node: cnode,
            phase: CasePhase::ExpectIn,
        }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::Normal,
    }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
    Ok(Flag::Raised)
}

/// Start a `{ ...; }` braced `CompoundStatement`.
fn start_brace_group(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::LBrace, Field::None, start, end);
    let cnode = parser.alloc_node(Node::CompoundStatement, start, end)?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishBraceGroup {
            node: cnode,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: cnode,
        stop: StmtStop::RBrace,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(Flag::Raised)
}

/// Start an arithmetic `(( expr, ... ))` `CompoundStatement`.
fn start_arith_command(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::DoubleLParen, Field::None, start, end);
    let cnode = parser.alloc_node(Node::CompoundStatement, start, end)?;
    parser.set_op(
        cnode,
        OpToken::Tok {
            kind: Token::DoubleLParen,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop {
            node: cnode,
        }));
    let paused = parser.skip_ws_and_newlines_or_pause();
    if paused == Flag::Lowered && parser.starts_with(b"))") == Flag::Lowered {
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop: ArithStop::DoubleRParen,
            min_prec: 1_u8,
        }));
    } else if paused == Flag::Raised {
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop: ArithStop::DoubleRParen,
            min_prec: 1_u8,
        }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
    } else {
        // Empty `(( ))` arithmetic command.
    }
    Ok(Flag::Raised)
}

/// Start a `( ... )` `Subshell`.
fn start_subshell(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::LParen, Field::None, start, end);
    let snode = parser.alloc_node(Node::Subshell, start, end)?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishSubshell {
            node: snode,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: snode,
        stop: StmtStop::RParen,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(Flag::Raised)
}

/// Start a `[ ... ]` or `[[ ... ]]` `TestCommand`.
fn start_test_command(
    parser: &mut BashParser<'_, '_>,
    style: TestStyle,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let (len, tok) = match style {
        TestStyle::SingleBracket => (1_usize, Token::LBracket),
        TestStyle::DoubleBracket => (2_usize, Token::DoubleLBracket),
    };
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(len);
    let end = parser.pos_u32();
    parser.emit_tok(tok, Field::None, start, end);
    let tnode = parser.alloc_node(Node::TestCommand, start, end)?;
    parser.set_op(
        tnode,
        OpToken::Tok {
            kind: tok,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishTestCommand {
            test_node: tnode,
            style,
        }));
    if style == TestStyle::SingleBracket {
        parser.skip_hspace();
        if parser.peek() == b']' {
            return Ok(Flag::Raised);
        }
    }
    parser.frames.push(ParseFrame::Test(TestFrame::Parse {
        style,
        min_prec: 1_u8,
    }));
    Ok(Flag::Raised)
}

/// Start a POSIX `name () body` function definition.
fn start_posix_function(
    parser: &mut BashParser<'_, '_>,
    name_len: usize,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(name_len);
    let name_end = parser.pos_u32();
    let name_node = parser.alloc_node(Node::Word, start, name_end)?;
    parser.skip_hspace();
    let lp_s = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    parser.emit_tok(Token::LParen, Field::None, lp_s, parser.pos_u32());
    parser.skip_hspace();
    let rp_s = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let rp_e = parser.pos_u32();
    parser.emit_tok(Token::RParen, Field::None, rp_s, rp_e);
    let fn_node = parser.alloc_node(Node::FunctionDefinition, start, rp_e)?;
    parser.append_child(fn_node, name_node, Field::Name)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishFunction {
            fn_node,
            stop,
        }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
    Ok(Flag::Raised)
}

/// Byte length of a POSIX function name before `()`.
enum FuncNameLen {
    /// Not a function definition.
    None,
    /// Valid function name of `usize` bytes.
    Found(usize),
}

/// Peek whether `parser` starts a POSIX `name ()` function definition.
fn peek_func_def_name(parser: &BashParser<'_, '_>) -> FuncNameLen {
    let first = parser.peek();
    if !(first.is_ascii_alphabetic()
        || first == b'_'
        || first == b':'
        || first == b'-'
        || first == b'.')
    {
        return FuncNameLen::None;
    }
    let mut len = 1_usize;
    while let Some(&byte) = parser.bytes.get(parser.pos.saturating_add(len)) {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':' | b'/' | b'@') {
            len = len.saturating_add(1_usize);
        } else {
            break;
        }
    }
    if is_func_def_after(parser, len) == Flag::Raised {
        FuncNameLen::Found(len)
    } else {
        FuncNameLen::None
    }
}

/// Start `function name [()] body`.
fn start_function_with_kw(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(8_usize);
    let kw_e = parser.pos_u32();
    parser.emit_tok(Token::KwFunction, Field::None, start, kw_e);
    parser.skip_hspace();
    let name_s = parser.pos_u32();
    while parser.pos < parser.bytes.len()
        && !matches!(
            parser.peek(),
            b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b'{' | b';'
        )
    {
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let name_e = parser.pos_u32();
    if name_e == name_s {
        return Err(parser.syntax_err_here());
    }
    let name_node = parser.alloc_node(Node::Word, name_s, name_e)?;
    parser.skip_hspace();
    if parser.peek() == b'(' {
        let lp_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::LParen, Field::None, lp_s, parser.pos_u32());
        parser.skip_hspace();
        if parser.peek() != b')' {
            return Err(parser.syntax_err_here());
        }
        let rp_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::RParen, Field::None, rp_s, parser.pos_u32());
    }
    let fn_node = parser.alloc_node(Node::FunctionDefinition, start, parser.pos_u32())?;
    parser.append_child(fn_node, name_node, Field::Name)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishFunction {
            fn_node,
            stop,
        }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
    Ok(Flag::Raised)
}

/// Dispatch all compound-statement continuation frames exhaustively.
pub(super) fn step_compound(
    parser: &mut BashParser<'_, '_>,
    frame: CompoundFrame,
) -> Result<(), ParseFailure> {
    match frame {
        CompoundFrame::FinishSubshell { node } => {
            finish_delimited(parser, node, b')', Token::RParen, frame)
        }
        CompoundFrame::FinishBraceGroup { node } => {
            finish_delimited(parser, node, b'}', Token::RBrace, frame)
        }
        CompoundFrame::ArithCmdLoop { node } => step_arith_cmd_loop(parser, node),
        CompoundFrame::IfAfterCond { if_node } => step_if_after_cond(parser, if_node),
        CompoundFrame::IfAfterBody { if_node, elif_node } => {
            step_if_after_body(parser, if_node, elif_node)
        }
        CompoundFrame::ElifAfterCond { if_node, elif_node } => {
            step_elif_after_cond(parser, if_node, elif_node)
        }
        CompoundFrame::IfAfterElse { if_node, else_node } => {
            step_if_after_else(parser, if_node, else_node)
        }
        CompoundFrame::WhileAfterCond { while_node } => {
            parser_case_for::start_do_group(parser, while_node)
        }
        CompoundFrame::FinishDoGroup { do_node, loop_node } => {
            parser_case_for::step_finish_do_group(parser, do_node, loop_node)
        }
        CompoundFrame::ForLoop { for_node, phase } => {
            parser_case_for::step_for_loop(parser, for_node, phase)
        }
        CompoundFrame::ForAfterVal { for_node } => {
            parser_case_for::step_for_after_val(parser, for_node)
        }
        CompoundFrame::CForLoop { for_node, phase } => {
            parser_case_for::step_cfor_loop(parser, for_node, phase)
        }
        CompoundFrame::CForAfterPart { for_node, phase } => {
            parser_case_for::step_cfor_after(parser, for_node, phase)
        }
        CompoundFrame::CaseLoop { case_node, phase } => {
            parser_case_for::step_case_loop(parser, case_node, phase)
        }
        CompoundFrame::CaseItemAfterBody {
            case_node,
            item_node,
        } => parser_case_for::step_case_item_after_body(parser, case_node, item_node),
        CompoundFrame::CaseItemAfterPat {
            case_node,
            item_node,
        } => parser_case_for::step_case_item_after_pat(parser, case_node, item_node),
        CompoundFrame::FinishFunction { fn_node, stop } => {
            let body = parser.pop_value()?;
            let b_end = parser.node_end(body)?;
            parser.append_child(fn_node, body, Field::Body)?;
            parser.set_end(fn_node, b_end)?;
            parser.values.push(fn_node);
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
            Ok(())
        }
        CompoundFrame::FinishTestCommand { test_node, style } => {
            step_finish_test_command(parser, test_node, style)
        }
    }
}

/// Expect single-byte closing delimiter (`)` or `}`) and complete `node`.
fn finish_delimited(
    parser: &mut BashParser<'_, '_>,
    node: u32,
    expected: u8,
    tok: Token,
    retry_frame: CompoundFrame,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser.frames.push(ParseFrame::Compound(retry_frame));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() != expected {
        return Err(parser.syntax_err_here());
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(tok, Field::None, start, end);
    parser.set_end(node, end)?;
    parser.values.push(node);
    Ok(())
}

/// Continue parsing comma-separated expressions inside `(( ... ))`.
fn step_arith_cmd_loop(parser: &mut BashParser<'_, '_>, node: u32) -> Result<(), ParseFailure> {
    if let Some(expr) = parser.values.pop() {
        let e_end = parser.node_end(expr)?;
        parser.append_child(node, expr, Field::None)?;
        parser.set_end(node, e_end)?;
    }
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop { node }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() == b',' {
        let cs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Comma, Field::None, cs, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::ArithCmdLoop { node }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop: ArithStop::DoubleRParen,
            min_prec: 1_u8,
        }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        return Ok(());
    }
    if parser.starts_with(b"))") == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::DoubleRParen, Field::None, start, end);
    parser.set_end(node, end)?;
    parser.values.push(node);
    Ok(())
}

/// Expect `then` after `if` condition and push `if` body.
fn step_if_after_cond(parser: &mut BashParser<'_, '_>, if_node: u32) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterCond { if_node }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.eat_keyword(b"then", Token::KwThen) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
            if_node,
            elif_node: NONE_NODE,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: if_node,
        stop: StmtStop::ElifElseFi,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}

/// Handle `elif`, `else`, or `fi` following an `if`/`elif` body.
fn step_if_after_body(
    parser: &mut BashParser<'_, '_>,
    if_node: u32,
    elif_node: u32,
) -> Result<(), ParseFailure> {
    if elif_node != NONE_NODE {
        let e_end = parser.node_end(elif_node)?;
        parser.set_end(if_node, e_end)?;
    }
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
                if_node,
                elif_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek_keyword(b"elif") == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(4_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::KwElif, Field::None, start, end);
        let next_elif = parser.alloc_node(Node::ElifClause, start, end)?;
        parser.append_child(if_node, next_elif, Field::None)?;
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::ElifAfterCond {
                if_node,
                elif_node: next_elif,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: next_elif,
            stop: StmtStop::Then,
            field: Field::None,
            req: StmtListReq::NonEmpty,
            count: 0_u32,
        }));
        return Ok(());
    }
    if parser.peek_keyword(b"else") == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(4_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::KwElse, Field::None, start, end);
        let else_node = parser.alloc_node(Node::ElseClause, start, end)?;
        parser.append_child(if_node, else_node, Field::None)?;
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterElse {
                if_node,
                else_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: else_node,
            stop: StmtStop::Fi,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: 0_u32,
        }));
        return Ok(());
    }
    if parser.eat_keyword(b"fi", Token::KwFi) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    parser.set_end(if_node, parser.pos_u32())?;
    parser.values.push(if_node);
    Ok(())
}

/// Expect `then` after `elif` condition and push `elif` body.
fn step_elif_after_cond(
    parser: &mut BashParser<'_, '_>,
    if_node: u32,
    elif_node: u32,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::ElifAfterCond {
                if_node,
                elif_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.eat_keyword(b"then", Token::KwThen) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::IfAfterBody {
            if_node,
            elif_node,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: elif_node,
        stop: StmtStop::ElifElseFi,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}

/// Expect `fi` after `else` body.
fn step_if_after_else(
    parser: &mut BashParser<'_, '_>,
    if_node: u32,
    else_node: u32,
) -> Result<(), ParseFailure> {
    let e_end = parser.node_end(else_node)?;
    parser.set_end(if_node, e_end)?;
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::IfAfterElse {
                if_node,
                else_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.eat_keyword(b"fi", Token::KwFi) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    parser.set_end(if_node, parser.pos_u32())?;
    parser.values.push(if_node);
    Ok(())
}

/// Finish `[ ... ]` or `[[ ... ]]` expecting closing `]` or `]]`.
fn step_finish_test_command(
    parser: &mut BashParser<'_, '_>,
    test_node: u32,
    style: TestStyle,
) -> Result<(), ParseFailure> {
    if let Some(expr) = parser.values.pop() {
        let e_end = parser.node_end(expr)?;
        parser.append_child(test_node, expr, Field::None)?;
        parser.set_end(test_node, e_end)?;
    }
    match style {
        TestStyle::SingleBracket => {
            parser.skip_hspace();
            if parser.peek() != b']' {
                return Err(parser.syntax_err_here());
            }
            let start = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let end = parser.pos_u32();
            parser.emit_tok(Token::RBracket, Field::None, start, end);
            parser.set_end(test_node, end)?;
        }
        TestStyle::DoubleBracket => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Compound(CompoundFrame::FinishTestCommand {
                        test_node,
                        style,
                    }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            if parser.starts_with(b"]]") == Flag::Lowered {
                return Err(parser.syntax_err_here());
            }
            let start = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(2_usize);
            let end = parser.pos_u32();
            parser.emit_tok(Token::DoubleRBracket, Field::None, start, end);
            parser.set_end(test_node, end)?;
        }
    }
    parser.values.push(test_node);
    Ok(())
}
