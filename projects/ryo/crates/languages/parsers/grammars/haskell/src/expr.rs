//! Strictly iterative Haskell expression parser: infix, application, atoms, postfix projections, and splices.

use crate::arena;
use crate::expr_blocks;
use crate::expr_delims;
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Dispatch one expression-related `HsExprFrame`.
pub(crate) fn step_expr(
    parser: &mut HsParserState<'_>,
    frame: HsExprFrame,
) -> Result<(), ParseError> {
    match frame {
        HsExprFrame::StartExpr { paren_ctx } => start_expr(parser, paren_ctx),
        HsExprFrame::ExprMaybeTypeSig => expr_maybe_type_sig(parser),
        HsExprFrame::BuildExplicitType { expr } => build_explicit_type(parser, expr),
        HsExprFrame::StartInfixExpr { paren_ctx } => start_infix_expr(parser, paren_ctx),
        HsExprFrame::ExprAfterInfixLhs { paren_ctx } => expr_after_infix_lhs(parser, paren_ctx),
        HsExprFrame::BuildInfix { lhs, op_node } => build_infix(parser, lhs, op_node),
        HsExprFrame::BuildNegation { minus_start } => build_negation(parser, minus_start),
        HsExprFrame::AppLoop => app_loop(parser),
        HsExprFrame::BuildApply { func } => build_apply(parser, func),
        HsExprFrame::BuildTypeApp { func, at_start } => build_type_app(parser, func, at_start),
        HsExprFrame::PostfixLoop => postfix_loop(parser),
        HsExprFrame::RecordFieldsLoop { rec, lbrace_start } => {
            expr_delims::record_fields_loop(parser, rec, lbrace_start)
        }
        HsExprFrame::RecordFieldAfterExpr { update } => {
            expr_delims::record_field_after_expr(parser, update)
        }
        HsExprFrame::ParenAfterFirst { lparen_start, form } => {
            expr_delims::paren_after_first(parser, lparen_start, form)
        }
        HsExprFrame::TupleLoop { tuple, form } => expr_delims::tuple_loop(parser, tuple, form),
        HsExprFrame::TupleAppendElem { tuple } => expr_delims::tuple_append_elem(parser, tuple),
        HsExprFrame::FinishRightSection {
            lparen_start,
            op_node,
        } => expr_delims::finish_right_section(parser, lparen_start, op_node),
        HsExprFrame::BracketAfterFirst { lbrack_start } => {
            expr_delims::bracket_after_first(parser, lbrack_start)
        }
        HsExprFrame::BracketAfterSecond {
            lbrack_start,
            first,
        } => expr_delims::bracket_after_second(parser, lbrack_start, first),
        HsExprFrame::ListLoop { list } => expr_delims::list_loop(parser, list),
        HsExprFrame::ListAppendElem { list } => expr_delims::list_append_elem(parser, list),
        HsExprFrame::FinishArithSeq { seq } => expr_delims::finish_arith_seq(parser, seq),
        HsExprFrame::FinishParenSplice { splice } => finish_paren_splice(parser, splice),
    }
}

/// Start parsing a full expression (`infix [:: Type]`), collapsing frame pushes on simple leaf atoms.
pub(super) fn start_expr(
    parser: &mut HsParserState<'_>,
    paren_ctx: HsParenContext,
) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == HaskellFlag::No
            && can_start_app_arg(parser) == HaskellFlag::No
            && (parser.at_layout_boundary() == HaskellFlag::Yes
                || (state_atoms::is_infix_op_here(parser) == HaskellFlag::No
                    && parser.cur().kind != HaskellLexKind::DoubleColon))
        {
            parser.result = HsOptionalIdx::At(leaf);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(leaf);
        parser.push_expr(HsExprFrame::ExprMaybeTypeSig);
        parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        if has_postfix_here(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        } else {
            // Infix operator or `::` follows immediately.
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::ExprMaybeTypeSig);
    parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
    start_neg_or_app(parser)
}

/// Check for optional `:: Type` type annotation after an infix expression.
pub(super) fn expr_maybe_type_sig(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        parser.push_expr(HsExprFrame::BuildExplicitType { expr });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(expr);
    Ok(())
}

