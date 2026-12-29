//! Iterative parsing of Bash statement lists, `&&`/`||` lists, pipelines, and command dispatch.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, is_kw_boundary};
use super::parser_assign;
use super::parser_compound;
use super::parser_frames::{
    CmdFrame, ParseFrame, SimpleCmdKind, SimpleCmdState, StmtListReq, StmtStop,
};
use super::parser_redir;
use super::parser_simple::{self, DeclMatch};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::{Count, Flag};

/// Dispatch statement, list, pipeline, simple-command, assignment, array, and redirection frames.
pub(super) fn step_cmd(
    parser: &mut BashParser<'_, '_>,
    frame: CmdFrame,
) -> Result<(), ParseFailure> {
    match frame {
        CmdFrame::StmtList {
            parent,
            stop,
            field,
            req,
            count,
        } => step_stmt_list(parser, parent, stop, field, req, count),
        CmdFrame::StmtListAfter {
            parent,
            stop,
            field,
            count,
        } => step_stmt_list_after(parser, parent, stop, field, count),
        CmdFrame::ParseList { stop } => {
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::ListTail { stop }));
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
            Ok(())
        }
        CmdFrame::ListTail { stop } => step_list_tail(parser, stop),
        CmdFrame::ListJoin {
            lhs,
            op_tok,
            op_start,
            op_end,
            stop,
        } => step_list_join(parser, lhs, op_tok, op_start, op_end, stop),
        CmdFrame::ParsePipeline { stop } => {
            step_parse_pipeline(parser, stop);
            Ok(())
        }
        CmdFrame::PipelineTail { pipe_node, stop } => step_pipeline_tail(parser, pipe_node, stop),
        CmdFrame::ParseCommand { stop } => step_parse_command(parser, stop),
        CmdFrame::FinishNegated {
            bang_start,
            bang_end,
        } => {
            let inner = parser.pop_value()?;
            let end = parser.node_end(inner)?;
            let neg = parser.alloc_node(Node::NegatedCommand, bang_start, end.max(bang_end))?;
            parser.append_child(neg, inner, Field::None)?;
            parser.values.push(neg);
            Ok(())
        }
        CmdFrame::MaybeTrailingRedirects { stop } => step_maybe_trailing_redirects(parser, stop),
        CmdFrame::TrailingRedirectsLoop { redir_stmt, stop } => {
            step_trailing_redirects_loop(parser, redir_stmt, stop)
        }
        CmdFrame::SimpleCmdLoop(state) => parser_simple::step_simple_cmd_loop(parser, state),
        CmdFrame::SimpleCmdAfterArg(state) => {
            parser_simple::step_simple_cmd_after_arg(parser, state)
        }
        CmdFrame::FinishAssign { assign_node } => {
            let val = parser.pop_value()?;
            let v_end = parser.node_end(val)?;
            parser.append_child(assign_node, val, Field::Value)?;
            parser.set_end(assign_node, v_end)?;
            Ok(())
        }
        CmdFrame::FinishSubscript { sub_node } => step_finish_subscript(parser, sub_node),
        CmdFrame::FinishAssignSubscript {
            assign_node,
            sub_node,
            has_index,
        } => parser_assign::step_finish_assign_subscript(parser, assign_node, sub_node, has_index),
        CmdFrame::SkipWsAndNewlines => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            }
            Ok(())
        }
        CmdFrame::FlushHeredocs => {
            parser_redir::step_flush_heredocs(parser, Count(parser.heredoc_floor))
        }
        CmdFrame::ArrayLoop { arr_node } => parser_assign::step_array_loop(parser, arr_node),
        CmdFrame::ArrayAfterElem { arr_node } => {
            let elem = parser.pop_value()?;
            let e_end = parser.node_end(elem)?;
            parser.append_child(arr_node, elem, Field::None)?;
            parser.set_end(arr_node, e_end)?;
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
            Ok(())
        }
        CmdFrame::FinishRedirectDest { redir_node, field } => {
            let dest = parser.pop_value()?;
            let d_end = parser.node_end(dest)?;
            parser.append_child(redir_node, dest, field)?;
            parser.set_end(redir_node, d_end)?;
            Ok(())
        }
    }
}

