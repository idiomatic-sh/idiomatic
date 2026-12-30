//! Strictly iterative Haskell pattern parser (zero recursion).

use crate::arena;
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsPatFrame, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Dispatch one pattern-related `HsPatFrame`.
pub(crate) fn step_pat(
    parser: &mut HsParserState<'_>,
    frame: HsPatFrame,
) -> Result<(), ParseError> {
    match frame {
        HsPatFrame::StartPatFull => {
            push_full_pat_chain(parser);
            Ok(())
        }
        HsPatFrame::StartPatViewAllowed => {
            if has_top_level_view_arrow(parser) == HaskellFlag::Yes {
                parser.push_pat(HsPatFrame::PatMaybeSuffix);
                parser.push_pat(HsPatFrame::BuildViewPat {
                    expr: HsDraftNodeId::NONE,
                });
                parser.push_expr(HsExprFrame::StartExpr {
                    paren_ctx: HsParenContext::Plain,
                });
                return Ok(());
            }
            push_full_pat_chain(parser);
            Ok(())
        }
        HsPatFrame::StartPatAtom => start_pat_atom(parser),
        HsPatFrame::PatMaybeSuffix => pat_maybe_suffix(parser),
        HsPatFrame::BuildPatExplicitType { pat } => build_pat_explicit_type(parser, pat),
        HsPatFrame::PatAfterInfixLhs => pat_after_infix_lhs(parser),
        HsPatFrame::BuildPatInfix { lhs, op_node } => build_pat_infix(parser, lhs, op_node),
        HsPatFrame::PatAppLoop => pat_app_loop(parser),
        HsPatFrame::BuildPatApply { func } => build_pat_apply(parser, func),
        HsPatFrame::BuildAsPat { var_node } => build_as_pat(parser, var_node),
        HsPatFrame::BuildPrefixPat { kind, prefix_start } => {
            build_prefix_pat(parser, kind, prefix_start)
        }
        HsPatFrame::BuildViewPat { expr } => build_view_pat(parser, expr),
        HsPatFrame::PatParenAfterFirst { lparen_start, form } => {
            pat_paren_after_first(parser, lparen_start, form)
        }
        HsPatFrame::PatTupleLoop { tuple, form } => pat_tuple_loop(parser, tuple, form),
        HsPatFrame::PatTupleAppend { tuple } => pat_tuple_append(parser, tuple),
        HsPatFrame::PatListLoop { list } => pat_list_loop(parser, list),
        HsPatFrame::PatListAppend { list } => pat_list_append(parser, list),
        HsPatFrame::PatRecordLoop { rec } => pat_record_loop(parser, rec),
        HsPatFrame::PatRecordFieldDone { field_pat } => pat_record_field_done(parser, field_pat),
    }
}

/// Schedule a full non-view pattern chain (`Atom -> AppLoop -> Infix -> :: Type`).
pub(super) fn push_full_pat_chain(parser: &mut HsParserState<'_>) {
    parser.push_pat(HsPatFrame::PatMaybeSuffix);
    parser.push_pat(HsPatFrame::PatAfterInfixLhs);
    parser.push_pat(HsPatFrame::PatAppLoop);
    parser.push_pat(HsPatFrame::StartPatAtom);
}

