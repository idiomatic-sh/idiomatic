//! Strictly iterative O(1)-stack Elixir block sequences (`do..end`, `fn..end`, `(...)`) and stab clauses.

use crate::constants::{
    ELIXIR_ERR_CLAUSE_BLOCK, ELIXIR_ERR_DO_BLOCK, ELIXIR_ERR_FN_EXPR, ELIXIR_ERR_FN_STAB,
    ELIXIR_ERR_INTERP_BLOCK, ELIXIR_ERR_PAREN_BLOCK, ELIXIR_ERR_SEP, ELIXIR_ERR_STAB_ARROW,
    TOK_FLAG_PRECEDED_BY_NEWLINE,
};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirSepState, ElixirStabArgsForm, ElixirStabOwner, ElixirSubBlockMatch,
};
use crate::operators::ElixirOperator;
use crate::parser_state::{DRAFT_FLAG_IS_RANGE, ElixirParserState};
use crate::schema::{
    BindingPower, DraftCallFlags, ElixirLexFlags, ExDraftNodeId, ExMatchDelim, ExSyntaxMsg,
};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{LeafClass, NodeIndex, ParseError, SiblingLink};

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
pub(super) enum ElixirSeqCheck {
    /// Block finished (or transitioned into a sub-block); caller returns immediately.
    Done,
    /// Block continues with another statement or stab clause.
    Continue,
}

/// Resume `BlockSeq` after one child item completed on `values`, then continue scanning.
pub(crate) fn step_block_seq_after(
    state: &mut ElixirParserState<'_>,
    container: ExDraftNodeId,
    last_child: ExDraftNodeId,
    kind: ElixirBlockKind,
) -> Result<(), ParseError> {
    let item = state.pop_value()?;
    let next_last = state.append_child(container, last_child, item)?;
    state.expand_span_to_child(container, item)?;
    step_block_seq(state, container, next_last, kind, ElixirSepState::AfterItem)
}

/// Iteratively parse the next statement or stab clause inside `container`.
pub(crate) fn step_block_seq(
    state: &mut ElixirParserState<'_>,
    container: ExDraftNodeId,
    last_child: ExDraftNodeId,
    kind: ElixirBlockKind,
    sep: ElixirSepState,
) -> Result<(), ParseError> {
    let mut saw_sep = state.prev_was_semicolon();
    while state.cur().kind == ElixirLexKind::Semicolon {
        let semi = state.bump();
        saw_sep = ElixirFlag::Yes;
        if kind != ElixirBlockKind::Source {
            state.set_end(container, semi.end)?;
        }
    }
    if state
        .cur()
        .flags
        .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_NEWLINE))
        == ElixirFlag::Yes
    {
        saw_sep = ElixirFlag::Yes;
    }

    if matches!(
        check_block_boundary(state, container, last_child, kind)?,
        ElixirSeqCheck::Done
    ) {
        return Ok(());
    }
    if matches!(kind, ElixirBlockKind::StabBody(_))
        && saw_sep == ElixirFlag::Yes
        && state.starts_stab_clause() == ElixirFlag::Yes
    {
        return Ok(());
    }

    if sep == ElixirSepState::AfterItem && saw_sep == ElixirFlag::No {
        return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_SEP)));
    }

    let stab_owner = match kind {
        ElixirBlockKind::DoBlock | ElixirBlockKind::SubBlock => {
            ElixirStabOwnerSlot::Present(ElixirStabOwner::DoOrSub)
        }
        ElixirBlockKind::AnonFn => ElixirStabOwnerSlot::Present(ElixirStabOwner::AnonFn),
        ElixirBlockKind::ParenBlock => ElixirStabOwnerSlot::Present(ElixirStabOwner::ParenBlock),
        ElixirBlockKind::Source | ElixirBlockKind::Interpolation | ElixirBlockKind::StabBody(_) => {
            ElixirStabOwnerSlot::Absent
        }
    };
    if kind == ElixirBlockKind::AnonFn {
        if state.starts_stab_clause() == ElixirFlag::No {
            return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_FN_STAB)));
        }
        state.frames.push(ElixirParseFrame::BlockSeqAfter {
            container,
            last_child,
            kind,
        });
        start_stab_clause(state, ElixirStabOwner::AnonFn)?;
        return Ok(());
    }
    state.frames.push(ElixirParseFrame::BlockSeqAfter {
        container,
        last_child,
        kind,
    });
    if let ElixirStabOwnerSlot::Present(owner) = stab_owner
        && state.starts_stab_clause() == ElixirFlag::Yes
    {
        start_stab_clause(state, owner)?;
        return Ok(());
    }
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BindingPower::ZERO,
        do_policy: ElixirDoBlockPolicy::Allow,
        comma_policy: ElixirCommaPolicy::AllowCommas,
    });
    Ok(())
}

