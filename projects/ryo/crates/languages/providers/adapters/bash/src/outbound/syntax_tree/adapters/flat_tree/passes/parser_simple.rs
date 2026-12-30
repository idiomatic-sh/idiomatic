//! Iterative simple-command, declaration-command, unset-command, and source-order redirect handling.

use super::super::constants::{
    KW_DECLARE, KW_EXPORT, KW_LOCAL, KW_READONLY, KW_TYPESET, KW_UNSET, KW_UNSETENV, NONE_NODE,
};
use super::super::schemas;
use super::super::types::{
    BashBytePos, BashBytes, ByteLen, ItemCount, NodeIdx, OpToken, ParseFailure,
};
use super::parser_assign::IdentWord;
use super::parser_core::BashParser;
use super::parser_frames::{
    CmdFrame, ParseFrame, SimpleCmdKind, SimpleCmdState, StmtStop, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Match result for declaration or unset keywords.
pub(super) enum DeclMatch {
    /// Not matched.
    None,
    /// Matched keyword of byte length and token kind.
    Matched(ByteLen, Token),
}

impl BashParser<'_, '_> {
    /// Test whether `self` sits on a declaration keyword not followed by `()`.
    pub(super) fn match_decl_keyword(&self) -> DeclMatch {
        let candidates: &[(BashBytes<'static>, Token)] = &[
            (KW_DECLARE, Token::KwDeclare),
            (KW_TYPESET, Token::KwTypeset),
            (KW_EXPORT, Token::KwExport),
            (KW_READONLY, Token::KwReadonly),
            (KW_LOCAL, Token::KwLocal),
        ];
        for &(kw, tok) in candidates {
            if self.peek_keyword(kw) == Flag::Raised
                && self.is_func_def_after(ByteLen(kw.0.len())) == Flag::Lowered
            {
                return DeclMatch::Matched(ByteLen(kw.0.len()), tok);
            }
        }
        DeclMatch::None
    }

    /// Test whether `self` sits on `unset` or `unsetenv` not followed by `()`.
    pub(super) fn match_unset_keyword(&self) -> DeclMatch {
        let candidates: &[(BashBytes<'static>, Token)] =
            &[(KW_UNSETENV, Token::KwUnsetenv), (KW_UNSET, Token::KwUnset)];
        for &(kw, tok) in candidates {
            if self.peek_keyword(kw) == Flag::Raised
                && self.is_func_def_after(ByteLen(kw.0.len())) == Flag::Lowered
            {
                return DeclMatch::Matched(ByteLen(kw.0.len()), tok);
            }
        }
        DeclMatch::None
    }

    /// Start a `DeclarationCommand` or `UnsetCommand`.
    pub(super) fn start_keyword_cmd(
        &mut self,
        kw_len: ByteLen,
        kw_tok: Token,
        kind: SimpleCmdKind,
        stop: StmtStop,
    ) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(kw_len.0);
        let end = self.pos_byte();
        self.emit_tok(kw_tok, Field::None, start, end);
        let node_kind = match kind {
            SimpleCmdKind::Declaration => Node::DeclarationCommand,
            SimpleCmdKind::Unset => Node::UnsetCommand,
            SimpleCmdKind::Simple => Node::Command,
        };
        let node = self.alloc_node(node_kind, start, end)?;
        self.set_op(
            node,
            OpToken::Tok {
                kind: kw_tok,
                field: Field::None,
                start,
                end,
            },
        )?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(SimpleCmdState {
                cmd_node: node,
                redir_stmt: NONE_NODE,
                kind,
                saw_name: Flag::Raised,
                assign_count: ItemCount(0_u32),
                first_assign: NONE_NODE,
                stop,
            })));
        Ok(())
    }

    /// Ensure `state.cmd_node` exists at `item_start` and splice any interleaved redirects into it
    /// so sibling byte spans stay strictly monotonic in source order.
    fn ensure_cmd_node_and_splice_interleaved(
        &mut self,
        state: &mut SimpleCmdState,
        item_start: BashBytePos,
    ) -> Result<(), ParseFailure> {
        if state.cmd_node == NONE_NODE {
            let cmd = self.alloc_node(Node::Command, item_start, item_start)?;
            state.cmd_node = cmd;
            if state.redir_stmt != NONE_NODE {
                self.append_child(state.redir_stmt, cmd, Field::Body)?;
            }
            return Ok(());
        }
        if state.redir_stmt == NONE_NODE {
            return Ok(());
        }
        let after_cmd = self.draft_node(state.cmd_node)?.next_sibling;
        if after_cmd == NONE_NODE {
            return Ok(());
        }
        let Some(cnode) = self.draft.get_mut(schemas::u32_to_usize(state.cmd_node.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        cnode.next_sibling = NONE_NODE;
        let Some(rnode) = self
            .draft
            .get_mut(schemas::u32_to_usize(state.redir_stmt.0))
        else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        rnode.last_child = state.cmd_node;
        let mut cur = after_cmd;
        while cur != NONE_NODE {
            let cur_copy = self.draft_node(cur)?;
            self.append_child(state.cmd_node, cur, cur_copy.field)?;
            self.set_end(state.cmd_node, cur_copy.end)?;
            cur = cur_copy.next_sibling;
        }
        Ok(())
    }

    /// Attach a completed word as command name or argument and resume `SimpleCmdLoop`.
    pub(super) fn step_simple_cmd_after_arg(
        &mut self,
        mut state: SimpleCmdState,
    ) -> Result<(), ParseFailure> {
        let word = self.pop_value()?;
        let w_start = self.node_start(word)?;
        let w_end = self.node_end(word)?;
        self.ensure_cmd_node_and_splice_interleaved(&mut state, w_start)?;
        state.saw_name = match state.kind {
            SimpleCmdKind::Simple if state.saw_name == Flag::Lowered => {
                let cname = self.alloc_node(Node::CommandName, w_start, w_end)?;
                self.append_child(cname, word, Field::None)?;
                self.append_child(state.cmd_node, cname, Field::Name)?;
                Flag::Raised
            }
            SimpleCmdKind::Simple => {
                self.append_child(state.cmd_node, word, Field::Argument)?;
                Flag::Raised
            }
            SimpleCmdKind::Declaration | SimpleCmdKind::Unset => {
                self.append_child(state.cmd_node, word, Field::None)?;
                state.saw_name
            }
        };
        self.set_end(state.cmd_node, w_end)?;
        if state.redir_stmt != NONE_NODE {
            self.set_end(state.redir_stmt, w_end)?;
        }
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
        Ok(())
    }

    /// Whether the current position ends a simple command.
    fn at_simple_cmd_end(&self, stop: StmtStop) -> Flag {
        if self.at_eof() == Flag::Raised {
            return Flag::Raised;
        }
        let byte = self.peek().0;
        if matches!(byte, b'\n' | b';' | b'&' | b'|' | b')' | b'#') {
            if byte == b'&' && self.peek_at(ByteLen(1_usize)).0 == b'>' {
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
        &mut self,
        mut state: SimpleCmdState,
    ) -> Result<(), ParseFailure> {
        self.skip_hspace();
        if self.at_simple_cmd_end(state.stop) == Flag::Raised {
            return self.finish_simple_cmd(&state);
        }
        if self.is_redirect_start() == Flag::Raised {
            if state.redir_stmt == NONE_NODE {
                let (r_start, r_end) = if state.cmd_node == NONE_NODE {
                    let here = self.pos_byte();
                    (here, here)
                } else {
                    (
                        self.node_start(state.cmd_node)?,
                        self.node_end(state.cmd_node)?,
                    )
                };
                state.redir_stmt = self.alloc_node(Node::RedirectedStatement, r_start, r_end)?;
                if state.cmd_node != NONE_NODE {
                    self.append_child(state.redir_stmt, state.cmd_node, Field::Body)?;
                }
            }
            let target_redir = state.redir_stmt;
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
            return self.parse_redirect_into(target_redir, Field::Redirect);
        }
        if (state.kind == SimpleCmdKind::Declaration
            || (state.kind == SimpleCmdKind::Simple && state.saw_name == Flag::Lowered))
            && self.is_var_assignment_start() == Flag::Raised
        {
            let a_start = self.pos_byte();
            self.ensure_cmd_node_and_splice_interleaved(&mut state, a_start)?;
            let alloc = self.alloc_var_assignment_into(state.cmd_node)?;
            if state.first_assign == NONE_NODE {
                state.first_assign = alloc.assign_node;
            }
            state.assign_count.0 = state.assign_count.0.saturating_add(1_u32);
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
            return self.schedule_var_assignment_tail(alloc);
        }
        if matches!(
            state.kind,
            SimpleCmdKind::Declaration | SimpleCmdKind::Unset
        ) && let IdentWord::Plain(end_pos) = self.peek_bare_ident_word(state.kind)
        {
            let start = self.pos_byte();
            self.pos = end_pos;
            let end = self.pos_byte();
            self.ensure_cmd_node_and_splice_interleaved(&mut state, start)?;
            let vnode = self.alloc_node(Node::VariableName, start, end)?;
            self.append_child(state.cmd_node, vnode, Field::None)?;
            self.set_end(state.cmd_node, end)?;
            if state.redir_stmt != NONE_NODE {
                self.set_end(state.redir_stmt, end)?;
            }
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SimpleCmdLoop(state)));
            return Ok(());
        }
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::SimpleCmdAfterArg(state)));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::Normal,
        }));
        Ok(())
    }

    /// Replace `old_child` with `new_child` (`Field::Body`) in-place inside `parent`'s child list.
    fn replace_body_in_redirected(
        &mut self,
        parent: NodeIdx,
        old_child: NodeIdx,
        new_child: NodeIdx,
    ) -> Result<(), ParseFailure> {
        let old_next = self.draft_node(old_child)?.next_sibling;
        let pnode = self.draft_node(parent)?;
        let Some(new_mut) = self.draft.get_mut(schemas::u32_to_usize(new_child.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        new_mut.field = Field::Body;
        new_mut.next_sibling = old_next;
        if pnode.first_child == old_child {
            let Some(pmut) = self.draft.get_mut(schemas::u32_to_usize(parent.0)) else {
                self.invariant_broken = Flag::Raised;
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
            let prev_copy = self.draft_node(prev)?;
            if prev_copy.next_sibling == old_child {
                let Some(prev_mut) = self.draft.get_mut(schemas::u32_to_usize(prev.0)) else {
                    self.invariant_broken = Flag::Raised;
                    return Err(ParseFailure::Library);
                };
                prev_mut.next_sibling = new_child;
                if pnode.last_child == old_child {
                    let Some(pmut) = self.draft.get_mut(schemas::u32_to_usize(parent.0)) else {
                        self.invariant_broken = Flag::Raised;
                        return Err(ParseFailure::Library);
                    };
                    pmut.last_child = new_child;
                }
                return Ok(());
            }
            prev = prev_copy.next_sibling;
        }
        self.invariant_broken = Flag::Raised;
        Err(ParseFailure::Library)
    }

    /// Finalize a simple/declaration/unset command, preserving source order of all redirects.
    fn finish_simple_cmd(&mut self, state: &SimpleCmdState) -> Result<(), ParseFailure> {
        if state.cmd_node == NONE_NODE {
            if state.redir_stmt == NONE_NODE {
                return Err(self.syntax_err_here());
            }
            self.values.push(state.redir_stmt);
            return Ok(());
        }
        let cmd_copy = self.draft_node(state.cmd_node)?;
        if cmd_copy.last_child != NONE_NODE {
            let last_end = self.node_end(cmd_copy.last_child)?;
            self.set_end(state.cmd_node, last_end)?;
        }
        let final_body = if state.kind == SimpleCmdKind::Simple && state.saw_name == Flag::Lowered {
            let has_interleaved_redirect = cmd_copy.first_child != state.first_assign
                || self.draft_node(state.first_assign)?.next_sibling != NONE_NODE;
            if state.assign_count.0 == 1_u32 && !has_interleaved_redirect {
                state.first_assign
            } else {
                self.set_kind(state.cmd_node, Node::VariableAssignments)?;
                state.cmd_node
            }
        } else {
            state.cmd_node
        };
        if state.redir_stmt == NONE_NODE {
            self.values.push(final_body);
            return Ok(());
        }
        let rcopy = self.draft_node(state.redir_stmt)?;
        if rcopy.first_child == state.cmd_node && rcopy.last_child == state.cmd_node {
            self.values.push(final_body);
            return Ok(());
        }
        if final_body != state.cmd_node {
            self.replace_body_in_redirected(state.redir_stmt, state.cmd_node, final_body)?;
        }
        let b_end = self.node_end(final_body)?;
        self.set_end(state.redir_stmt, b_end)?;
        self.values.push(state.redir_stmt);
        Ok(())
    }
}