/// Wrap `expr` and its type into `HaskellNodeKind::ExplicitType`.
pub(super) fn build_explicit_type(
    parser: &mut HsParserState<'_>,
    expr: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    let expr_span = arena::draft_span(parser.draft, expr)?;
    let ty_span = arena::draft_span(parser.draft, ty)?;
    let node = parser.alloc(
        HaskellNodeKind::ExplicitType,
        HaskellField::None,
        expr_span.start,
        ty_span.end,
    )?;
    parser.attach(node, expr, HaskellField::Expression)?;
    parser.attach(node, ty, HaskellField::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Start an infix expression chain: parse left operand (negation/app/block), then check for infix operator.
pub(super) fn start_infix_expr(
    parser: &mut HsParserState<'_>,
    paren_ctx: HsParenContext,
) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == HaskellFlag::No
            && can_start_app_arg(parser) == HaskellFlag::No
            && (parser.at_layout_boundary() == HaskellFlag::Yes
                || state_atoms::is_infix_op_here(parser) == HaskellFlag::No)
        {
            parser.result = HsOptionalIdx::At(leaf);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(leaf);
        parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        if has_postfix_here(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        } else {
            // Infix operator follows immediately.
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
    start_neg_or_app(parser)
}

/// Check whether an infix operator follows the left operand; if so, build right-associative `HaskellNodeKind::Infix`.
pub(super) fn expr_after_infix_lhs(
    parser: &mut HsParserState<'_>,
    paren_ctx: HsParenContext,
) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if state_atoms::is_infix_op_here(parser) == HaskellFlag::Yes {
        if paren_ctx == HsParenContext::AllowSection {
            let after_op = state_atoms::infix_op_end_idx(parser);
            if parser.tok_at(after_op).kind == HaskellLexKind::RParen {
                parser.result = HsOptionalIdx::At(lhs);
                return Ok(());
            }
        }
        let op_node = state_atoms::parse_infix_op(parser, HaskellField::Operator)?;
        parser.push_expr(HsExprFrame::BuildInfix { lhs, op_node });
        parser.push_expr(HsExprFrame::StartInfixExpr { paren_ctx });
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(lhs);
    Ok(())
}

/// Combine left operand, operator, and right operand into `HaskellNodeKind::Infix`.
pub(super) fn build_infix(
    parser: &mut HsParserState<'_>,
    lhs: HsDraftNodeId,
    op_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    let lhs_span = arena::draft_span(parser.draft, lhs)?;
    let rhs_span = arena::draft_span(parser.draft, rhs)?;
    let node = parser.alloc(
        HaskellNodeKind::Infix,
        HaskellField::None,
        lhs_span.start,
        rhs_span.end,
    )?;
    parser.attach(node, lhs, HaskellField::LeftOperand)?;
    parser.attach(node, op_node, HaskellField::Operator)?;
    parser.attach(node, rhs, HaskellField::RightOperand)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Parse unary negation `- e`, block-intro expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`), or application.
pub(super) fn start_neg_or_app(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == HaskellLexKind::Minus {
        let minus = parser.bump();
        parser.push_expr(HsExprFrame::BuildNegation {
            minus_start: minus.start,
        });
        return start_app_expr(parser);
    }
    if is_block_expr_start(parser) == HaskellFlag::Yes {
        return expr_blocks::start_block_expr(parser);
    }
    start_app_expr(parser)
}

/// Wrap `parser.result` in `HaskellNodeKind::Negation` (`HaskellField::Number` for numeric literal, else `HaskellField::Expression`).
pub(super) fn build_negation(
    parser: &mut HsParserState<'_>,
    minus_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let inner_node = *arena::draft_node(parser.draft, inner)?;
    let field = if inner_node.kind() == HaskellNodeKind::Literal {
        HaskellField::Number
    } else {
        HaskellField::Expression
    };
    let neg = parser.alloc(
        HaskellNodeKind::Negation,
        HaskellField::None,
        minus_start,
        inner_node.end(),
    )?;
    parser.attach(neg, inner, field)?;
    parser.result = HsOptionalIdx::At(neg);
    Ok(())
}

/// Whether `parser.pos` starts a keyword/block expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`).
fn is_block_expr_start(parser: &HsParserState<'_>) -> HaskellFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        HaskellLexKind::Backslash
            | HaskellLexKind::KwIf
            | HaskellLexKind::KwCase
            | HaskellLexKind::KwLet
            | HaskellLexKind::KwDo
            | HaskellLexKind::KwMdo
    ) {
        return HaskellFlag::Yes;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        let final_tok = parser.tok_at(
            parser
                .pos
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
        );
        if matches!(final_tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
            return HaskellFlag::Yes;
        }
    }
    HaskellFlag::No
}

/// Start left-associative function application: parse atom+postfix, then loop arguments.
pub(super) fn start_app_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        parser.result = HsOptionalIdx::At(leaf);
        if has_postfix_here(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        } else {
            // Simple atom with no postfix or application arguments.
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::AppLoop);
    start_atom_expr(parser)
}

/// Whether `parser.pos` can start an argument in a function application (`f arg`).
fn can_start_app_arg(parser: &HsParserState<'_>) -> HaskellFlag {
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        return HaskellFlag::No;
    }
    let tok = parser.cur();
    if is_block_expr_start(parser) == HaskellFlag::Yes {
        return HaskellFlag::Yes;
    }
    if matches!(
        tok.kind,
        HaskellLexKind::VarId
            | HaskellLexKind::ConId
            | HaskellLexKind::IntLit
            | HaskellLexKind::FloatLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StringLit
            | HaskellLexKind::LParen
            | HaskellLexKind::LBracket
            | HaskellLexKind::LUnboxed
            | HaskellLexKind::Underscore
            | HaskellLexKind::ImplicitVar
            | HaskellLexKind::Label
            | HaskellLexKind::Quasiquote
            | HaskellLexKind::ThQuote
            | HaskellLexKind::ThTypedQuote
            | HaskellLexKind::Tick
            | HaskellLexKind::DoubleTick
    ) {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::At
        && tok.no_space_before() == HaskellFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
    {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::Dollar
        && tok.no_space_before() == HaskellFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::LParen | HaskellLexKind::VarId
        )
    {
        return HaskellFlag::Yes;
    }
    HaskellFlag::No
}

/// Loop left-associative `Apply` arguments (`f a b c`).
pub(super) fn app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    if can_start_app_arg(parser) == HaskellFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::At {
        let at_tok = parser.bump();
        parser.push_expr(HsExprFrame::AppLoop);
        parser.push_expr(HsExprFrame::BuildTypeApp {
            func,
            at_start: at_tok.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if is_block_expr_start(parser) == HaskellFlag::Yes {
        parser.push_expr(HsExprFrame::AppLoop);
        parser.push_expr(HsExprFrame::BuildApply { func });
        return expr_blocks::start_block_expr(parser);
    }
    if let HsOptionalIdx::At(arg) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == HaskellFlag::Yes {
            parser.result = HsOptionalIdx::At(arg);
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::BuildApply { func });
            parser.push_expr(HsExprFrame::PostfixLoop);
            return Ok(());
        }
        let func_span = arena::draft_span(parser.draft, func)?;
        let arg_span = arena::draft_span(parser.draft, arg)?;
        let app = parser.alloc(
            HaskellNodeKind::Apply,
            HaskellField::None,
            func_span.start,
            arg_span.end,
        )?;
        parser.attach(app, func, HaskellField::Function)?;
        parser.attach(app, arg, HaskellField::Argument)?;
        parser.result = HsOptionalIdx::At(app);
        if can_start_app_arg(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::AppLoop);
    parser.push_expr(HsExprFrame::BuildApply { func });
    start_atom_expr(parser)
}

/// Combine callee and argument into left-associative `HaskellNodeKind::Apply`.
pub(super) fn build_apply(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
) -> Result<(), ParseError> {
    let arg = parser.take_result()?;
    let func_span = arena::draft_span(parser.draft, func)?;
    let arg_span = arena::draft_span(parser.draft, arg)?;
    let app = parser.alloc(
        HaskellNodeKind::Apply,
        HaskellField::None,
        func_span.start,
        arg_span.end,
    )?;
    parser.attach(app, func, HaskellField::Function)?;
    parser.attach(app, arg, HaskellField::Argument)?;
    parser.result = HsOptionalIdx::At(app);
    Ok(())
}

/// Combine callee and `@Type` into `Apply(func, TypeApplication(ty))`.
pub(super) fn build_type_app(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
    at_start: SourceOffset,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    let ty_span = arena::draft_span(parser.draft, ty)?;
    let tapp = parser.alloc(
        HaskellNodeKind::TypeApplication,
        HaskellField::Argument,
        at_start,
        ty_span.end,
    )?;
    parser.attach(tapp, ty, HaskellField::Type)?;
    let func_span = arena::draft_span(parser.draft, func)?;
    let app = parser.alloc(
        HaskellNodeKind::Apply,
        HaskellField::None,
        func_span.start,
        ty_span.end,
    )?;
    parser.attach(app, func, HaskellField::Function)?;
    parser.attach(app, tapp, HaskellField::Argument)?;
    parser.result = HsOptionalIdx::At(app);
    Ok(())
}

/// Whether a postfix `.field` projection or `{ f = e }` record update immediately follows.
#[inline]
fn has_postfix_here(parser: &HsParserState<'_>) -> HaskellFlag {
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        return HaskellFlag::No;
    }
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::LBrace {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::Dot
        && tok.no_space_before() == HaskellFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
    {
        return HaskellFlag::Yes;
    }
    HaskellFlag::No
}

/// Synchronously parse a simple leaf or qualified atomic expression without pushing any continuation frames.
#[inline]
pub(super) fn try_parse_leaf_atom(
    parser: &mut HsParserState<'_>,
) -> Result<HsOptionalIdx, ParseError> {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::ConId {
        let qual_segs = parser.count_qual_prefix_at(parser.pos);
        if qual_segs.0 > 0_usize {
            let final_tok = parser.tok_at(
                parser
                    .pos
                    .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
            );
            if matches!(final_tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
                return Ok(HsOptionalIdx::Absent);
            }
            return Ok(HsOptionalIdx::At(state_atoms::parse_qualified_ident(
                parser,
                HaskellField::None,
            )?));
        }
        let con = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::None,
            con.start,
            con.end,
        )?));
    }
    if matches!(
        tok.kind,
        HaskellLexKind::IntLit
            | HaskellLexKind::FloatLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StringLit
    ) {
        return Ok(HsOptionalIdx::At(state_atoms::parse_literal(
            parser,
            HaskellField::None,
        )?));
    }
    if tok.kind == HaskellLexKind::Quasiquote {
        return Ok(HsOptionalIdx::At(state_atoms::parse_quasiquote(
            parser,
            HaskellField::None,
        )?));
    }
    let leaf_kind = if tok.kind == HaskellLexKind::VarId {
        HaskellNodeKind::Variable
    } else if tok.kind == HaskellLexKind::Underscore {
        HaskellNodeKind::Wildcard
    } else if tok.kind == HaskellLexKind::ImplicitVar {
        HaskellNodeKind::ImplicitVariable
    } else if tok.kind == HaskellLexKind::Label {
        HaskellNodeKind::Label
    } else if tok.kind == HaskellLexKind::ThQuote {
        HaskellNodeKind::Quote
    } else if tok.kind == HaskellLexKind::ThTypedQuote {
        HaskellNodeKind::TypedQuote
    } else {
        return Ok(HsOptionalIdx::Absent);
    };
    let consumed = parser.bump();
    Ok(HsOptionalIdx::At(parser.alloc(
        leaf_kind,
        HaskellField::None,
        consumed.start,
        consumed.end,
    )?))
}