/// Continue a `stab_clause` after its LHS arguments: parse optional `when guard`, `->`, and body.
pub(crate) fn step_stab_after_args(
    state: &mut ElixirParserState<'_>,
    stab: ExDraftNodeId,
    owner: ElixirStabOwner,
    form: ElixirStabArgsForm,
) -> Result<(), ParseError> {
    let args = state.pop_value()?;
    if state.cur().kind == ElixirLexKind::OpWhen {
        let when_tok = state.bump();
        debug_assert_eq!(when_tok.kind, ElixirLexKind::OpWhen, "expected when token");
        state
            .frames
            .push(ElixirParseFrame::StabAfterGuard { stab, args, owner });
        state.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BindingPower::ZERO,
            do_policy: ElixirDoBlockPolicy::DeferToOuter,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
        return Ok(());
    }
    let lhs = if form == ElixirStabArgsForm::Bare {
        lift_bare_stab_when(state, args)?
    } else {
        args
    };
    state.set_field(lhs, ElixirField::Left)?;
    state.link_first_child(stab, lhs)?;
    state.expand_span_to_child(stab, lhs)?;
    enter_stab_body(state, stab, owner)
}

/// Continue a parameterless `stab_clause` (`-> body`) directly into its body.
pub(crate) fn step_stab_after_empty_args(
    state: &mut ElixirParserState<'_>,
    stab: ExDraftNodeId,
    owner: ElixirStabOwner,
) -> Result<(), ParseError> {
    enter_stab_body(state, stab, owner)
}

/// Finish `BinaryOperator(When)` on a `stab_clause` LHS, consume `->`, and enter `Body`.
pub(crate) fn step_stab_after_guard(
    state: &mut ElixirParserState<'_>,
    stab: ExDraftNodeId,
    args: ExDraftNodeId,
    owner: ElixirStabOwner,
) -> Result<(), ParseError> {
    let guard = state.pop_value()?;
    let args_info = state.draft_info(args)?;
    let guard_info = state.draft_info(guard)?;
    let when_node = state.alloc_node(
        ElixirNodeKind::BinaryOperator,
        args_info.start,
        guard_info.end,
        ElixirOperator::When,
    )?;
    state.set_field(args, ElixirField::Left)?;
    state.set_field(guard, ElixirField::Right)?;
    state.link_two_children(when_node, args, guard)?;
    state.set_field(when_node, ElixirField::Left)?;
    state.link_first_child(stab, when_node)?;
    state.expand_span_to_child(stab, when_node)?;
    enter_stab_body(state, stab, owner)
}

/// Finalize a `stab_clause`, attaching `body` as `ElixirField::Right` if non-empty.
pub(crate) fn step_stab_finish(
    state: &mut ElixirParserState<'_>,
    stab: ExDraftNodeId,
    body: ExDraftNodeId,
) -> Result<(), ParseError> {
    let has_children = state.draft_slot(body)?.leaf_class() == LeafClass::Branch;
    if has_children {
        state.set_field(body, ElixirField::Right)?;
        state.push_tail_child(stab, body)?;
        state.expand_span_to_child(stab, body)?;
    }
    state.values.push(stab);
    Ok(())
}

