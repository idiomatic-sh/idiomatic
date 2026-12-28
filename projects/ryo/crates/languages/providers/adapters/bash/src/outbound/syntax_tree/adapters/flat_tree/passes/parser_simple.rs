//! Iterative simple-command, declaration-command, unset-command, and source-order redirect handling.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{OpToken, ParseFailure};
use super::parser::BashParser;
use super::parser_assign::{self, IdentWord};
use super::parser_cmd::is_func_def_after;
use super::parser_frames::{
    CmdFrame, ParseFrame, SimpleCmdKind, SimpleCmdState, StmtStop, WordContext, WordFrame,
};
use super::parser_redir;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Match result for declaration or unset keywords.
pub(super) enum DeclMatch {
    /// Not matched.
    None,
    /// Matched keyword of byte length and token kind.
    Matched(usize, Token),
}

/// Test whether `parser` sits on a declaration keyword not followed by `()`.
pub(super) fn match_decl_keyword(parser: &BashParser<'_, '_>) -> DeclMatch {
    let candidates: &[(&[u8], Token)] = &[
        (b"declare", Token::KwDeclare),
        (b"typeset", Token::KwTypeset),
        (b"export", Token::KwExport),
        (b"readonly", Token::KwReadonly),
        (b"local", Token::KwLocal),
    ];
    for &(kw, tok) in candidates {
        if parser.peek_keyword(kw) == Flag::Raised
            && is_func_def_after(parser, kw.len()) == Flag::Lowered
        {
            return DeclMatch::Matched(kw.len(), tok);
        }
    }
    DeclMatch::None
}

/// Test whether `parser` sits on `unset` or `unsetenv` not followed by `()`.
pub(super) fn match_unset_keyword(parser: &BashParser<'_, '_>) -> DeclMatch {
    let candidates: &[(&[u8], Token)] =
        &[(b"unsetenv", Token::KwUnsetenv), (b"unset", Token::KwUnset)];
    for &(kw, tok) in candidates {
        if parser.peek_keyword(kw) == Flag::Raised
            && is_func_def_after(parser, kw.len()) == Flag::Lowered
        {
            return DeclMatch::Matched(kw.len(), tok);
        }
    }
    DeclMatch::None
}

/// Start a `DeclarationCommand` or `UnsetCommand`.
pub(super) fn start_keyword_cmd(
    parser: &mut BashParser<'_, '_>,
    kw_len: usize,
    kw_tok: Token,
    kind: SimpleCmdKind,
    stop: StmtStop,
) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(kw_len);
    let end = parser.pos_u32();
    parser.emit_tok(kw_tok, Field::None, start, end);
    let node_kind = match kind {
        SimpleCmdKind::Declaration => Node::DeclarationCommand,
        SimpleCmdKind::Unset => Node::UnsetCommand,
        SimpleCmdKind::Simple => Node::Command,
    };
    let node = parser.alloc_node(node_kind, start, end)?;
    parser.set_op(
        node,
        OpToken::Tok {
            kind: kw_tok,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(SimpleCmdState {
            cmd_node: node,
            redir_stmt: NONE_NODE,
            kind,
            saw_name: Flag::Raised,
            assign_count: 0_u32,
            first_assign: NONE_NODE,
            stop,
        })));
    Ok(())
}

/// Ensure `state.cmd_node` exists at `item_start` and splice any interleaved redirects into it
/// so sibling byte spans stay strictly monotonic in source order.
fn ensure_cmd_node_and_splice_interleaved(
    parser: &mut BashParser<'_, '_>,
    state: &mut SimpleCmdState,
    item_start: u32,
) -> Result<(), ParseFailure> {
    if state.cmd_node == NONE_NODE {
        let cmd = parser.alloc_node(Node::Command, item_start, item_start)?;
        state.cmd_node = cmd;
        if state.redir_stmt != NONE_NODE {
            parser.append_child(state.redir_stmt, cmd, Field::Body)?;
        }
        return Ok(());
    }
    if state.redir_stmt == NONE_NODE {
        return Ok(());
    }
    let after_cmd = parser.draft_node(state.cmd_node)?.next_sibling;
    if after_cmd == NONE_NODE {
        return Ok(());
    }
    let Some(cnode) = parser.draft.get_mut(schemas::u32_to_usize(state.cmd_node)) else {
        parser.invariant_broken = Flag::Raised;
        return Err(ParseFailure::Library);
    };
    cnode.next_sibling = NONE_NODE;
    let Some(rnode) = parser
        .draft
        .get_mut(schemas::u32_to_usize(state.redir_stmt))
    else {
        parser.invariant_broken = Flag::Raised;
        return Err(ParseFailure::Library);
    };
    rnode.last_child = state.cmd_node;
    let mut cur = after_cmd;
    while cur != NONE_NODE {
        let cur_copy = parser.draft_node(cur)?;
        parser.append_child(state.cmd_node, cur, cur_copy.field)?;
        parser.set_end(state.cmd_node, cur_copy.end)?;
        cur = cur_copy.next_sibling;
    }
    Ok(())
}