/// Parse one atomic expression and push `PostfixLoop` for `.field` projections and `{ f = e }` record updates.
pub(super) fn start_atom_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        parser.result = HsOptionalIdx::At(leaf);
        if has_postfix_here(parser) == HaskellFlag::Yes {
            parser.push_expr(HsExprFrame::PostfixLoop);
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::PostfixLoop);
    let tok = parser.cur();

    if matches!(tok.kind, HaskellLexKind::Tick | HaskellLexKind::DoubleTick) {
        return parse_th_quoted_name(parser);
    }
    if tok.kind == HaskellLexKind::Dollar {
        return parse_dollar_splice(parser);
    }
    if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
        return expr_delims::start_paren_expr(parser);
    }
    if tok.kind == HaskellLexKind::LBracket {
        return expr_delims::start_bracket_expr(parser);
    }
    Err(parser.error_here())
}

/// Parse Template Haskell quoted name (`'f`, `'Con`, `''Type`, `'(+)`, `'[]`).
pub(super) fn parse_th_quoted_name(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let tick = parser.bump();
    let qname = parser.alloc(
        HaskellNodeKind::ThQuotedName,
        HaskellField::None,
        tick.start,
        tick.end,
    )?;
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let id_node = state_atoms::parse_qualified_ident(parser, HaskellField::None)?;
        parser.attach(qname, id_node, HaskellField::None)?;
    } else if parser.cur().kind == HaskellLexKind::LParen {
        parser.jump_past_delim();
        parser.expand_to_prev(qname, tick.start)?;
    } else if parser.cur().kind == HaskellLexKind::LBracket
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::RBracket
    {
        parser.advance();
        let close = parser.bump();
        arena::expand_end(parser.draft, qname, close.end)?;
    } else if parser.cur().kind != HaskellLexKind::Eof {
        let id_tok = parser.bump();
        let kind = if id_tok.kind == HaskellLexKind::ConId {
            HaskellNodeKind::Constructor
        } else if id_tok.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else if id_tok.kind == HaskellLexKind::VarSym {
            HaskellNodeKind::Operator
        } else {
            HaskellNodeKind::Variable
        };
        let child = parser.alloc(kind, HaskellField::None, id_tok.start, id_tok.end)?;
        parser.attach(qname, child, HaskellField::None)?;
    } else {
        return Err(parser.error_here());
    }
    parser.result = HsOptionalIdx::At(qname);
    Ok(())
}