/// Check whether `state.cur()` ends `kind` or transitions from `DoBlock` to a sub-block.
pub(super) fn check_block_boundary(
    state: &mut ElixirParserState<'_>,
    container: ExDraftNodeId,
    last_child: ExDraftNodeId,
    kind: ElixirBlockKind,
) -> Result<ElixirSeqCheck, ParseError> {
    let cur = state.cur();
    match kind {
        ElixirBlockKind::Source => {
            if cur.kind == ElixirLexKind::Eof {
                return Ok(ElixirSeqCheck::Done);
            }
        }
        ElixirBlockKind::DoBlock => {
            if cur.kind == ElixirLexKind::KwEnd {
                let end_tok = state.bump();
                state.set_end(container, end_tok.end)?;
                state.values.push(container);
                return Ok(ElixirSeqCheck::Done);
            }
            if let ElixirSubBlockMatch::Start(sub_kind) = sub_block_for_kind(cur.kind) {
                let kw = state.bump();
                let sub = state.alloc_node(sub_kind, kw.start, kw.end, ElixirOperator::None)?;
                state.frames.push(ElixirParseFrame::BlockSeqAfter {
                    container,
                    last_child,
                    kind: ElixirBlockKind::DoBlock,
                });
                state.frames.push(ElixirParseFrame::BlockSeq {
                    container: sub,
                    last_child: ExDraftNodeId::NONE,
                    kind: ElixirBlockKind::SubBlock,
                    sep: ElixirSepState::Start,
                });
                return Ok(ElixirSeqCheck::Done);
            }
            if cur.kind == ElixirLexKind::Eof {
                return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_DO_BLOCK)));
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
                state.values.push(container);
                return Ok(ElixirSeqCheck::Done);
            }
            if cur.kind == ElixirLexKind::Eof {
                return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_CLAUSE_BLOCK)));
            }
        }
        ElixirBlockKind::AnonFn => {
            if cur.kind == ElixirLexKind::KwEnd {
                if last_child == ExDraftNodeId::NONE {
                    return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_FN_STAB)));
                }
                let end_tok = state.bump();
                state.set_end(container, end_tok.end)?;
                state.values.push(container);
                return Ok(ElixirSeqCheck::Done);
            }
            if cur.kind == ElixirLexKind::Eof {
                return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_FN_EXPR)));
            }
        }
        ElixirBlockKind::ParenBlock => {
            if cur.kind == ElixirLexKind::RParen {
                return finish_paren_block(state, container);
            }
            if cur.kind == ElixirLexKind::Eof {
                return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_PAREN_BLOCK)));
            }
        }
        ElixirBlockKind::Interpolation => {
            if cur.kind == ElixirLexKind::InterpEnd {
                let rbrace = state.bump();
                state.set_end(container, rbrace.end)?;
                state.values.push(container);
                return Ok(ElixirSeqCheck::Done);
            }
            if cur.kind == ElixirLexKind::Eof {
                return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_INTERP_BLOCK)));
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

/// Close a parenthesized block, propagating `DRAFT_FLAG_IS_RANGE` for single-child `(a..b)`.
pub(super) fn finish_paren_block(
    state: &mut ElixirParserState<'_>,
    container: ExDraftNodeId,
) -> Result<ElixirSeqCheck, ParseError> {
    let rparen = state.bump();
    state.set_end(container, rparen.end)?;
    if let SiblingLink::Node(first_idx) = state.draft_slot(container)?.first_child() {
        let inner = *state.draft.get(first_idx)?;
        if inner.next_sibling() == SiblingLink::None
            && inner
                .meta()
                .call_flags
                .has_any(DraftCallFlags(DRAFT_FLAG_IS_RANGE))
                == ElixirFlag::Yes
        {
            state.mark_call_flag(container, DraftCallFlags(DRAFT_FLAG_IS_RANGE))?;
        }
    }
    state.values.push(container);
    Ok(ElixirSeqCheck::Done)
}

