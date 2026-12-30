//! Strictly iterative postfix (`.`, `(...)`, `[...]`, parenless calls, `do..end`) and infix operator parser.

use crate::constants::{
    ELIXIR_ERR_ACCESS_RBRACKET, ELIXIR_ERR_DOT_MEMBER, ELIXIR_ERR_RANGE_STEP,
    TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirExprCtx, ElixirListCursor,
    ElixirListKind, ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::{self, BP_DOT, ElixirInfixLookup, ElixirInfixOp, ElixirOperator};
use crate::parser_state::{
    DRAFT_FLAG_HAS_ARGS, DRAFT_FLAG_HAS_DO, DRAFT_FLAG_IS_RANGE, ElixirParserState,
};
use crate::schema::{
    BindingPower, DraftCallFlags, ElixirLexFlags, ExDraftNodeId, ExSyntaxMsg, ExTokPos,
};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{ParseError, SourceOffset};

/// Outcome of handling a postfix `.` operator on `lhs`.
pub(super) enum ElixirDotOutcome {
    /// Postfix `.` finished inline with updated `lhs` node index.
    Inline(ExDraftNodeId),
    /// Postfix `.` pushed continuation frames onto `state.frames`.
    Deferred,
}

/// Bundled context for `.{...}`, `.()`, and `."quoted"` deferred dot suffixes.
#[derive(Clone, Copy)]
pub(super) struct ElixirDeferredDotCtx {
    /// Draft index of left operand.
    lhs: ExDraftNodeId,
    /// Full-source start byte offset of `lhs`.
    lhs_start: SourceOffset,
    /// Full-source end byte offset of the `.` token.
    dot_end: SourceOffset,
    /// Enclosing expression loop context.
    expr: ElixirExprCtx,
}

/// Whether `kind` is a keyword that is valid as a field/function name after `.`.
const fn is_dot_keyword_ident(kind: ElixirLexKind) -> ElixirFlag {
    if matches!(
        kind,
        ElixirLexKind::Ident
            | ElixirLexKind::KwDo
            | ElixirLexKind::KwEnd
            | ElixirLexKind::KwFn
            | ElixirLexKind::KwAfter
            | ElixirLexKind::KwCatch
            | ElixirLexKind::KwElse
            | ElixirLexKind::KwRescue
            | ElixirLexKind::KwTrue
            | ElixirLexKind::KwFalse
            | ElixirLexKind::KwNil
            | ElixirLexKind::OpKwAnd
            | ElixirLexKind::OpKwOr
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpIn
            | ElixirLexKind::OpWhen
    ) {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Finish `UnaryOperator` after its operand expression completes.
pub(crate) fn step_unary_finish(
    state: &mut ElixirParserState<'_>,
    node: ExDraftNodeId,
) -> Result<(), ParseError> {
    let operand = state.pop_value()?;
    state.set_field(operand, ElixirField::Operand)?;
    state.link_first_child(node, operand)?;
    state.expand_span_to_child(node, operand)?;
    state.values.push(node);
    Ok(())
}

/// Finish `BinaryOperator` after its right operand expression completes.
pub(crate) fn step_binary_finish(
    state: &mut ElixirParserState<'_>,
    node: ExDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = state.pop_value()?;
    state.set_field(rhs, ElixirField::Right)?;
    state.push_tail_child(node, rhs)?;
    state.expand_span_to_child(node, rhs)?;
    state.values.push(node);
    Ok(())
}

/// Finish `AccessCall` after its subscript key expression completes and consume `]`.
pub(crate) fn step_access_finish(
    state: &mut ElixirParserState<'_>,
    node: ExDraftNodeId,
) -> Result<(), ParseError> {
    let key = state.pop_value()?;
    let rbrack = state.expect(
        ElixirLexKind::RBracket,
        ExSyntaxMsg(ELIXIR_ERR_ACCESS_RBRACKET),
    )?;
    state.set_field(key, ElixirField::Key)?;
    state.push_tail_child(node, key)?;
    state.set_end(node, rbrack.end)?;
    state.values.push(node);
    Ok(())
}

/// Finish `Dot` with tuple RHS (`A.B.{C, D}`).
pub(crate) fn step_dot_tuple_finish(
    state: &mut ElixirParserState<'_>,
    dot: ExDraftNodeId,
) -> Result<(), ParseError> {
    let tuple = state.pop_value()?;
    state.set_field(tuple, ElixirField::Right)?;
    state.push_tail_child(dot, tuple)?;
    state.expand_span_to_child(dot, tuple)?;
    state.values.push(dot);
    Ok(())
}

/// Finish `Dot` with quoted method name (`a."foo"`), wrapped in `Call`.
pub(crate) fn step_dot_quoted_finish(
    state: &mut ElixirParserState<'_>,
    dot: ExDraftNodeId,
    call: ExDraftNodeId,
) -> Result<(), ParseError> {
    let right = state.pop_value()?;
    state.set_field(right, ElixirField::Right)?;
    state.push_tail_child(dot, right)?;
    state.expand_span_to_child(dot, right)?;
    state.expand_span_to_child(call, dot)?;
    state.values.push(call);
    Ok(())
}

/// Attach completed `Arguments` to `Call`.
pub(crate) fn step_call_args_finish(
    state: &mut ElixirParserState<'_>,
    call: ExDraftNodeId,
) -> Result<(), ParseError> {
    let args = state.pop_value()?;
    state.push_tail_child(call, args)?;
    state.mark_call_flag(call, DraftCallFlags(DRAFT_FLAG_HAS_ARGS))?;
    state.expand_span_to_child(call, args)?;
    state.values.push(call);
    Ok(())
}

/// Attach completed `DoBlock` to `Call`.
pub(crate) fn step_do_block_finish(
    state: &mut ElixirParserState<'_>,
    call: ExDraftNodeId,
) -> Result<(), ParseError> {
    let do_block = state.pop_value()?;
    state.push_tail_child(call, do_block)?;
    state.mark_call_flag(call, DraftCallFlags(DRAFT_FLAG_HAS_DO))?;
    state.expand_span_to_child(call, do_block)?;
    state.values.push(call);
    Ok(())
}

/// Iteratively process postfix (`.`, `(...)`, `[...]`, parenless args, `do..end`) and binary ops.
pub(crate) fn step_expr_loop(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let ctx = ElixirExprCtx {
        min_bp,
        do_policy,
        comma_policy,
    };
    let mut lhs = state.pop_value()?;
    loop {
        let cur = state.cur();
        if cur.kind == ElixirLexKind::OpDot && BP_DOT >= ctx.min_bp {
            match handle_postfix_dot(state, lhs, ctx)? {
                ElixirDotOutcome::Inline(updated) => {
                    lhs = updated;
                    continue;
                }
                ElixirDotOutcome::Deferred => return Ok(()),
            }
        }
        if cur.kind == ElixirLexKind::LParen
            && cur.flags.has_any(ElixirLexFlags(
                TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE,
            )) == ElixirFlag::No
            && BP_DOT >= ctx.min_bp
            && can_take_paren_args(state, lhs)? == ElixirFlag::Yes
        {
            return push_paren_call(state, lhs, ctx);
        }
        if cur.kind == ElixirLexKind::LBracket
            && cur.flags.has_any(ElixirLexFlags(
                TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE,
            )) == ElixirFlag::No
            && BP_DOT >= ctx.min_bp
        {
            return push_access_call(state, lhs, ctx);
        }
        if ctx.comma_policy != ElixirCommaPolicy::NoParenless
            && can_take_parenless_args(state, lhs)? == ElixirFlag::Yes
            && operators::can_start_parenless_arg(cur, state.peek(ExTokPos(1_usize)))
                == ElixirFlag::Yes
        {
            return push_parenless_call(state, lhs, cur.start, ctx);
        }
        if state.can_attach_do_block(lhs, ctx.do_policy)? == ElixirFlag::Yes {
            return push_do_block(state, lhs, ctx);
        }
        let ElixirInfixLookup::Op(infix) =
            operators::classify_infix(cur, state.peek(ExTokPos(1_usize)))
        else {
            break;
        };
        if infix.left_bp < ctx.min_bp {
            break;
        }
        return push_binary_infix(state, lhs, infix, ctx);
    }
    state.values.push(lhs);
    Ok(())
}

/// Push frames for a parenthesized call `f(...)` or chained call.
pub(super) fn push_paren_call(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    ctx: ElixirExprCtx,
) -> Result<(), ParseError> {
    let dnode = *state.draft_slot(lhs)?;
    let reuse_call = dnode.kind() == ElixirNodeKind::Call
        && dnode
            .meta()
            .call_flags
            .has_any(DraftCallFlags(DRAFT_FLAG_HAS_ARGS | DRAFT_FLAG_HAS_DO))
            == ElixirFlag::No;
    let call = if reuse_call {
        lhs
    } else {
        state.set_field(lhs, ElixirField::Target)?;
        let wrapped = state.alloc_node(
            ElixirNodeKind::Call,
            dnode.start(),
            dnode.end(),
            ElixirOperator::None,
        )?;
        state.link_first_child(wrapped, lhs)?;
        wrapped
    };
    let lparen = state.bump();
    let args = state.alloc_node(
        ElixirNodeKind::Arguments,
        lparen.start,
        lparen.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.min_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    state.frames.push(ElixirParseFrame::CallArgsFinish { call });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: args,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: ElixirListKind::ParenArgs,
        },
    });
    Ok(())
}

/// Push frames for an access subscript `lhs[key]`.
pub(super) fn push_access_call(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    ctx: ElixirExprCtx,
) -> Result<(), ParseError> {
    let lhs_info = state.draft_info(lhs)?;
    let lbrack = state.bump();
    let access = state.alloc_node(
        ElixirNodeKind::AccessCall,
        lhs_info.start,
        lbrack.end,
        ElixirOperator::None,
    )?;
    state.set_field(lhs, ElixirField::Target)?;
    state.link_first_child(access, lhs)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.min_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    state
        .frames
        .push(ElixirParseFrame::AccessFinish { node: access });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BindingPower::ZERO,
        do_policy: ElixirDoBlockPolicy::Allow,
        comma_policy: ElixirCommaPolicy::SingleArgOnly,
    });
    Ok(())
}