/// Attach a completed statement to `parent`, eat terminators, and resume `StmtList`.
fn step_stmt_list_after(
    parser: &mut BashParser<'_, '_>,
    parent: u32,
    stop: StmtStop,
    field: Field,
    count: u32,
) -> Result<(), ParseFailure> {
    let stmt = parser.pop_value()?;
    parser.append_child(parent, stmt, field)?;
    let stmt_end = parser.node_end(stmt)?;
    parser.set_end(parent, stmt_end)?;
    let paused = eat_stmt_terminators(parser, stop);
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent,
        stop,
        field,
        req: StmtListReq::AllowEmpty,
        count,
    }));
    if paused == Flag::Raised {
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
    }
    Ok(())
}

/// Join completed RHS onto LHS with `&&` or `||` to form a left-associative `Node::List`.
fn step_list_join(
    parser: &mut BashParser<'_, '_>,
    lhs: u32,
    op_tok: Token,
    op_start: u32,
    op_end: u32,
    stop: StmtStop,
) -> Result<(), ParseFailure> {
    let rhs = parser.pop_value()?;
    let l_start = parser.node_start(lhs)?;
    let r_end = parser.node_end(rhs)?;
    let list = parser.alloc_node(Node::List, l_start, r_end)?;
    parser.set_op(
        list,
        OpToken::Tok {
            kind: op_tok,
            field: Field::None,
            start: op_start,
            end: op_end,
        },
    )?;
    parser.append_child(list, lhs, Field::None)?;
    parser.append_child(list, rhs, Field::None)?;
    parser.values.push(list);
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ListTail { stop }));
    Ok(())
}

/// Start parsing a pipeline, wrapping the ENTIRE completed pipeline in `NegatedCommand` on `!`.
fn step_parse_pipeline(parser: &mut BashParser<'_, '_>, stop: StmtStop) {
    parser.skip_hspace_and_comment();
    if parser.peek() == b'!' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::Bang, Field::None, start, end);
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FinishNegated {
            bang_start: start,
            bang_end: end,
        }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
        return;
    }
    parser.frames.push(ParseFrame::Cmd(CmdFrame::PipelineTail {
        pipe_node: NONE_NODE,
        stop,
    }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
}

/// Optionally wrap a completed compound command in `Node::RedirectedStatement`.
fn step_maybe_trailing_redirects(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<(), ParseFailure> {
    let body = parser.pop_value()?;
    parser.skip_hspace();
    if parser_redir::is_redirect_start(parser) == Flag::Raised {
        let b_start = parser.node_start(body)?;
        let b_end = parser.node_end(body)?;
        let rstmt = parser.alloc_node(Node::RedirectedStatement, b_start, b_end)?;
        parser.append_child(rstmt, body, Field::Body)?;
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::TrailingRedirectsLoop {
                redir_stmt: rstmt,
                stop,
            }));
    } else {
        parser.values.push(body);
    }
    Ok(())
}

/// Loop attaching trailing redirections onto `redir_stmt`.
fn step_trailing_redirects_loop(
    parser: &mut BashParser<'_, '_>,
    redir_stmt: u32,
    stop: StmtStop,
) -> Result<(), ParseFailure> {
    parser.skip_hspace();
    if parser_redir::is_redirect_start(parser) == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::TrailingRedirectsLoop {
                redir_stmt,
                stop,
            }));
        parser_redir::parse_redirect_into(parser, redir_stmt, Field::Redirect)
    } else {
        parser.values.push(redir_stmt);
        Ok(())
    }
}

/// Finish an array subscript `[idx]` after its index expression completes.
fn step_finish_subscript(
    parser: &mut BashParser<'_, '_>,
    sub_node: u32,
) -> Result<(), ParseFailure> {
    let idx = parser.pop_value()?;
    parser.append_child(sub_node, idx, Field::Index)?;
    parser.skip_hspace();
    if parser.peek() == b']' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::RBracket, Field::None, start, end);
        parser.set_end(sub_node, end)?;
        parser.values.push(sub_node);
        Ok(())
    } else {
        Err(parser.syntax_err_here())
    }
}