/// Attach a completed word as command name or argument and resume `SimpleCmdLoop`.
pub(super) fn step_simple_cmd_after_arg(
    parser: &mut BashParser<'_, '_>,
    mut state: SimpleCmdState,
) -> Result<(), ParseFailure> {
    let word = parser.pop_value()?;
    let w_start = parser.node_start(word)?;
    let w_end = parser.node_end(word)?;
    ensure_cmd_node_and_splice_interleaved(parser, &mut state, w_start)?;
    state.saw_name = match state.kind {
        SimpleCmdKind::Simple if state.saw_name == Flag::Lowered => {
            let cname = parser.alloc_node(Node::CommandName, w_start, w_end)?;
            parser.append_child(cname, word, Field::None)?;
            parser.append_child(state.cmd_node, cname, Field::Name)?;
            Flag::Raised
        }
        SimpleCmdKind::Simple => {
            parser.append_child(state.cmd_node, word, Field::Argument)?;
            Flag::Raised
        }
        SimpleCmdKind::Declaration | SimpleCmdKind::Unset => {
            parser.append_child(state.cmd_node, word, Field::None)?;
            state.saw_name
        }
    };
    parser.set_end(state.cmd_node, w_end)?;
    if state.redir_stmt != NONE_NODE {
        parser.set_end(state.redir_stmt, w_end)?;
    }
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
    Ok(())
}

/// Whether the current position ends a simple command.
fn at_simple_cmd_end(parser: &BashParser<'_, '_>, stop: StmtStop) -> Flag {
    if parser.at_eof() == Flag::Raised {
        return Flag::Raised;
    }
    let byte = parser.peek();
    if matches!(byte, b'\n' | b';' | b'&' | b'|' | b')' | b'#') {
        if byte == b'&' && parser.peek_at(1_usize) == b'>' {
            return Flag::Lowered;
        }
        return Flag::Raised;
    }
    if stop == StmtStop::Backtick && byte == b'`' {
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Iteratively consume assignments, redirects, command name, and arguments of one simple/decl/unset command.
pub(super) fn step_simple_cmd_loop(
    parser: &mut BashParser<'_, '_>,
    mut state: SimpleCmdState,
) -> Result<(), ParseFailure> {
    parser.skip_hspace();
    if at_simple_cmd_end(parser, state.stop) == Flag::Raised {
        return finish_simple_cmd(parser, &state);
    }
    if parser_redir::is_redirect_start(parser) == Flag::Raised {
        if state.redir_stmt == NONE_NODE {
            let (r_start, r_end) = if state.cmd_node == NONE_NODE {
                let here = parser.pos_u32();
                (here, here)
            } else {
                (
                    parser.node_start(state.cmd_node)?,
                    parser.node_end(state.cmd_node)?,
                )
            };
            state.redir_stmt = parser.alloc_node(Node::RedirectedStatement, r_start, r_end)?;
            if state.cmd_node != NONE_NODE {
                parser.append_child(state.redir_stmt, state.cmd_node, Field::Body)?;
            }
        }
        let target_redir = state.redir_stmt;
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
        return parser_redir::parse_redirect_into(parser, target_redir, Field::Redirect);
    }
    if (state.kind == SimpleCmdKind::Declaration
        || (state.kind == SimpleCmdKind::Simple && state.saw_name == Flag::Lowered))
        && parser_assign::is_var_assignment_start(parser) == Flag::Raised
    {
        let a_start = parser.pos_u32();
        ensure_cmd_node_and_splice_interleaved(parser, &mut state, a_start)?;
        let alloc = parser_assign::alloc_var_assignment_into(parser, state.cmd_node)?;
        if state.first_assign == NONE_NODE {
            state.first_assign = alloc.assign_node;
        }
        state.assign_count = state.assign_count.saturating_add(1_u32);
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
        return parser_assign::schedule_var_assignment_tail(parser, alloc);
    }
    if matches!(
        state.kind,
        SimpleCmdKind::Declaration | SimpleCmdKind::Unset
    ) && let IdentWord::Plain(end_pos) = parser_assign::peek_bare_ident_word(parser, state.kind)
    {
        let start = parser.pos_u32();
        parser.pos = end_pos;
        let end = parser.pos_u32();
        ensure_cmd_node_and_splice_interleaved(parser, &mut state, start)?;
        let vnode = parser.alloc_node(Node::VariableName, start, end)?;
        parser.append_child(state.cmd_node, vnode, Field::None)?;
        parser.set_end(state.cmd_node, end)?;
        if state.redir_stmt != NONE_NODE {
            parser.set_end(state.redir_stmt, end)?;
        }
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
        return Ok(());
    }
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::SimpleCmdAfterArg(state)));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::Normal,
    }));
    Ok(())
}