/// Push frames for a parenless call `lhs arg1, arg2`.
pub(super) fn push_parenless_call(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    arg_start: SourceOffset,
    ctx: ElixirExprCtx,
) -> Result<(), ParseError> {
    let call = ensure_call_wrapper(state, lhs)?;
    let args = state.alloc_node(
        ElixirNodeKind::Arguments,
        arg_start,
        arg_start,
        ElixirOperator::None,
    )?;
    let list_kind = match ctx.comma_policy {
        ElixirCommaPolicy::AllowCommas => ElixirListKind::ParenlessArgs,
        ElixirCommaPolicy::SingleArgOnly => {
            if ctx.do_policy == ElixirDoBlockPolicy::Allow
                && state.has_do_before_delim() == ElixirFlag::Yes
            {
                ElixirListKind::ParenlessArgs
            } else {
                ElixirListKind::ParenlessSingleArg
            }
        }
        ElixirCommaPolicy::NoParenless => ElixirListKind::ParenlessSingleArg,
    };
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.min_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    state.frames.push(ElixirParseFrame::CallArgsFinish { call });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: args,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: list_kind,
        },
    });
    Ok(())
}

/// Push frames for a `do..end` block attached to `lhs`.
pub(super) fn push_do_block(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    ctx: ElixirExprCtx,
) -> Result<(), ParseError> {
    let call = ensure_call_wrapper(state, lhs)?;
    let do_tok = state.bump();
    let do_block = state.alloc_node(
        ElixirNodeKind::DoBlock,
        do_tok.start,
        do_tok.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.min_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    state.frames.push(ElixirParseFrame::DoBlockFinish { call });
    state.frames.push(ElixirParseFrame::BlockSeq {
        container: do_block,
        last_child: ExDraftNodeId::NONE,
        kind: ElixirBlockKind::DoBlock,
        sep: ElixirSepState::Start,
    });
    Ok(())
}

/// Push frames for a binary infix operator.
pub(super) fn push_binary_infix(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    infix: ElixirInfixOp,
    ctx: ElixirExprCtx,
) -> Result<(), ParseError> {
    if infix.op == ElixirOperator::Step && is_range_expr(state, lhs)? == ElixirFlag::No {
        return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_RANGE_STEP)));
    }
    let lhs_info = state.draft_info(lhs)?;
    let op_end = if infix.tok_count.0 == 2_u8 {
        let first_tok = state.bump();
        debug_assert_eq!(
            first_tok.kind,
            ElixirLexKind::OpKwNot,
            "2-token op starts with not"
        );
        state.bump().end
    } else {
        state.bump().end
    };
    let bin = state.alloc_node(
        ElixirNodeKind::BinaryOperator,
        lhs_info.start,
        op_end,
        infix.op,
    )?;
    if infix.op == ElixirOperator::Range {
        state.mark_call_flag(bin, DraftCallFlags(DRAFT_FLAG_IS_RANGE))?;
    }
    state.set_field(lhs, ElixirField::Left)?;
    state.link_first_child(bin, lhs)?;

    if matches!(infix.op, ElixirOperator::Bar | ElixirOperator::When)
        && state.cur().kind == ElixirLexKind::Keyword
    {
        let kw_start = state.cur().start;
        let kw = state.alloc_node(
            ElixirNodeKind::Keywords,
            kw_start,
            kw_start,
            ElixirOperator::None,
        )?;
        let kw_list_kind = if infix.op == ElixirOperator::Bar {
            ElixirListKind::BarKeywords
        } else {
            ElixirListKind::ParenlessArgs
        };
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        state
            .frames
            .push(ElixirParseFrame::BarKeywordsFinish { bar: bin });
        state.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: kw,
                last_child: ExDraftNodeId::NONE,
                kw_node: ExDraftNodeId::NONE,
                kw_last: ExDraftNodeId::NONE,
                kind: kw_list_kind,
            },
        });
        return Ok(());
    }

    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.min_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    state
        .frames
        .push(ElixirParseFrame::BinaryFinish { node: bin });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: infix.right_bp,
        do_policy: ctx.do_policy,
        comma_policy: ctx.comma_policy,
    });
    Ok(())
}