/// Parse Template Haskell splice (`$x`, `$(expr)`, `$$x`, `$$(expr)`).
pub(super) fn parse_dollar_splice(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let dollar = parser.bump();
    if parser.cur().kind == HaskellLexKind::LParen {
        parser.advance();
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            dollar.end,
        )?;
        parser.push_expr(HsExprFrame::FinishParenSplice { splice });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Expression)?;
        let span = arena::draft_span(parser.draft, qual)?;
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            span.end,
        )?;
        parser.attach(splice, qual, HaskellField::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::VarId {
        let var_tok = parser.bump();
        let var = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::Expression,
            var_tok.start,
            var_tok.end,
        )?;
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            var_tok.end,
        )?;
        parser.attach(splice, var, HaskellField::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Finish `$(expr)` Template Haskell splice.
pub(super) fn finish_paren_splice(
    parser: &mut HsParserState<'_>,
    splice: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    let close = parser.expect(HaskellLexKind::RParen)?;
    parser.attach(splice, expr, HaskellField::Expression)?;
    arena::expand_end(parser.draft, splice, close.end)?;
    parser.result = HsOptionalIdx::At(splice);
    Ok(())
}

/// Postfix loop for `OverloadedRecordDot` (`e.f.g`) and record construction/update (`C { a = 1 }`).
pub(super) fn postfix_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let base = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        parser.result = HsOptionalIdx::At(base);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Dot
        && parser.cur().no_space_before() == HaskellFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
    {
        parser.advance();
        let fld = parser.bump();
        let base_span = arena::draft_span(parser.draft, base)?;
        let proj = parser.alloc(
            HaskellNodeKind::Projection,
            HaskellField::None,
            base_span.start,
            fld.end,
        )?;
        let fname = parser.alloc(
            HaskellNodeKind::FieldName,
            HaskellField::RecordSlot,
            fld.start,
            fld.end,
        )?;
        parser.attach(proj, base, HaskellField::Expression)?;
        parser.attach(proj, fname, HaskellField::RecordSlot)?;
        parser.result = HsOptionalIdx::At(proj);
        parser.push_expr(HsExprFrame::PostfixLoop);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::LBrace {
        let open = parser.bump();
        let base_node = *arena::draft_node(parser.draft, base)?;
        let rec = parser.alloc(
            HaskellNodeKind::Record,
            HaskellField::None,
            base_node.start(),
            open.end,
        )?;
        let base_field = if matches!(
            base_node.kind(),
            HaskellNodeKind::Constructor | HaskellNodeKind::Qualified
        ) {
            HaskellField::Constructor
        } else {
            HaskellField::Expression
        };
        parser.attach(rec, base, base_field)?;
        parser.push_expr(HsExprFrame::PostfixLoop);
        parser.push_expr(HsExprFrame::RecordFieldsLoop {
            rec,
            lbrace_start: open.start,
        });
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(base);
    Ok(())
}