/// Replace `old_child` with `new_child` (`Field::Body`) in-place inside `parent`'s child list.
fn replace_body_in_redirected(
    parser: &mut BashParser<'_, '_>,
    parent: u32,
    old_child: u32,
    new_child: u32,
) -> Result<(), ParseFailure> {
    let old_next = parser.draft_node(old_child)?.next_sibling;
    let pnode = parser.draft_node(parent)?;
    let Some(new_mut) = parser.draft.get_mut(schemas::u32_to_usize(new_child)) else {
        parser.invariant_broken = Flag::Raised;
        return Err(ParseFailure::Library);
    };
    new_mut.field = Field::Body;
    new_mut.next_sibling = old_next;
    if pnode.first_child == old_child {
        let Some(pmut) = parser.draft.get_mut(schemas::u32_to_usize(parent)) else {
            parser.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        pmut.first_child = new_child;
        if pmut.last_child == old_child {
            pmut.last_child = new_child;
        }
        return Ok(());
    }
    let mut prev = pnode.first_child;
    while prev != NONE_NODE {
        let prev_copy = parser.draft_node(prev)?;
        if prev_copy.next_sibling == old_child {
            let Some(prev_mut) = parser.draft.get_mut(schemas::u32_to_usize(prev)) else {
                parser.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            prev_mut.next_sibling = new_child;
            if pnode.last_child == old_child {
                let Some(pmut) = parser.draft.get_mut(schemas::u32_to_usize(parent)) else {
                    parser.invariant_broken = Flag::Raised;
                    return Err(ParseFailure::Library);
                };
                pmut.last_child = new_child;
            }
            return Ok(());
        }
        prev = prev_copy.next_sibling;
    }
    parser.invariant_broken = Flag::Raised;
    Err(ParseFailure::Library)
}

/// Finalize a simple/declaration/unset command, preserving source order of all redirects.
fn finish_simple_cmd(
    parser: &mut BashParser<'_, '_>,
    state: &SimpleCmdState,
) -> Result<(), ParseFailure> {
    if state.cmd_node == NONE_NODE {
        if state.redir_stmt == NONE_NODE {
            return Err(parser.syntax_err_here());
        }
        parser.values.push(state.redir_stmt);
        return Ok(());
    }
    let cmd_copy = parser.draft_node(state.cmd_node)?;
    if cmd_copy.last_child != NONE_NODE {
        let last_end = parser.node_end(cmd_copy.last_child)?;
        parser.set_end(state.cmd_node, last_end)?;
    }
    let final_body = if state.kind == SimpleCmdKind::Simple && state.saw_name == Flag::Lowered {
        let has_interleaved_redirect = cmd_copy.first_child != state.first_assign
            || parser.draft_node(state.first_assign)?.next_sibling != NONE_NODE;
        if state.assign_count == 1_u32 && !has_interleaved_redirect {
            state.first_assign
        } else {
            parser.set_kind(state.cmd_node, Node::VariableAssignments)?;
            state.cmd_node
        }
    } else {
        state.cmd_node
    };
    if state.redir_stmt == NONE_NODE {
        parser.values.push(final_body);
        return Ok(());
    }
    let rcopy = parser.draft_node(state.redir_stmt)?;
    if rcopy.first_child == state.cmd_node && rcopy.last_child == state.cmd_node {
        parser.values.push(final_body);
        return Ok(());
    }
    if final_body != state.cmd_node {
        replace_body_in_redirected(parser, state.redir_stmt, state.cmd_node, final_body)?;
    }
    let b_end = parser.node_end(final_body)?;
    parser.set_end(state.redir_stmt, b_end)?;
    parser.values.push(state.redir_stmt);
    Ok(())
}