/// Begin parsing a `stab_clause` (`[args [when guard]] -> body`).
pub(super) fn start_stab_clause(
    state: &mut ElixirParserState<'_>,
    owner: ElixirStabOwner,
) -> Result<(), ParseError> {
    let start_tok = state.cur();
    let stab = state.alloc_node(
        ElixirNodeKind::StabClause,
        start_tok.start,
        start_tok.end,
        ElixirOperator::Arrow,
    )?;
    if start_tok.kind == ElixirLexKind::OpArrow {
        state
            .frames
            .push(ElixirParseFrame::StabAfterEmptyArgs { stab, owner });
        return Ok(());
    }
    if start_tok.kind == ElixirLexKind::LParen
        && let Some(&matched) = state.matching_delim.get(state.pos.0)
        && matched != ExMatchDelim::NONE
        && let Ok(close_idx) = matched.to_tok_pos()
    {
        let after_close = match state.tokens.get(close_idx.0.saturating_add(1_usize)) {
            Some(tok) => tok.kind,
            None => ElixirLexKind::Eof,
        };
        if matches!(after_close, ElixirLexKind::OpArrow | ElixirLexKind::OpWhen) {
            let lparen = state.bump();
            let args = state.alloc_node(
                ElixirNodeKind::Arguments,
                lparen.start,
                lparen.end,
                ElixirOperator::None,
            )?;
            state.frames.push(ElixirParseFrame::StabAfterArgs {
                stab,
                owner,
                form: ElixirStabArgsForm::Parenthesized,
            });
            state.frames.push(ElixirParseFrame::ItemList {
                cursor: ElixirListCursor {
                    container: args,
                    last_child: ExDraftNodeId::NONE,
                    kw_node: ExDraftNodeId::NONE,
                    kw_last: ExDraftNodeId::NONE,
                    kind: ElixirListKind::StabParenArgs,
                },
            });
            return Ok(());
        }
    }
    let args = state.alloc_node(
        ElixirNodeKind::Arguments,
        start_tok.start,
        start_tok.start,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::StabAfterArgs {
        stab,
        owner,
        form: ElixirStabArgsForm::Bare,
    });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: args,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: ElixirListKind::StabArgs,
        },
    });
    Ok(())
}

/// Lift a trailing top-level `when` guard out of bare stab `arguments` into `When(args, guard)`.
pub(super) fn lift_bare_stab_when(
    state: &mut ElixirParserState<'_>,
    args: ExDraftNodeId,
) -> Result<ExDraftNodeId, ParseError> {
    let args_idx = NodeIndex::try_from(args.0)?;
    let SiblingLink::Node(last_idx) = state.draft.get(args_idx)?.last_child() else {
        return Ok(args);
    };
    let last_node = *state.draft.get(last_idx)?;
    if last_node.kind() != ElixirNodeKind::BinaryOperator
        || last_node.meta().op != ElixirOperator::When
    {
        return Ok(args);
    }
    let SiblingLink::Node(when_left_idx) = last_node.first_child() else {
        return Ok(args);
    };
    let when_left_node = *state.draft.get(when_left_idx)?;
    let SiblingLink::Node(when_right_idx) = when_left_node.next_sibling() else {
        return Ok(args);
    };
    let detached_last = state.draft.detach_last_child(args_idx)?;
    debug_assert_eq!(
        detached_last,
        SiblingLink::Node(last_idx),
        "detached trailing when node must match last_idx"
    );
    let detached_left = state.draft.detach_first_child(last_idx)?;
    debug_assert_eq!(
        detached_left,
        SiblingLink::Node(when_left_idx),
        "detached when lhs must match when_left_idx"
    );
    let detached_right = state.draft.detach_first_child(last_idx)?;
    debug_assert_eq!(
        detached_right,
        SiblingLink::Node(when_right_idx),
        "detached when rhs must match when_right_idx"
    );
    state
        .draft
        .append_child_with_field(args_idx, when_left_idx, ElixirField::None)?;
    state.draft.get_mut(args_idx)?.set_end(when_left_node.end());
    let right_field = state.draft.get(when_right_idx)?.field();
    state
        .draft
        .append_child_with_field(last_idx, args_idx, ElixirField::Left)?;
    state
        .draft
        .append_child_with_field(last_idx, when_right_idx, right_field)?;
    Ok(ExDraftNodeId(u32::from(last_idx)))
}

/// Consume `->` and push `BlockSeq(StabBody)` + `StabFinish`.
pub(super) fn enter_stab_body(
    state: &mut ElixirParserState<'_>,
    stab: ExDraftNodeId,
    owner: ElixirStabOwner,
) -> Result<(), ParseError> {
    let arrow = state.expect(ElixirLexKind::OpArrow, ExSyntaxMsg(ELIXIR_ERR_STAB_ARROW))?;
    state.set_end(stab, arrow.end)?;
    let next = state.cur();
    let body = state.alloc_node(
        ElixirNodeKind::Body,
        next.start,
        next.start,
        ElixirOperator::None,
    )?;
    state
        .frames
        .push(ElixirParseFrame::StabFinish { stab, body });
    state.frames.push(ElixirParseFrame::BlockSeq {
        container: body,
        last_child: ExDraftNodeId::NONE,
        kind: ElixirBlockKind::StabBody(owner),
        sep: ElixirSepState::Start,
    });
    Ok(())
}