/// Detect whether a `ViewPattern` arrow `->` appears at depth 0 inside a paren/tuple element
/// before `,`, `)`, `]`, `}`, `::`, `=`, `<-`, `|`, `;`, or `\`.
fn has_top_level_view_arrow(parser: &HsParserState<'_>) -> HaskellFlag {
    let mut idx = parser.pos;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == HaskellLexKind::Arrow {
            return HaskellFlag::Yes;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::Comma
                | HaskellLexKind::RParen
                | HaskellLexKind::RBracket
                | HaskellLexKind::RBrace
                | HaskellLexKind::RUnboxed
                | HaskellLexKind::DoubleColon
                | HaskellLexKind::Equals
                | HaskellLexKind::LeftArrow
                | HaskellLexKind::Pipe
                | HaskellLexKind::Semicolon
                | HaskellLexKind::Eof
                | HaskellLexKind::Backslash
        ) {
            return HaskellFlag::No;
        }
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// Optional `:: Type` suffix after a full pattern.
pub(super) fn pat_maybe_suffix(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let pat = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        parser.push_pat(HsPatFrame::BuildPatExplicitType { pat });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(pat);
    Ok(())
}

/// Wrap pattern + type in `HaskellNodeKind::ExplicitType`.
pub(super) fn build_pat_explicit_type(
    parser: &mut HsParserState<'_>,
    pat: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, pat)?.start,
        arena::draft_span(parser.draft, ty)?.end,
    );
    let node = parser.alloc(
        HaskellNodeKind::ExplicitType,
        HaskellField::None,
        start,
        end,
    )?;
    parser.attach(node, pat, HaskellField::Pattern)?;
    parser.attach(node, ty, HaskellField::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Check for right-associative infix pattern operator (`x : xs`, `a :+: b`, ``a `Con` b``).
pub(super) fn pat_after_infix_lhs(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if is_pat_infix_op(parser) == HaskellFlag::Yes {
        let op_node = state_atoms::parse_infix_op(parser, HaskellField::Operator)?;
        parser.push_pat(HsPatFrame::BuildPatInfix { lhs, op_node });
        parser.push_pat(HsPatFrame::PatAfterInfixLhs);
        parser.push_pat(HsPatFrame::PatAppLoop);
        parser.push_pat(HsPatFrame::StartPatAtom);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(lhs);
    Ok(())
}

/// Whether current token is an infix constructor/pattern operator (`:`, `:+:`, `` `Con` ``, `M.:+:`).
fn is_pat_infix_op(parser: &HsParserState<'_>) -> HaskellFlag {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::ConSym {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::Backtick {
        let next = parser.peek(HsTokPos(1_usize));
        if next.kind == HaskellLexKind::ConId {
            let qual_segs = parser.count_qual_prefix_at(parser.pos.add_one());
            if qual_segs.0 == 0_usize {
                return HaskellFlag::Yes;
            }
            let final_tok = parser.tok_at(
                parser
                    .pos
                    .add_one()
                    .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
            );
            if final_tok.kind == HaskellLexKind::ConId {
                return HaskellFlag::Yes;
            }
        }
        return HaskellFlag::No;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        let final_tok = parser.tok_at(
            parser
                .pos
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
        );
        if final_tok.kind == HaskellLexKind::ConSym {
            return HaskellFlag::Yes;
        }
    }
    HaskellFlag::No
}

/// Build right-associative `HaskellNodeKind::Infix` pattern.
pub(super) fn build_pat_infix(
    parser: &mut HsParserState<'_>,
    lhs: HsDraftNodeId,
    op_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, lhs)?.start,
        arena::draft_span(parser.draft, rhs)?.end,
    );
    let node = parser.alloc(HaskellNodeKind::Infix, HaskellField::None, start, end)?;
    parser.attach(node, lhs, HaskellField::LeftOperand)?;
    parser.attach(node, op_node, HaskellField::Operator)?;
    parser.attach(node, rhs, HaskellField::RightOperand)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Whether `parser.pos` can start an atomic pattern (used for constructor application and function/lambda params).
pub(crate) fn can_start_pat_atom(parser: &HsParserState<'_>) -> HaskellFlag {
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        return HaskellFlag::No;
    }
    let tok = parser.cur();
    if matches!(
        tok.kind,
        HaskellLexKind::VarId
            | HaskellLexKind::ConId
            | HaskellLexKind::Underscore
            | HaskellLexKind::IntLit
            | HaskellLexKind::FloatLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StringLit
            | HaskellLexKind::LParen
            | HaskellLexKind::LBracket
            | HaskellLexKind::LUnboxed
            | HaskellLexKind::Bang
            | HaskellLexKind::Tilde
            | HaskellLexKind::Quasiquote
    ) {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::Minus
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::IntLit | HaskellLexKind::FloatLit
        )
    {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::At
        && tok.no_space_before() == HaskellFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
    {
        return HaskellFlag::Yes;
    }
    HaskellFlag::No
}

