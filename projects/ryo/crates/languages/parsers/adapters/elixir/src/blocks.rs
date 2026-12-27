//! Strictly iterative O(1)-stack Elixir block sequences (`do..end`, `fn..end`, `(...)`) and stab clauses.

use crate::constants::TOK_FLAG_PRECEDED_BY_NEWLINE;
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirSepState, ElixirStabArgsForm, ElixirStabOwner, ElixirSubBlockMatch,
};
use crate::operators::ElixirOperator;
use crate::parser_state::{DRAFT_FLAG_IS_RANGE, ElixirParserState, draft_idx};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{LeafClass, NO_NODE, NodeIndex, ParseError, SiblingLink};

/// Closed stab-owner classification avoiding bare `Option`.
#[derive(Clone, Copy)]
enum ElixirStabOwnerSlot {
    /// Enclosing container accepts `stab_clause` statements.
    Present(ElixirStabOwner),
    /// Enclosing container does not accept `stab_clause` statements.
    Absent,
}

/// Map `else`/`rescue`/`catch`/`after` to its `ElixirNodeKind` sub-block kind.
const fn sub_block_for_kind(kind: ElixirLexKind) -> ElixirSubBlockMatch {
    if matches!(kind, ElixirLexKind::KwElse) {
        return ElixirSubBlockMatch::Start(ElixirNodeKind::ElseBlock);
    }
    if matches!(kind, ElixirLexKind::KwRescue) {
        return ElixirSubBlockMatch::Start(ElixirNodeKind::RescueBlock);
    }
    if matches!(kind, ElixirLexKind::KwCatch) {
        return ElixirSubBlockMatch::Start(ElixirNodeKind::CatchBlock);
    }
    if matches!(kind, ElixirLexKind::KwAfter) {
        return ElixirSubBlockMatch::Start(ElixirNodeKind::AfterBlock);
    }
    ElixirSubBlockMatch::None
}