/// Test whether the parser is currently positioned at the stop delimiter for `stop`.
pub(super) fn at_stmt_stop(parser: &BashParser<'_, '_>, stop: StmtStop) -> Flag {
    if parser.at_eof() == Flag::Raised {
        return Flag::Raised;
    }
    let hit = match stop {
        StmtStop::Eof => false,
        StmtStop::RParen => parser.peek() == b')',
        StmtStop::Backtick => parser.peek() == b'`',
        StmtStop::RBrace => {
            parser.peek() == b'}' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised
        }
        StmtStop::Then => parser.peek_keyword(b"then") == Flag::Raised,
        StmtStop::ElifElseFi => {
            parser.peek_keyword(b"elif") == Flag::Raised
                || parser.peek_keyword(b"else") == Flag::Raised
                || parser.peek_keyword(b"fi") == Flag::Raised
        }
        StmtStop::Fi => parser.peek_keyword(b"fi") == Flag::Raised,
        StmtStop::Do => parser.peek_keyword(b"do") == Flag::Raised,
        StmtStop::Done => parser.peek_keyword(b"done") == Flag::Raised,
        StmtStop::CaseItemEnd => {
            parser.starts_with(b";;&") == Flag::Raised
                || parser.starts_with(b";;") == Flag::Raised
                || parser.starts_with(b";&") == Flag::Raised
                || parser.peek_keyword(b"esac") == Flag::Raised
        }
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

/// Consume statement terminators (`;`, `&`, `\n`), returning `Flag::Raised` if a newline paused for heredocs.
fn eat_stmt_terminators(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Flag {
    let mut paused = Flag::Lowered;
    loop {
        parser.skip_hspace();
        match parser.peek() {
            b'#' => parser.scan_comment(),
            b'\n' => {
                parser.pos = parser.pos.saturating_add(1_usize);
                if parser.has_pending_heredocs() == Flag::Raised {
                    paused = Flag::Raised;
                    break;
                }
            }
            b';' => {
                if parser.starts_with(b";;") == Flag::Raised
                    || parser.starts_with(b";&") == Flag::Raised
                {
                    break;
                }
                let start = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Semi, Field::None, start, parser.pos_u32());
            }
            b'&' if parser.peek_at(1_usize) != b'&' && parser.peek_at(1_usize) != b'>' => {
                let start = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Amp, Field::None, start, parser.pos_u32());
            }
            _ => break,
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
    parser: &mut BashParser<'_, '_>,
    parent: u32,
    stop: StmtStop,
    field: Field,
    req: StmtListReq,
    count: u32,
) -> Result<(), ParseFailure> {
    if eat_stmt_terminators(parser, stop) == Flag::Raised {
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent,
            stop,
            field,
            req,
            count,
        }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if at_stmt_stop(parser, stop) == Flag::Raised {
        if req == StmtListReq::NonEmpty && count == 0_u32 {
            return Err(parser.syntax_err_here());
        }
        return Ok(());
    }
    if stop == StmtStop::Eof
        && (parser.peek() == b')'
            || parser.starts_with(b";;") == Flag::Raised
            || parser.peek_keyword(b"fi") == Flag::Raised
            || parser.peek_keyword(b"done") == Flag::Raised
            || parser.peek_keyword(b"esac") == Flag::Raised
            || parser.peek_keyword(b"then") == Flag::Raised
            || parser.peek_keyword(b"elif") == Flag::Raised
            || parser.peek_keyword(b"else") == Flag::Raised)
    {
        return Err(parser.syntax_err_here());
    }
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtListAfter {
        parent,
        stop,
        field,
        count: count.saturating_add(1_u32),
    }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParseList { stop }));
    Ok(())
}

/// Step `ListTail`: check for `&&` or `||` joining another pipeline.
fn step_list_tail(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<(), ParseFailure> {
    let lhs = parser.pop_value()?;
    parser.skip_hspace();
    let (op_tok, op_len) = if parser.starts_with(b"&&") == Flag::Raised {
        (Token::AndAnd, 2_usize)
    } else if parser.starts_with(b"||") == Flag::Raised {
        (Token::OrOr, 2_usize)
    } else {
        parser.values.push(lhs);
        return Ok(());
    };
    let op_start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(op_len);
    let op_end = parser.pos_u32();
    parser.emit_tok(op_tok, Field::None, op_start, op_end);
    parser.frames.push(ParseFrame::Cmd(CmdFrame::ListJoin {
        lhs,
        op_tok,
        op_start,
        op_end,
        stop,
    }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParsePipeline { stop }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
    Ok(())
}

/// Step `PipelineTail`: check for `|` or `|&` extending a pipeline.
fn step_pipeline_tail(
    parser: &mut BashParser<'_, '_>,
    pipe_node: u32,
    stop: StmtStop,
) -> Result<(), ParseFailure> {
    let cmd = parser.pop_value()?;
    let active_pipe = if pipe_node == NONE_NODE {
        NONE_NODE
    } else {
        parser.append_child(pipe_node, cmd, Field::None)?;
        let c_end = parser.node_end(cmd)?;
        parser.set_end(pipe_node, c_end)?;
        pipe_node
    };
    parser.skip_hspace();
    let (op_tok, op_len) = if parser.starts_with(b"|&") == Flag::Raised {
        if parser.version == BashVersion::Bash3 {
            let err_s = parser.pos_u32();
            let err_e = schemas::to_offset(parser.pos.saturating_add(2_usize)).0;
            return Err(BashParser::syntax_err_span(err_s, err_e));
        }
        (Token::PipeAmp, 2_usize)
    } else if parser.peek() == b'|' && parser.peek_at(1_usize) != b'|' {
        (Token::Pipe, 1_usize)
    } else {
        parser.values.push(if active_pipe == NONE_NODE {
            cmd
        } else {
            active_pipe
        });
        return Ok(());
    };
    let op_start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(op_len);
    let op_end = parser.pos_u32();
    parser.emit_tok(op_tok, Field::None, op_start, op_end);
    let next_pipe = if active_pipe == NONE_NODE {
        let c_start = parser.node_start(cmd)?;
        let pipe = parser.alloc_node(Node::Pipeline, c_start, op_end)?;
        parser.set_op(
            pipe,
            OpToken::Tok {
                kind: op_tok,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        parser.append_child(pipe, cmd, Field::None)?;
        pipe
    } else {
        active_pipe
    };
    parser.frames.push(ParseFrame::Cmd(CmdFrame::PipelineTail {
        pipe_node: next_pipe,
        stop,
    }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ParseCommand { stop }));
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
    Ok(())
}

/// Dispatch the start of a command, compound command, declaration, unset, test, or function.
fn step_parse_command(parser: &mut BashParser<'_, '_>, stop: StmtStop) -> Result<(), ParseFailure> {
    parser.skip_hspace_and_comment();
    if parser.peek() == b'!' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        return Err(parser.syntax_err_here());
    }
    if parser_compound::try_start_compound(parser, stop)? == Flag::Raised {
        return Ok(());
    }
    if let DeclMatch::Matched(kw_len, kw_tok) = parser_simple::match_decl_keyword(parser) {
        return parser_simple::start_keyword_cmd(
            parser,
            kw_len,
            kw_tok,
            SimpleCmdKind::Declaration,
            stop,
        );
    }
    if let DeclMatch::Matched(kw_len, kw_tok) = parser_simple::match_unset_keyword(parser) {
        return parser_simple::start_keyword_cmd(
            parser,
            kw_len,
            kw_tok,
            SimpleCmdKind::Unset,
            stop,
        );
    }
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(SimpleCmdState {
            cmd_node: NONE_NODE,
            redir_stmt: NONE_NODE,
            kind: SimpleCmdKind::Simple,
            saw_name: Flag::Lowered,
            assign_count: 0_u32,
            first_assign: NONE_NODE,
            stop,
        })));
    Ok(())
}

/// Check if optional horizontal space + `(` + optional space + `)` follows `parser.pos + offset`.
pub(super) fn is_func_def_after(parser: &BashParser<'_, '_>, offset: usize) -> Flag {
    let mut scan = parser.pos.saturating_add(offset);
    while matches!(parser.bytes.get(scan), Some(b' ' | b'\t')) {
        scan = scan.saturating_add(1_usize);
    }
    if parser.bytes.get(scan) != Some(&b'(') {
        return Flag::Lowered;
    }
    scan = scan.saturating_add(1_usize);
    while matches!(parser.bytes.get(scan), Some(b' ' | b'\t')) {
        scan = scan.saturating_add(1_usize);
    }
    if parser.bytes.get(scan) == Some(&b')') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