/// Loop left-associative constructor application patterns (`Just x`, `Foo _ _ _`).
pub(super) fn pat_app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    let func_node = *arena::draft_node(parser.draft, func)?;
    let is_con_head = matches!(
        func_node.kind(),
        HaskellNodeKind::Constructor | HaskellNodeKind::Qualified | HaskellNodeKind::Apply
    );
    if !is_con_head || can_start_pat_atom(parser) == HaskellFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::At {
        let at_tok = parser.bump();
        parser.push_pat(HsPatFrame::PatAppLoop);
        parser.push_expr(HsExprFrame::BuildTypeApp {
            func,
            at_start: at_tok.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    parser.push_pat(HsPatFrame::PatAppLoop);
    parser.push_pat(HsPatFrame::BuildPatApply { func });
    parser.push_pat(HsPatFrame::StartPatAtom);
    Ok(())
}

/// Combine constructor head and argument pattern into `HaskellNodeKind::Apply`.
pub(super) fn build_pat_apply(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
) -> Result<(), ParseError> {
    let arg = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, func)?.start,
        arena::draft_span(parser.draft, arg)?.end,
    );
    let app = parser.alloc(HaskellNodeKind::Apply, HaskellField::None, start, end)?;
    parser.attach(app, func, HaskellField::Function)?;
    parser.attach(app, arg, HaskellField::Argument)?;
    parser.result = HsOptionalIdx::At(app);
    Ok(())
}

/// Parse one atomic Haskell pattern.
pub(super) fn start_pat_atom(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let tok = parser.cur();

    if tok.kind == HaskellLexKind::Bang {
        let bang = parser.bump();
        parser.push_pat(HsPatFrame::BuildPrefixPat {
            kind: HaskellNodeKind::Strict,
            prefix_start: bang.start,
        });
        parser.push_pat(HsPatFrame::StartPatAtom);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::Tilde {
        let tilde = parser.bump();
        parser.push_pat(HsPatFrame::BuildPrefixPat {
            kind: HaskellNodeKind::Irrefutable,
            prefix_start: tilde.start,
        });
        parser.push_pat(HsPatFrame::StartPatAtom);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::Minus
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::IntLit | HaskellLexKind::FloatLit
        )
    {
        let minus = parser.bump();
        let lit = state_atoms::parse_literal(parser, HaskellField::Number)?;
        let lit_span = arena::draft_span(parser.draft, lit)?;
        let neg = parser.alloc(
            HaskellNodeKind::Negation,
            HaskellField::None,
            minus.start,
            lit_span.end,
        )?;
        parser.attach(neg, lit, HaskellField::Number)?;
        parser.result = HsOptionalIdx::At(neg);
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::None)?;
        if parser.cur().kind == HaskellLexKind::LBrace {
            return start_pat_record(parser, qual);
        }
        parser.result = HsOptionalIdx::At(qual);
        return Ok(());
    }

    start_pat_primary_atom(parser, tok.kind)
}

