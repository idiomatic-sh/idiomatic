//! Strictly iterative Haskell pattern parser (zero recursion).

use crate::arena;
use crate::fields::Field;
use crate::frames::{HsExprFrame, HsParenContext, HsPatFrame, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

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
            if has_top_level_view_arrow(parser) == LexFlag::Yes {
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
fn has_top_level_view_arrow(parser: &HsParserState<'_>) -> LexFlag {
    let mut idx = parser.pos;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LBrace | LexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == LexKind::Arrow {
            return LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::Comma
                | LexKind::RParen
                | LexKind::RBracket
                | LexKind::RBrace
                | LexKind::RUnboxed
                | LexKind::DoubleColon
                | LexKind::Equals
                | LexKind::LeftArrow
                | LexKind::Pipe
                | LexKind::Semicolon
                | LexKind::Eof
                | LexKind::Backslash
        ) {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    LexFlag::No
}

/// Optional `:: Type` suffix after a full pattern.
pub(super) fn pat_maybe_suffix(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let pat = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_pat(HsPatFrame::BuildPatExplicitType { pat });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(pat);
    Ok(())
}

/// Wrap pattern + type in `NodeKind::ExplicitType`.
pub(super) fn build_pat_explicit_type(
    parser: &mut HsParserState<'_>,
    pat: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, pat)?.start,
        arena::draft_span(parser.draft, ty)?.end,
    );
    let node = parser.alloc(NodeKind::ExplicitType, Field::None, start, end)?;
    parser.attach(node, pat, Field::Pattern)?;
    parser.attach(node, ty, Field::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Check for right-associative infix pattern operator (`x : xs`, `a :+: b`, ``a `Con` b``).
pub(super) fn pat_after_infix_lhs(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if is_pat_infix_op(parser) == LexFlag::Yes {
        let op_node = state_atoms::parse_infix_op(parser, Field::Operator)?;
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
fn is_pat_infix_op(parser: &HsParserState<'_>) -> LexFlag {
    let tok = parser.cur();
    if tok.kind == LexKind::ConSym {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::Backtick {
        let next = parser.peek(HsTokPos(1_usize));
        if next.kind == LexKind::ConId {
            let qual_segs = parser.count_qual_prefix_at(parser.pos.add_one());
            if qual_segs.0 == 0_usize {
                return LexFlag::Yes;
            }
            let final_tok = parser.tok_at(
                parser
                    .pos
                    .add_one()
                    .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
            );
            if final_tok.kind == LexKind::ConId {
                return LexFlag::Yes;
            }
        }
        return LexFlag::No;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        let final_tok = parser.tok_at(
            parser
                .pos
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
        );
        if final_tok.kind == LexKind::ConSym {
            return LexFlag::Yes;
        }
    }
    LexFlag::No
}

/// Build right-associative `NodeKind::Infix` pattern.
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
    let node = parser.alloc(NodeKind::Infix, Field::None, start, end)?;
    parser.attach(node, lhs, Field::LeftOperand)?;
    parser.attach(node, op_node, Field::Operator)?;
    parser.attach(node, rhs, Field::RightOperand)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Whether `parser.pos` can start an atomic pattern (used for constructor application and function/lambda params).
pub(crate) fn can_start_pat_atom(parser: &HsParserState<'_>) -> LexFlag {
    if parser.at_layout_boundary() == LexFlag::Yes {
        return LexFlag::No;
    }
    let tok = parser.cur();
    if matches!(
        tok.kind,
        LexKind::VarId
            | LexKind::ConId
            | LexKind::Underscore
            | LexKind::IntLit
            | LexKind::FloatLit
            | LexKind::CharLit
            | LexKind::StringLit
            | LexKind::LParen
            | LexKind::LBracket
            | LexKind::LUnboxed
            | LexKind::Bang
            | LexKind::Tilde
            | LexKind::Quasiquote
    ) {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::Minus
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::IntLit | LexKind::FloatLit
        )
    {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::At
        && tok.no_space_before() == LexFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        return LexFlag::Yes;
    }
    LexFlag::No
}

/// Loop left-associative constructor application patterns (`Just x`, `Foo _ _ _`).
pub(super) fn pat_app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    let func_node = *arena::draft_node(parser.draft, func)?;
    let is_con_head = matches!(
        func_node.kind(),
        NodeKind::Constructor | NodeKind::Qualified | NodeKind::Apply
    );
    if !is_con_head || can_start_pat_atom(parser) == LexFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == LexKind::At {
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

/// Combine constructor head and argument pattern into `NodeKind::Apply`.
pub(super) fn build_pat_apply(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
) -> Result<(), ParseError> {
    let arg = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, func)?.start,
        arena::draft_span(parser.draft, arg)?.end,
    );
    let app = parser.alloc(NodeKind::Apply, Field::None, start, end)?;
    parser.attach(app, func, Field::Function)?;
    parser.attach(app, arg, Field::Argument)?;
    parser.result = HsOptionalIdx::At(app);
    Ok(())
}

/// Parse one atomic Haskell pattern.
pub(super) fn start_pat_atom(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let tok = parser.cur();

    if tok.kind == LexKind::Bang {
        let bang = parser.bump();
        parser.push_pat(HsPatFrame::BuildPrefixPat {
            kind: NodeKind::Strict,
            prefix_start: bang.start,
        });
        parser.push_pat(HsPatFrame::StartPatAtom);
        return Ok(());
    }
    if tok.kind == LexKind::Tilde {
        let tilde = parser.bump();
        parser.push_pat(HsPatFrame::BuildPrefixPat {
            kind: NodeKind::Irrefutable,
            prefix_start: tilde.start,
        });
        parser.push_pat(HsPatFrame::StartPatAtom);
        return Ok(());
    }
    if tok.kind == LexKind::Minus
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::IntLit | LexKind::FloatLit
        )
    {
        let minus = parser.bump();
        let lit = state_atoms::parse_literal(parser, Field::Number)?;
        let lit_span = arena::draft_span(parser.draft, lit)?;
        let neg = parser.alloc(NodeKind::Negation, Field::None, minus.start, lit_span.end)?;
        parser.attach(neg, lit, Field::Number)?;
        parser.result = HsOptionalIdx::At(neg);
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::None)?;
        if parser.cur().kind == LexKind::LBrace {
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
    kind: LexKind,
) -> Result<(), ParseError> {
    if kind == LexKind::VarId {
        let var_tok = parser.bump();
        let var_node = parser.alloc(NodeKind::Variable, Field::None, var_tok.start, var_tok.end)?;
        if parser.cur().kind == LexKind::At
            && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
        {
            parser.advance();
            parser.push_pat(HsPatFrame::BuildAsPat { var_node });
            parser.push_pat(HsPatFrame::StartPatAtom);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(var_node);
        return Ok(());
    }
    if kind == LexKind::ConId {
        let con_tok = parser.bump();
        let con = parser.alloc(
            NodeKind::Constructor,
            Field::None,
            con_tok.start,
            con_tok.end,
        )?;
        if parser.cur().kind == LexKind::LBrace {
            return start_pat_record(parser, con);
        }
        parser.result = HsOptionalIdx::At(con);
        return Ok(());
    }
    if kind == LexKind::Underscore {
        let wc = parser.bump();
        let node = parser.alloc(NodeKind::Wildcard, Field::None, wc.start, wc.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(
        kind,
        LexKind::IntLit | LexKind::FloatLit | LexKind::CharLit | LexKind::StringLit
    ) {
        parser.result = HsOptionalIdx::At(state_atoms::parse_literal(parser, Field::None)?);
        return Ok(());
    }
    if kind == LexKind::Quasiquote {
        parser.result = HsOptionalIdx::At(state_atoms::parse_quasiquote(parser, Field::None)?);
        return Ok(());
    }
    if kind == LexKind::LBracket {
        let open = parser.bump();
        let list = parser.alloc(NodeKind::List, Field::None, open.start, open.end)?;
        if parser.cur().kind == LexKind::RBracket {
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
    if matches!(kind, LexKind::LParen | LexKind::LUnboxed) {
        return start_paren_pat(parser);
    }
    Err(parser.error_here())
}

/// Start `(...)` or `(# ... #)` pattern, including `()`, `(><)`, view patterns `(f -> p)`, `(p)`, and `(p1, p2)`.
pub(super) fn start_paren_pat(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    let form = if open.kind == LexKind::LUnboxed {
        HsTupleForm::Unboxed
    } else {
        HsTupleForm::Boxed
    };
    let close_kind = match form {
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };

    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let kind = match form {
            HsTupleForm::Unboxed => NodeKind::UnboxedUnit,
            HsTupleForm::Boxed => NodeKind::Unit,
        };
        let node = parser.alloc(kind, Field::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if form == HsTupleForm::Boxed && state_atoms::is_infix_op_here(parser) == LexFlag::Yes {
        let after_op = state_atoms::infix_op_end_idx(parser);
        if parser.tok_at(after_op).kind == LexKind::RParen {
            let op_node = state_atoms::parse_infix_op(parser, Field::None)?;
            let close = parser.expect(LexKind::RParen)?;
            let pid = parser.alloc(NodeKind::PrefixId, Field::None, open.start, close.end)?;
            parser.attach(pid, op_node, Field::None)?;
            parser.result = HsOptionalIdx::At(pid);
            return Ok(());
        }
    }

    if form == HsTupleForm::Unboxed && parser.cur().kind == LexKind::Pipe {
        let sum = parser.alloc(NodeKind::UnboxedSum, Field::None, open.start, open.end)?;
        while parser.cur().kind == LexKind::Pipe {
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
        parser.expect_token(LexKind::Arrow)?;
        parser.push_pat(HsPatFrame::BuildViewPat { expr: view_expr });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    let rhs_pat = parser.take_result()?;
    let (start, end) = (
        arena::draft_span(parser.draft, expr)?.start,
        arena::draft_span(parser.draft, rhs_pat)?.end,
    );
    let vp = parser.alloc(NodeKind::ViewPattern, Field::None, start, end)?;
    parser.attach(vp, expr, Field::Expression)?;
    parser.attach(vp, rhs_pat, Field::Pattern)?;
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
    let node = parser.alloc(NodeKind::AsPattern, Field::None, start, end)?;
    parser.attach(node, var_node, Field::Bind)?;
    parser.attach(node, inner, Field::Pattern)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Finish `Strict` (`!pat`) or `Irrefutable` (`~pat`).
pub(super) fn build_prefix_pat(
    parser: &mut HsParserState<'_>,
    kind: NodeKind,
    prefix_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let inner_span = arena::draft_span(parser.draft, inner)?;
    let node = parser.alloc(kind, Field::None, prefix_start, inner_span.end)?;
    parser.attach(node, inner, Field::Pattern)?;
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
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let (kind, field) = match form {
            HsTupleForm::Unboxed => (NodeKind::UnboxedTuple, Field::Element),
            HsTupleForm::Boxed => (NodeKind::Parens, Field::Pattern),
        };
        let node = parser.alloc(kind, Field::None, lparen_start, close.end)?;
        parser.attach(node, first, field)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(parser.cur().kind, LexKind::Comma | LexKind::Pipe) {
        let kind = match form {
            HsTupleForm::Unboxed if parser.cur().kind == LexKind::Pipe => NodeKind::UnboxedSum,
            HsTupleForm::Unboxed => NodeKind::UnboxedTuple,
            HsTupleForm::Boxed => NodeKind::Tuple,
        };
        let tuple = parser.alloc(kind, Field::None, lparen_start, parser.prev_end())?;
        parser.attach(tuple, first, Field::Element)?;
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
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };
    while form == HsTupleForm::Unboxed && parser.cur().kind == LexKind::Pipe {
        parser.advance();
    }
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        arena::expand_end(parser.draft, tuple, close.end)?;
        parser.result = HsOptionalIdx::At(tuple);
        return Ok(());
    }
    if parser.cur().kind == LexKind::Comma {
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
    parser.attach(tuple, elem, Field::Element)
}

/// Loop remaining elements of `[p1, p2]` list pattern.
pub(super) fn pat_list_loop(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::RBracket {
        let close = parser.bump();
        arena::expand_end(parser.draft, list, close.end)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    if parser.cur().kind == LexKind::Comma {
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
    parser.attach(list, elem, Field::Element)
}

/// Start parsing a record pattern `Con { a = pat, b, .. }`.
pub(super) fn start_pat_record(
    parser: &mut HsParserState<'_>,
    con: HsDraftNodeId,
) -> Result<(), ParseError> {
    let con_span = arena::draft_span(parser.draft, con)?;
    let open = parser.expect(LexKind::LBrace)?;
    let rec = parser.alloc(NodeKind::Record, Field::None, con_span.start, open.end)?;
    parser.attach(rec, con, Field::Constructor)?;
    parser.push_pat(HsPatFrame::PatRecordLoop { rec });
    Ok(())
}

/// Loop record field patterns `f = p`, `NamedFieldPuns` `f`, and `RecordWildCards` `..`.
pub(super) fn pat_record_loop(
    parser: &mut HsParserState<'_>,
    rec: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::Comma {
        parser.advance();
    }
    if parser.cur().kind == LexKind::RBrace {
        let close = parser.bump();
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    if parser.cur().kind == LexKind::DotDot {
        let dd = parser.bump();
        let all = parser.alloc(NodeKind::AllNames, Field::None, dd.start, dd.end)?;
        parser.attach(rec, all, Field::None)?;
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
        }
        let close = parser.expect(LexKind::RBrace)?;
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    let field_start = parser.cur().start;
    let name_node = if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        state_atoms::parse_qualified_ident(parser, Field::None)?
    } else {
        let id_tok = parser.expect(LexKind::VarId)?;
        parser.alloc(NodeKind::Variable, Field::None, id_tok.start, id_tok.end)?
    };
    let name_span = arena::draft_span(parser.draft, name_node)?;
    let fpat = parser.alloc(
        NodeKind::FieldPattern,
        Field::RecordSlot,
        field_start,
        name_span.end,
    )?;
    parser.attach(fpat, name_node, Field::None)?;
    parser.attach(rec, fpat, Field::RecordSlot)?;
    if parser.cur().kind == LexKind::Equals {
        parser.advance();
        parser.push_pat(HsPatFrame::PatRecordLoop { rec });
        parser.push_pat(HsPatFrame::PatRecordFieldDone { field_pat: fpat });
        parser.push_pat(HsPatFrame::StartPatViewAllowed);
        return Ok(());
    }
    parser.push_pat(HsPatFrame::PatRecordLoop { rec });
    Ok(())
}

/// Attach field pattern RHS to `NodeKind::FieldPattern`.
pub(super) fn pat_record_field_done(
    parser: &mut HsParserState<'_>,
    field_pat: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat = parser.take_result()?;
    parser.attach(field_pat, pat, Field::Pattern)
}