/// Parse a postfix `.` member access, alias chain, or deferred dot suffix.
pub(super) fn handle_postfix_dot(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    ctx: ElixirExprCtx,
) -> Result<ElixirDotOutcome, ParseError> {
    let lhs_info = state.draft_info(lhs)?;
    let dot_tok = state.bump();
    let next = state.cur();

    if next.kind == ElixirLexKind::Alias {
        let alias_tok = state.bump();
        if lhs_info.kind == ElixirNodeKind::Alias {
            state.set_end(lhs, alias_tok.end)?;
            return Ok(ElixirDotOutcome::Inline(lhs));
        }
        let right = state.alloc_node(
            ElixirNodeKind::Alias,
            alias_tok.start,
            alias_tok.end,
            ElixirOperator::None,
        )?;
        state.set_field(right, ElixirField::Right)?;
        let dot = state.alloc_node(
            ElixirNodeKind::Dot,
            lhs_info.start,
            alias_tok.end,
            ElixirOperator::Dot,
        )?;
        state.set_field(lhs, ElixirField::Left)?;
        state.link_two_children(dot, lhs, right)?;
        return Ok(ElixirDotOutcome::Inline(dot));
    }

    if is_dot_keyword_ident(next.kind) == ElixirFlag::Yes {
        let id_tok = state.bump();
        let right = state.alloc_node(
            ElixirNodeKind::Identifier,
            id_tok.start,
            id_tok.end,
            ElixirOperator::None,
        )?;
        return Ok(ElixirDotOutcome::Inline(wrap_dot_call(
            state,
            lhs,
            lhs_info.start,
            right,
            id_tok.end,
        )?));
    }

    if operators::is_operator_ident_kind(next.kind) == ElixirFlag::Yes {
        let op_tok = state.bump();
        let right = state.alloc_node(
            ElixirNodeKind::OperatorIdentifier,
            op_tok.start,
            op_tok.end,
            ElixirOperator::None,
        )?;
        return Ok(ElixirDotOutcome::Inline(wrap_dot_call(
            state,
            lhs,
            lhs_info.start,
            right,
            op_tok.end,
        )?));
    }

    let dot_ctx = ElixirDeferredDotCtx {
        lhs,
        lhs_start: lhs_info.start,
        dot_end: dot_tok.end,
        expr: ctx,
    };
    if next.kind == ElixirLexKind::LBrace {
        push_dot_tuple(state, dot_ctx)?;
        return Ok(ElixirDotOutcome::Deferred);
    }
    if next.kind == ElixirLexKind::LParen {
        push_dot_anon_call(state, dot_ctx)?;
        return Ok(ElixirDotOutcome::Deferred);
    }
    if matches!(
        next.kind,
        ElixirLexKind::StringStart | ElixirLexKind::CharlistStart
    ) {
        push_dot_quoted(state, dot_ctx)?;
        return Ok(ElixirDotOutcome::Deferred);
    }
    Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_DOT_MEMBER)))
}