/// Check whether `cur` terminates an `ElixirBlockKind::StabBody(owner)` (excluding stab-clause lookahead).
const fn is_stab_body_terminator(kind: ElixirLexKind, owner: ElixirStabOwner) -> ElixirFlag {
    let done = match owner {
        ElixirStabOwner::DoOrSub => matches!(
            kind,
            ElixirLexKind::KwEnd
                | ElixirLexKind::KwElse
                | ElixirLexKind::KwRescue
                | ElixirLexKind::KwCatch
                | ElixirLexKind::KwAfter
                | ElixirLexKind::Eof
        ),
        ElixirStabOwner::AnonFn => matches!(kind, ElixirLexKind::KwEnd | ElixirLexKind::Eof),
        ElixirStabOwner::ParenBlock => matches!(kind, ElixirLexKind::RParen | ElixirLexKind::Eof),
    };
    if done {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Outcome of checking whether the active `BlockSeq` has reached its closing boundary.
enum ElixirSeqCheck {
    /// Block finished (or transitioned into a sub-block); caller returns immediately.
    Done,
    /// Block continues with another statement or stab clause.
    Continue,
}

/// Internal iterative block-sequence and stab-clause steps on [`ElixirParserState`].
pub(crate) trait ElixirBlockStep {
    /// Resume `BlockSeq` after one child item completed on `values`, then continue scanning.
    fn step_block_seq_after(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
    ) -> Result<(), ParseError>;
    /// Iteratively parse the next statement or stab clause inside `container`.
    fn step_block_seq(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
        sep: ElixirSepState,
    ) -> Result<(), ParseError>;
    /// Continue a `stab_clause` after its LHS arguments: parse optional `when guard`, `->`, and body.
    fn step_stab_after_args(
        &mut self,
        stab: u32,
        owner: ElixirStabOwner,
        form: ElixirStabArgsForm,
    ) -> Result<(), ParseError>;
    /// Continue a parameterless `stab_clause` (`-> body`) directly into its body.
    fn step_stab_after_empty_args(
        &mut self,
        stab: u32,
        owner: ElixirStabOwner,
    ) -> Result<(), ParseError>;
    /// Finish `BinaryOperator(When)` on a `stab_clause` LHS, consume `->`, and enter `Body`.
    fn step_stab_after_guard(
        &mut self,
        stab: u32,
        args: u32,
        owner: ElixirStabOwner,
    ) -> Result<(), ParseError>;
    /// Finalize a `stab_clause`, attaching `body` as `ElixirField::Right` if non-empty.
    fn step_stab_finish(&mut self, stab: u32, body: u32) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirBlockStep`].
trait ElixirBlockHelper {
    /// Check whether `self.cur()` ends `kind` or transitions from `DoBlock` to a sub-block.
    fn check_block_boundary(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
    ) -> Result<ElixirSeqCheck, ParseError>;
    /// Close a parenthesized block, propagating `DRAFT_FLAG_IS_RANGE` for single-child `(a..b)`.
    fn finish_paren_block(&mut self, container: u32) -> Result<ElixirSeqCheck, ParseError>;
    /// Begin parsing a `stab_clause` (`[args [when guard]] -> body`).
    fn start_stab_clause(&mut self, owner: ElixirStabOwner) -> Result<(), ParseError>;
    /// Lift a trailing top-level `when` guard out of unparenthesized stab `arguments`.
    fn lift_bare_stab_when(&mut self, args: u32) -> Result<u32, ParseError>;
    /// Consume `->` and push `BlockSeq(StabBody)` + `StabFinish`.
    fn enter_stab_body(&mut self, stab: u32, owner: ElixirStabOwner) -> Result<(), ParseError>;
}

impl ElixirBlockStep for ElixirParserState<'_> {
    fn step_block_seq_after(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
    ) -> Result<(), ParseError> {
        let item = self.pop_value()?;
        let next_last = self.append_child(container, last_child, item)?;
        self.expand_span_to_child(container, item)?;
        self.step_block_seq(container, next_last, kind, ElixirSepState::AfterItem)
    }

    fn step_block_seq(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
        sep: ElixirSepState,
    ) -> Result<(), ParseError> {
        let mut saw_sep = self.prev_was_semicolon();
        while self.cur().kind == ElixirLexKind::Semicolon {
            let semi = self.bump();
            saw_sep = ElixirFlag::Yes;
            if kind != ElixirBlockKind::Source {
                self.set_end(container, semi.end)?;
            }
        }
        if (self.cur().flags & TOK_FLAG_PRECEDED_BY_NEWLINE) != 0_u8 {
            saw_sep = ElixirFlag::Yes;
        }

        if matches!(
            self.check_block_boundary(container, last_child, kind)?,
            ElixirSeqCheck::Done
        ) {
            return Ok(());
        }
        if matches!(kind, ElixirBlockKind::StabBody(_))
            && saw_sep == ElixirFlag::Yes
            && self.starts_stab_clause() == ElixirFlag::Yes
        {
            return Ok(());
        }

        if sep == ElixirSepState::AfterItem && saw_sep == ElixirFlag::No {
            return Err(self.err_here("expected newline or `;` between expressions"));
        }

        let stab_owner = match kind {
            ElixirBlockKind::DoBlock | ElixirBlockKind::SubBlock => {
                ElixirStabOwnerSlot::Present(ElixirStabOwner::DoOrSub)
            }
            ElixirBlockKind::AnonFn => ElixirStabOwnerSlot::Present(ElixirStabOwner::AnonFn),
            ElixirBlockKind::ParenBlock => {
                ElixirStabOwnerSlot::Present(ElixirStabOwner::ParenBlock)
            }
            ElixirBlockKind::Source
            | ElixirBlockKind::Interpolation
            | ElixirBlockKind::StabBody(_) => ElixirStabOwnerSlot::Absent,
        };
        if kind == ElixirBlockKind::AnonFn {
            if self.starts_stab_clause() == ElixirFlag::No {
                return Err(self.err_here("expected `->` stab clause inside `fn`"));
            }
            self.frames.push(ElixirParseFrame::BlockSeqAfter {
                container,
                last_child,
                kind,
            });
            self.start_stab_clause(ElixirStabOwner::AnonFn)?;
            return Ok(());
        }
        self.frames.push(ElixirParseFrame::BlockSeqAfter {
            container,
            last_child,
            kind,
        });
        if let ElixirStabOwnerSlot::Present(owner) = stab_owner
            && self.starts_stab_clause() == ElixirFlag::Yes
        {
            self.start_stab_clause(owner)?;
            return Ok(());
        }
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: 0_u8,
            do_policy: ElixirDoBlockPolicy::Allow,
            comma_policy: ElixirCommaPolicy::AllowCommas,
        });
        Ok(())
    }

    fn step_stab_after_args(
        &mut self,
        stab: u32,
        owner: ElixirStabOwner,
        form: ElixirStabArgsForm,
    ) -> Result<(), ParseError> {
        let args = self.pop_value()?;
        if self.cur().kind == ElixirLexKind::OpWhen {
            let when_tok = self.bump();
            debug_assert_eq!(when_tok.kind, ElixirLexKind::OpWhen, "expected when token");
            self.frames
                .push(ElixirParseFrame::StabAfterGuard { stab, args, owner });
            self.frames.push(ElixirParseFrame::ExprStart {
                min_bp: 0_u8,
                do_policy: ElixirDoBlockPolicy::DeferToOuter,
                comma_policy: ElixirCommaPolicy::SingleArgOnly,
            });
            return Ok(());
        }
        let lhs = if form == ElixirStabArgsForm::Bare {
            self.lift_bare_stab_when(args)?
        } else {
            args
        };
        self.set_field(lhs, ElixirField::Left)?;
        self.link_first_child(stab, lhs)?;
        self.expand_span_to_child(stab, lhs)?;
        self.enter_stab_body(stab, owner)
    }

    fn step_stab_after_empty_args(
        &mut self,
        stab: u32,
        owner: ElixirStabOwner,
    ) -> Result<(), ParseError> {
        self.enter_stab_body(stab, owner)
    }

    fn step_stab_after_guard(
        &mut self,
        stab: u32,
        args: u32,
        owner: ElixirStabOwner,
    ) -> Result<(), ParseError> {
        let guard = self.pop_value()?;
        let (args_start, _, _) = self.draft_info(args)?;
        let (_, guard_end, _) = self.draft_info(guard)?;
        let when_node = self.alloc_node(
            ElixirNodeKind::BinaryOperator,
            args_start,
            guard_end,
            ElixirOperator::When,
        )?;
        self.set_field(args, ElixirField::Left)?;
        self.set_field(guard, ElixirField::Right)?;
        self.link_two_children(when_node, args, guard)?;
        self.set_field(when_node, ElixirField::Left)?;
        self.link_first_child(stab, when_node)?;
        self.expand_span_to_child(stab, when_node)?;
        self.enter_stab_body(stab, owner)
    }

    fn step_stab_finish(&mut self, stab: u32, body: u32) -> Result<(), ParseError> {
        let has_children = self.draft_slot(body)?.leaf_class() == LeafClass::Branch;
        if has_children {
            self.set_field(body, ElixirField::Right)?;
            self.push_tail_child(stab, body)?;
            self.expand_span_to_child(stab, body)?;
        }
        self.values.push(stab);
        Ok(())
    }
}

impl ElixirBlockHelper for ElixirParserState<'_> {
    fn check_block_boundary(
        &mut self,
        container: u32,
        last_child: u32,
        kind: ElixirBlockKind,
    ) -> Result<ElixirSeqCheck, ParseError> {
        let cur = self.cur();
        match kind {
            ElixirBlockKind::Source => {
                if cur.kind == ElixirLexKind::Eof {
                    return Ok(ElixirSeqCheck::Done);
                }
            }
            ElixirBlockKind::DoBlock => {
                if cur.kind == ElixirLexKind::KwEnd {
                    let end_tok = self.bump();
                    self.set_end(container, end_tok.end)?;
                    self.values.push(container);
                    return Ok(ElixirSeqCheck::Done);
                }
                if let ElixirSubBlockMatch::Start(sub_kind) = sub_block_for_kind(cur.kind) {
                    let kw = self.bump();
                    let sub = self.alloc_node(sub_kind, kw.start, kw.end, ElixirOperator::None)?;
                    self.frames.push(ElixirParseFrame::BlockSeqAfter {
                        container,
                        last_child,
                        kind: ElixirBlockKind::DoBlock,
                    });
                    self.frames.push(ElixirParseFrame::BlockSeq {
                        container: sub,
                        last_child: NO_NODE,
                        kind: ElixirBlockKind::SubBlock,
                        sep: ElixirSepState::Start,
                    });
                    return Ok(ElixirSeqCheck::Done);
                }
                if cur.kind == ElixirLexKind::Eof {
                    return Err(self.err_here("unterminated `do` block"));
                }
            }
            ElixirBlockKind::SubBlock => {
                if matches!(
                    cur.kind,
                    ElixirLexKind::KwEnd
                        | ElixirLexKind::KwElse
                        | ElixirLexKind::KwRescue
                        | ElixirLexKind::KwCatch
                        | ElixirLexKind::KwAfter
                ) {
                    self.values.push(container);
                    return Ok(ElixirSeqCheck::Done);
                }
                if cur.kind == ElixirLexKind::Eof {
                    return Err(self.err_here("unterminated clause block"));
                }
            }
            ElixirBlockKind::AnonFn => {
                if cur.kind == ElixirLexKind::KwEnd {
                    if last_child == NO_NODE {
                        return Err(self.err_here("expected `->` stab clause inside `fn`"));
                    }
                    let end_tok = self.bump();
                    self.set_end(container, end_tok.end)?;
                    self.values.push(container);
                    return Ok(ElixirSeqCheck::Done);
                }
                if cur.kind == ElixirLexKind::Eof {
                    return Err(self.err_here("unterminated `fn` expression"));
                }
            }
            ElixirBlockKind::ParenBlock => {
                if cur.kind == ElixirLexKind::RParen {
                    return self.finish_paren_block(container);
                }
                if cur.kind == ElixirLexKind::Eof {
                    return Err(self.err_here("unterminated parenthesized block"));
                }
            }
            ElixirBlockKind::Interpolation => {
                if cur.kind == ElixirLexKind::InterpEnd {
                    let rbrace = self.bump();
                    self.set_end(container, rbrace.end)?;
                    self.values.push(container);
                    return Ok(ElixirSeqCheck::Done);
                }
                if cur.kind == ElixirLexKind::Eof {
                    return Err(self.err_here("unterminated interpolation block"));
                }
            }
            ElixirBlockKind::StabBody(owner) => {
                if is_stab_body_terminator(cur.kind, owner) == ElixirFlag::Yes {
                    return Ok(ElixirSeqCheck::Done);
                }
            }
        }
        Ok(ElixirSeqCheck::Continue)
    }

    fn finish_paren_block(&mut self, container: u32) -> Result<ElixirSeqCheck, ParseError> {
        let rparen = self.bump();
        self.set_end(container, rparen.end)?;
        if let SiblingLink::Node(first_idx) = self.draft_slot(container)?.first_child() {
            let inner = *self.draft.get(first_idx)?;
            if inner.next_sibling() == SiblingLink::None
                && (inner.meta().call_flags & DRAFT_FLAG_IS_RANGE) != 0_u8
            {
                self.mark_call_flag(container, DRAFT_FLAG_IS_RANGE)?;
            }
        }
        self.values.push(container);
        Ok(ElixirSeqCheck::Done)
    }

    /// Begin parsing a `stab_clause` (`[args [when guard]] -> body`).
    fn start_stab_clause(&mut self, owner: ElixirStabOwner) -> Result<(), ParseError> {
        let start_tok = self.cur();
        let stab = self.alloc_node(
            ElixirNodeKind::StabClause,
            start_tok.start,
            start_tok.end,
            ElixirOperator::Arrow,
        )?;
        if start_tok.kind == ElixirLexKind::OpArrow {
            self.frames
                .push(ElixirParseFrame::StabAfterEmptyArgs { stab, owner });
            return Ok(());
        }
        if start_tok.kind == ElixirLexKind::LParen
            && let Some(&matched) = self.matching_delim.get(self.pos)
            && matched != NO_NODE
            && let Ok(close_idx) = draft_idx(matched)
        {
            let after_close = match self.tokens.get(close_idx.saturating_add(1_usize)) {
                Some(tok) => tok.kind,
                None => ElixirLexKind::Eof,
            };
            if matches!(after_close, ElixirLexKind::OpArrow | ElixirLexKind::OpWhen) {
                let lparen = self.bump();
                let args = self.alloc_node(
                    ElixirNodeKind::Arguments,
                    lparen.start,
                    lparen.end,
                    ElixirOperator::None,
                )?;
                self.frames.push(ElixirParseFrame::StabAfterArgs {
                    stab,
                    owner,
                    form: ElixirStabArgsForm::Parenthesized,
                });
                self.frames.push(ElixirParseFrame::ItemList {
                    cursor: ElixirListCursor {
                        container: args,
                        last_child: NO_NODE,
                        kw_node: NO_NODE,
                        kw_last: NO_NODE,
                        kind: ElixirListKind::StabParenArgs,
                    },
                });
                return Ok(());
            }
        }
        let args = self.alloc_node(
            ElixirNodeKind::Arguments,
            start_tok.start,
            start_tok.start,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::StabAfterArgs {
            stab,
            owner,
            form: ElixirStabArgsForm::Bare,
        });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: args,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: ElixirListKind::StabArgs,
            },
        });
        Ok(())
    }

    /// Lift a trailing top-level `when` guard out of bare stab `arguments` into `When(args, guard)`.
    fn lift_bare_stab_when(&mut self, args: u32) -> Result<u32, ParseError> {
        let args_idx = NodeIndex::try_from(args)?;
        let SiblingLink::Node(last_idx) = self.draft.get(args_idx)?.last_child() else {
            return Ok(args);
        };
        let last_node = *self.draft.get(last_idx)?;
        if last_node.kind() != ElixirNodeKind::BinaryOperator
            || last_node.meta().op != ElixirOperator::When
        {
            return Ok(args);
        }
        let SiblingLink::Node(when_left_idx) = last_node.first_child() else {
            return Ok(args);
        };
        let when_left_node = *self.draft.get(when_left_idx)?;
        let SiblingLink::Node(when_right_idx) = when_left_node.next_sibling() else {
            return Ok(args);
        };
        let detached_last = self.draft.detach_last_child(args_idx)?;
        debug_assert_eq!(
            detached_last,
            SiblingLink::Node(last_idx),
            "detached trailing when node must match last_idx"
        );
        let detached_left = self.draft.detach_first_child(last_idx)?;
        debug_assert_eq!(
            detached_left,
            SiblingLink::Node(when_left_idx),
            "detached when lhs must match when_left_idx"
        );
        let detached_right = self.draft.detach_first_child(last_idx)?;
        debug_assert_eq!(
            detached_right,
            SiblingLink::Node(when_right_idx),
            "detached when rhs must match when_right_idx"
        );
        self.draft
            .append_child_with_field(args_idx, when_left_idx, ElixirField::None)?;
        self.draft.get_mut(args_idx)?.set_end(when_left_node.end());
        let right_field = self.draft.get(when_right_idx)?.field();
        self.draft
            .append_child_with_field(last_idx, args_idx, ElixirField::Left)?;
        self.draft
            .append_child_with_field(last_idx, when_right_idx, right_field)?;
        Ok(u32::from(last_idx))
    }

    fn enter_stab_body(&mut self, stab: u32, owner: ElixirStabOwner) -> Result<(), ParseError> {
        let arrow = self.expect(ElixirLexKind::OpArrow, "expected `->` in stab clause")?;
        self.set_end(stab, arrow.end)?;
        let next = self.cur();
        let body = self.alloc_node(
            ElixirNodeKind::Body,
            next.start,
            next.start,
            ElixirOperator::None,
        )?;
        self.frames
            .push(ElixirParseFrame::StabFinish { stab, body });
        self.frames.push(ElixirParseFrame::BlockSeq {
            container: body,
            last_child: NO_NODE,
            kind: ElixirBlockKind::StabBody(owner),
            sep: ElixirSepState::Start,
        });
        Ok(())
    }
}