/// Parse variable, constructor, wildcard, literal, quasiquote, list, or paren pattern atom.
pub(super) fn start_pat_primary_atom(
    parser: &mut HsParserState<'_>,
    kind: HaskellLexKind,
) -> Result<(), ParseError> {
    if kind == HaskellLexKind::VarId {
        let var_tok = parser.bump();
        let var_node = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::None,
            var_tok.start,
            var_tok.end,
        )?;
        if parser.cur().kind == HaskellLexKind::At
            && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
        {
            parser.advance();
            parser.push_pat(HsPatFrame::BuildAsPat { var_node });
            parser.push_pat(HsPatFrame::StartPatAtom);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(var_node);
        return Ok(());
    }
    if kind == HaskellLexKind::ConId {
        let con_tok = parser.bump();
        let con = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::None,
            con_tok.start,
            con_tok.end,
        )?;
        if parser.cur().kind == HaskellLexKind::LBrace {
            return start_pat_record(parser, con);
        }
        parser.result = HsOptionalIdx::At(con);
        return Ok(());
    }
    if kind == HaskellLexKind::Underscore {
        let wc = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::Wildcard,
            HaskellField::None,
            wc.start,
            wc.end,
        )?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(
        kind,
        HaskellLexKind::IntLit
            | HaskellLexKind::FloatLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StringLit
    ) {
        parser.result = HsOptionalIdx::At(state_atoms::parse_literal(parser, HaskellField::None)?);
        return Ok(());
    }
    if kind == HaskellLexKind::Quasiquote {
        parser.result =
            HsOptionalIdx::At(state_atoms::parse_quasiquote(parser, HaskellField::None)?);
        return Ok(());
    }
    if kind == HaskellLexKind::LBracket {
        let open = parser.bump();
        let list = parser.alloc(
            HaskellNodeKind::List,
            HaskellField::None,
            open.start,
            open.end,
        )?;
        if parser.cur().kind == HaskellLexKind::RBracket {
            let close = parser.bump();
            arena::expand_span(parser.draft, list, open.start, close.end)?;
            parser.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        parser.push_pat(HsPatFrame::PatListLoop { list });
        parser.push_pat(HsPatFrame::PatListAppend { list });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    if matches!(kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
        return start_paren_pat(parser);
    }
    Err(parser.error_here())
}

/// Start `(...)` or `(# ... #)` pattern, including `()`, `(><)`, view patterns `(f -> p)`, `(p)`, and `(p1, p2)`.
pub(super) fn start_paren_pat(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    let form = if open.kind == HaskellLexKind::LUnboxed {
        HsTupleForm::Unboxed
    } else {
        HsTupleForm::Boxed
    };
    let close_kind = match form {
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };

    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let kind = match form {
            HsTupleForm::Unboxed => HaskellNodeKind::UnboxedUnit,
            HsTupleForm::Boxed => HaskellNodeKind::Unit,
        };
        let node = parser.alloc(kind, HaskellField::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if form == HsTupleForm::Boxed && state_atoms::is_infix_op_here(parser) == HaskellFlag::Yes {
        let after_op = state_atoms::infix_op_end_idx(parser);
        if parser.tok_at(after_op).kind == HaskellLexKind::RParen {
            let op_node = state_atoms::parse_infix_op(parser, HaskellField::None)?;
            let close = parser.expect(HaskellLexKind::RParen)?;
            let pid = parser.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::None,
                open.start,
                close.end,
            )?;
            parser.attach(pid, op_node, HaskellField::None)?;
            parser.result = HsOptionalIdx::At(pid);
            return Ok(());
        }
    }

    if form == HsTupleForm::Unboxed && parser.cur().kind == HaskellLexKind::Pipe {
        let sum = parser.alloc(
            HaskellNodeKind::UnboxedSum,
            HaskellField::None,
            open.start,
            open.end,
        )?;
        while parser.cur().kind == HaskellLexKind::Pipe {
            parser.advance();
        }
        parser.push_pat(HsPatFrame::PatTupleLoop {
            tuple: sum,
            form: HsTupleForm::Unboxed,
        });
        parser.push_pat(HsPatFrame::PatTupleAppend { tuple: sum });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }

    parser.push_pat(HsPatFrame::PatParenAfterFirst {
        lparen_start: open.start,
        form,
    });
    parser.push_pat(HsPatFrame::StartPatViewAllowed);
    Ok(())
}

/// Handle `ViewPattern` two-phase build: first capture `expr` + expect `->` + parse `pat`, then assemble `ViewPattern`.
pub(super) fn build_view_pat(
    parser: &mut HsParserState<'_>,
    expr: HsDraftNodeId,
) -> Result<(), ParseError> {
    if expr == HsDraftNodeId::NONE {
        let view_expr = parser.take_result()?;
        parser.expect_token(HaskellLexKind::Arrow)?;
        parser.push_pat(HsPatFrame::BuildViewPat { expr: view_expr });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    let rhs_pat = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, expr)?.start,
        arena::draft_span(parser.draft, rhs_pat)?.end,
    );
    let vp = parser.alloc(HaskellNodeKind::ViewPattern, HaskellField::None, start, end)?;
    parser.attach(vp, expr, HaskellField::Expression)?;
    parser.attach(vp, rhs_pat, HaskellField::Pattern)?;
    parser.result = HsOptionalIdx::At(vp);
    Ok(())
}