/// Push frames for a `.{...}` alias tuple suffix.
pub(super) fn push_dot_tuple(
    state: &mut ElixirParserState<'_>,
    ctx: ElixirDeferredDotCtx,
) -> Result<(), ParseError> {
    let lbrace = state.bump();
    let dot = state.alloc_node(
        ElixirNodeKind::Dot,
        ctx.lhs_start,
        lbrace.end,
        ElixirOperator::Dot,
    )?;
    state.set_field(ctx.lhs, ElixirField::Left)?;
    state.link_first_child(dot, ctx.lhs)?;
    let tuple = state.alloc_node(
        ElixirNodeKind::Tuple,
        lbrace.start,
        lbrace.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.expr.min_bp,
        do_policy: ctx.expr.do_policy,
        comma_policy: ctx.expr.comma_policy,
    });
    state.frames.push(ElixirParseFrame::DotTupleFinish { dot });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: tuple,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: ElixirListKind::Tuple,
        },
    });
    Ok(())
}

/// Push frames for an anonymous function call `.()` suffix.
pub(super) fn push_dot_anon_call(
    state: &mut ElixirParserState<'_>,
    ctx: ElixirDeferredDotCtx,
) -> Result<(), ParseError> {
    let lparen = state.bump();
    let dot = state.alloc_node(
        ElixirNodeKind::Dot,
        ctx.lhs_start,
        ctx.dot_end,
        ElixirOperator::Dot,
    )?;
    state.set_field(ctx.lhs, ElixirField::Left)?;
    state.link_first_child(dot, ctx.lhs)?;
    state.set_field(dot, ElixirField::Target)?;
    let call = state.alloc_node(
        ElixirNodeKind::Call,
        ctx.lhs_start,
        lparen.end,
        ElixirOperator::None,
    )?;
    state.link_first_child(call, dot)?;
    let args = state.alloc_node(
        ElixirNodeKind::Arguments,
        lparen.start,
        lparen.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.expr.min_bp,
        do_policy: ctx.expr.do_policy,
        comma_policy: ctx.expr.comma_policy,
    });
    state.frames.push(ElixirParseFrame::CallArgsFinish { call });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: args,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: ElixirListKind::ParenArgs,
        },
    });
    Ok(())
}