/// Finish `AsPattern` (`x@pat`).
pub(super) fn build_as_pat(
    parser: &mut HsParserState<'_>,
    var_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, var_node)?.start,
        arena::draft_span(parser.draft, inner)?.end,
    );
    let node = parser.alloc(HaskellNodeKind::AsPattern, HaskellField::None, start, end)?;
    parser.attach(node, var_node, HaskellField::Bind)?;
    parser.attach(node, inner, HaskellField::Pattern)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Finish `Strict` (`!pat`) or `Irrefutable` (`~pat`).
pub(super) fn build_prefix_pat(
    parser: &mut HsParserState<'_>,
    kind: HaskellNodeKind,
    prefix_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let inner_span = arena::draft_span(parser.draft, inner)?;
    let node = parser.alloc(kind, HaskellField::None, prefix_start, inner_span.end)?;
    parser.attach(node, inner, HaskellField::Pattern)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Finish `Parens` or `Tuple`/`UnboxedTuple`/`UnboxedSum` pattern after first element.
pub(super) fn pat_paren_after_first(
    parser: &mut HsParserState<'_>,
    lparen_start: SourceOffset,
    form: HsTupleForm,
) -> Result<(), ParseError> {
    let first = parser.take_result()?;
    let close_kind = match form {
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let (kind, field) = match form {
            HsTupleForm::Unboxed => (HaskellNodeKind::UnboxedTuple, HaskellField::Element),
            HsTupleForm::Boxed => (HaskellNodeKind::Parens, HaskellField::Pattern),
        };
        let node = parser.alloc(kind, HaskellField::None, lparen_start, close.end)?;
        parser.attach(node, first, field)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Comma | HaskellLexKind::Pipe
    ) {
        let kind = match form {
            HsTupleForm::Unboxed if parser.cur().kind == HaskellLexKind::Pipe => {
                HaskellNodeKind::UnboxedSum
            }
            HsTupleForm::Unboxed => HaskellNodeKind::UnboxedTuple,
            HsTupleForm::Boxed => HaskellNodeKind::Tuple,
        };
        let tuple = parser.alloc(kind, HaskellField::None, lparen_start, parser.prev_end())?;
        parser.attach(tuple, first, HaskellField::Element)?;
        parser.push_pat(HsPatFrame::PatTupleLoop { tuple, form });
        return Ok(());
    }
    Err(parser.error_here())
}

/// Loop remaining elements of a tuple or unboxed-sum pattern.
pub(super) fn pat_tuple_loop(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
    form: HsTupleForm,
) -> Result<(), ParseError> {
    let close_kind = match form {
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };
    while form == HsTupleForm::Unboxed && parser.cur().kind == HaskellLexKind::Pipe {
        parser.advance();
    }
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        arena::expand_end(parser.draft, tuple, close.end)?;
        parser.result = HsOptionalIdx::At(tuple);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
        if parser.cur().kind == close_kind {
            let close = parser.bump();
            arena::expand_end(parser.draft, tuple, close.end)?;
            parser.result = HsOptionalIdx::At(tuple);
            return Ok(());
        }
        parser.push_pat(HsPatFrame::PatTupleLoop { tuple, form });
        parser.push_pat(HsPatFrame::PatTupleAppend { tuple });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Append element to tuple pattern.
pub(super) fn pat_tuple_append(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
) -> Result<(), ParseError> {
    let elem = parser.take_result()?;
    parser.attach(tuple, elem, HaskellField::Element)
}

/// Loop remaining elements of `[p1, p2]` list pattern.
pub(super) fn pat_list_loop(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::RBracket {
        let close = parser.bump();
        arena::expand_end(parser.draft, list, close.end)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
        parser.push_pat(HsPatFrame::PatListLoop { list });
        parser.push_pat(HsPatFrame::PatListAppend { list });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Append element to list pattern.
pub(super) fn pat_list_append(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    let elem = parser.take_result()?;
    parser.attach(list, elem, HaskellField::Element)
}

/// Start parsing a record pattern `Con { a = pat, b, .. }`.
pub(super) fn start_pat_record(
    parser: &mut HsParserState<'_>,
    con: HsDraftNodeId,
) -> Result<(), ParseError> {
    let con_span = arena::draft_span(parser.draft, con)?;
    let open = parser.expect(HaskellLexKind::LBrace)?;
    let rec = parser.alloc(
        HaskellNodeKind::Record,
        HaskellField::None,
        con_span.start,
        open.end,
    )?;
    parser.attach(rec, con, HaskellField::Constructor)?;
    parser.push_pat(HsPatFrame::PatRecordLoop { rec });
    Ok(())
}

/// Loop record field patterns `f = p`, `NamedFieldPuns` `f`, and `RecordWildCards` `..`.
pub(super) fn pat_record_loop(
    parser: &mut HsParserState<'_>,
    rec: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
    }
    if parser.cur().kind == HaskellLexKind::RBrace {
        let close = parser.bump();
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::DotDot {
        let dd = parser.bump();
        let all = parser.alloc(
            HaskellNodeKind::AllNames,
            HaskellField::None,
            dd.start,
            dd.end,
        )?;
        parser.attach(rec, all, HaskellField::None)?;
        if parser.cur().kind == HaskellLexKind::Comma {
            parser.advance();
        }
        let close = parser.expect(HaskellLexKind::RBrace)?;
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    let field_start = parser.cur().start;
    let name_node = if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        state_atoms::parse_qualified_ident(parser, HaskellField::None)?
    } else {
        let id_tok = parser.expect(HaskellLexKind::VarId)?;
        parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::None,
            id_tok.start,
            id_tok.end,
        )?
    };
    let name_span = arena::draft_span(parser.draft, name_node)?;
    let fpat = parser.alloc(
        HaskellNodeKind::FieldPattern,
        HaskellField::RecordSlot,
        field_start,
        name_span.end,
    )?;
    parser.attach(fpat, name_node, HaskellField::None)?;
    parser.attach(rec, fpat, HaskellField::RecordSlot)?;
    if parser.cur().kind == HaskellLexKind::Equals {
        parser.advance();
        parser.push_pat(HsPatFrame::PatRecordLoop { rec });
        parser.push_pat(HsPatFrame::PatRecordFieldDone { field_pat: fpat });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    parser.push_pat(HsPatFrame::PatRecordLoop { rec });
    Ok(())
}

/// Attach field pattern RHS to `HaskellNodeKind::FieldPattern`.
pub(super) fn pat_record_field_done(
    parser: &mut HsParserState<'_>,
    field_pat: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat = parser.take_result()?;
    parser.attach(field_pat, pat, HaskellField::Pattern)
}