/// Push frames for a quoted remote call `."foo"` or `.'foo'` suffix.
pub(super) fn push_dot_quoted(
    state: &mut ElixirParserState<'_>,
    ctx: ElixirDeferredDotCtx,
) -> Result<(), ParseError> {
    let open = state.bump();
    let dot = state.alloc_node(
        ElixirNodeKind::Dot,
        ctx.lhs_start,
        ctx.dot_end,
        ElixirOperator::Dot,
    )?;
    state.set_field(ctx.lhs, ElixirField::Left)?;
    state.link_first_child(dot, ctx.lhs)?;
    state.set_field(dot, ElixirField::Target)?;
    let call = state.alloc_node(
        ElixirNodeKind::Call,
        ctx.lhs_start,
        ctx.dot_end,
        ElixirOperator::None,
    )?;
    state.link_first_child(call, dot)?;
    let (q_node_kind, q_kind) = if open.kind == ElixirLexKind::StringStart {
        (ElixirNodeKind::String, ElixirQuotedLitKind::String)
    } else {
        (ElixirNodeKind::Charlist, ElixirQuotedLitKind::Charlist)
    };
    let qnode = state.alloc_node(q_node_kind, open.start, open.end, ElixirOperator::None)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp: ctx.expr.min_bp,
        do_policy: ctx.expr.do_policy,
        comma_policy: ctx.expr.comma_policy,
    });
    state
        .frames
        .push(ElixirParseFrame::DotQuotedFinish { dot, call });
    state.frames.push(ElixirParseFrame::QuotedLit {
        node: qnode,
        last_child: ExDraftNodeId::NONE,
        kind: q_kind,
    });
    Ok(())
}

/// Wrap `lhs.right` into `Call { target: Dot { left: lhs, right } }`.
pub(super) fn wrap_dot_call(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
    lhs_start: SourceOffset,
    right: ExDraftNodeId,
    end: SourceOffset,
) -> Result<ExDraftNodeId, ParseError> {
    state.set_field(right, ElixirField::Right)?;
    let dot = state.alloc_node(ElixirNodeKind::Dot, lhs_start, end, ElixirOperator::Dot)?;
    state.set_field(lhs, ElixirField::Left)?;
    state.link_two_children(dot, lhs, right)?;
    state.set_field(dot, ElixirField::Target)?;
    let call = state.alloc_node(ElixirNodeKind::Call, lhs_start, end, ElixirOperator::None)?;
    state.link_first_child(call, dot)?;
    Ok(call)
}

/// Check whether `lhs` is a `..` range expression (or parenthesized wrapper) in O(1).
fn is_range_expr(
    state: &ElixirParserState<'_>,
    lhs: ExDraftNodeId,
) -> Result<ElixirFlag, ParseError> {
    Ok(state
        .draft_slot(lhs)?
        .meta()
        .call_flags
        .has_any(DraftCallFlags(DRAFT_FLAG_IS_RANGE)))
}

/// Check whether `lhs` can accept parenthesized `(...)` call arguments in O(1).
fn can_take_paren_args(
    state: &ElixirParserState<'_>,
    lhs: ExDraftNodeId,
) -> Result<ElixirFlag, ParseError> {
    let kind = state.draft_slot(lhs)?.kind();
    let ok = matches!(
        kind,
        ElixirNodeKind::Identifier | ElixirNodeKind::OperatorIdentifier | ElixirNodeKind::Call
    );
    Ok(if ok { ElixirFlag::Yes } else { ElixirFlag::No })
}

/// Check whether `lhs` can accept parenless call arguments (`foo a, b` or `Mod.foo a`) in O(1).
fn can_take_parenless_args(
    state: &ElixirParserState<'_>,
    lhs: ExDraftNodeId,
) -> Result<ElixirFlag, ParseError> {
    let dnode = *state.draft_slot(lhs)?;
    let has_parts = dnode
        .meta()
        .call_flags
        .has_any(DraftCallFlags(DRAFT_FLAG_HAS_ARGS | DRAFT_FLAG_HAS_DO));
    if dnode.kind() == ElixirNodeKind::Identifier
        || (dnode.kind() == ElixirNodeKind::Call && has_parts == ElixirFlag::No)
    {
        return Ok(ElixirFlag::Yes);
    }
    Ok(ElixirFlag::No)
}

/// Ensure `lhs` is wrapped in an `ElixirNodeKind::Call` (reusing `lhs` if already a `Call`).
pub(super) fn ensure_call_wrapper(
    state: &mut ElixirParserState<'_>,
    lhs: ExDraftNodeId,
) -> Result<ExDraftNodeId, ParseError> {
    let info = state.draft_info(lhs)?;
    if info.kind == ElixirNodeKind::Call {
        return Ok(lhs);
    }
    state.set_field(lhs, ElixirField::Target)?;
    let call = state.alloc_node(
        ElixirNodeKind::Call,
        info.start,
        info.end,
        ElixirOperator::None,
    )?;
    state.link_first_child(call, lhs)?;
    Ok(call)
}
