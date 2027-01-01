//! Strictly iterative Haskell expression parser: infix, application, atoms, postfix projections, and splices.

use crate::arena;
use crate::expr_blocks;
use crate::expr_delims;
use crate::fields::Field;
use crate::frames::{HsExprFrame, HsParenContext, HsTypeFrame};
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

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
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == LexFlag::No
            && can_start_app_arg(parser) == LexFlag::No
            && (parser.at_layout_boundary() == LexFlag::Yes
                || (state_atoms::is_infix_op_here(parser) == LexFlag::No
                    && parser.cur().kind != LexKind::DoubleColon))
        {
            parser.result = HsOptionalIdx::At(leaf);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(leaf);
        parser.push_expr(HsExprFrame::ExprMaybeTypeSig);
        parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        if has_postfix_here(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == LexFlag::Yes {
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
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_expr(HsExprFrame::BuildExplicitType { expr });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(expr);
    Ok(())
}

/// Wrap `expr` and its type into `NodeKind::ExplicitType`.
pub(super) fn build_explicit_type(
    parser: &mut HsParserState<'_>,
    expr: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    let expr_span = arena::draft_span(parser.draft, expr)?;
    let ty_span = arena::draft_span(parser.draft, ty)?;
    let node = parser.alloc(
        NodeKind::ExplicitType,
        Field::None,
        expr_span.start,
        ty_span.end,
    )?;
    parser.attach(node, expr, Field::Expression)?;
    parser.attach(node, ty, Field::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Start an infix expression chain: parse left operand (negation/app/block), then check for infix operator.
pub(super) fn start_infix_expr(
    parser: &mut HsParserState<'_>,
    paren_ctx: HsParenContext,
) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == LexFlag::No
            && can_start_app_arg(parser) == LexFlag::No
            && (parser.at_layout_boundary() == LexFlag::Yes
                || state_atoms::is_infix_op_here(parser) == LexFlag::No)
        {
            parser.result = HsOptionalIdx::At(leaf);
            return Ok(());
        }
        parser.result = HsOptionalIdx::At(leaf);
        parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        if has_postfix_here(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        } else {
            // Infix operator follows immediately.
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
    start_neg_or_app(parser)
}

/// Check whether an infix operator follows the left operand; if so, build right-associative `NodeKind::Infix`.
pub(super) fn expr_after_infix_lhs(
    parser: &mut HsParserState<'_>,
    paren_ctx: HsParenContext,
) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if state_atoms::is_infix_op_here(parser) == LexFlag::Yes {
        if paren_ctx == HsParenContext::AllowSection {
            let after_op = state_atoms::infix_op_end_idx(parser);
            if parser.tok_at(after_op).kind == LexKind::RParen {
                parser.result = HsOptionalIdx::At(lhs);
                return Ok(());
            }
        }
        let op_node = state_atoms::parse_infix_op(parser, Field::Operator)?;
        parser.push_expr(HsExprFrame::BuildInfix { lhs, op_node });
        parser.push_expr(HsExprFrame::StartInfixExpr { paren_ctx });
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(lhs);
    Ok(())
}

/// Combine left operand, operator, and right operand into `NodeKind::Infix`.
pub(super) fn build_infix(
    parser: &mut HsParserState<'_>,
    lhs: HsDraftNodeId,
    op_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    let lhs_span = arena::draft_span(parser.draft, lhs)?;
    let rhs_span = arena::draft_span(parser.draft, rhs)?;
    let node = parser.alloc(NodeKind::Infix, Field::None, lhs_span.start, rhs_span.end)?;
    parser.attach(node, lhs, Field::LeftOperand)?;
    parser.attach(node, op_node, Field::Operator)?;
    parser.attach(node, rhs, Field::RightOperand)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Parse unary negation `- e`, block-intro expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`), or application.
pub(super) fn start_neg_or_app(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == LexKind::Minus {
        let minus = parser.bump();
        parser.push_expr(HsExprFrame::BuildNegation {
            minus_start: minus.start,
        });
        return start_app_expr(parser);
    }
    if is_block_expr_start(parser) == LexFlag::Yes {
        return expr_blocks::start_block_expr(parser);
    }
    start_app_expr(parser)
}

/// Wrap `parser.result` in `NodeKind::Negation` (`Field::Number` for numeric literal, else `Field::Expression`).
pub(super) fn build_negation(
    parser: &mut HsParserState<'_>,
    minus_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let inner_node = *arena::draft_node(parser.draft, inner)?;
    let field = if inner_node.kind() == NodeKind::Literal {
        Field::Number
    } else {
        Field::Expression
    };
    let neg = parser.alloc(
        NodeKind::Negation,
        Field::None,
        minus_start,
        inner_node.end(),
    )?;
    parser.attach(neg, inner, field)?;
    parser.result = HsOptionalIdx::At(neg);
    Ok(())
}

/// Whether `parser.pos` starts a keyword/block expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`).
fn is_block_expr_start(parser: &HsParserState<'_>) -> LexFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        LexKind::Backslash
            | LexKind::KwIf
            | LexKind::KwCase
            | LexKind::KwLet
            | LexKind::KwDo
            | LexKind::KwMdo
    ) {
        return LexFlag::Yes;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        let final_tok = parser.tok_at(
            parser
                .pos
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
        );
        if matches!(final_tok.kind, LexKind::KwDo | LexKind::KwMdo) {
            return LexFlag::Yes;
        }
    }
    LexFlag::No
}

/// Start left-associative function application: parse atom+postfix, then loop arguments.
pub(super) fn start_app_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        parser.result = HsOptionalIdx::At(leaf);
        if has_postfix_here(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::PostfixLoop);
        } else if can_start_app_arg(parser) == LexFlag::Yes {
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
fn can_start_app_arg(parser: &HsParserState<'_>) -> LexFlag {
    if parser.at_layout_boundary() == LexFlag::Yes {
        return LexFlag::No;
    }
    let tok = parser.cur();
    if is_block_expr_start(parser) == LexFlag::Yes {
        return LexFlag::Yes;
    }
    if matches!(
        tok.kind,
        LexKind::VarId
            | LexKind::ConId
            | LexKind::IntLit
            | LexKind::FloatLit
            | LexKind::CharLit
            | LexKind::StringLit
            | LexKind::LParen
            | LexKind::LBracket
            | LexKind::LUnboxed
            | LexKind::Underscore
            | LexKind::ImplicitVar
            | LexKind::Label
            | LexKind::Quasiquote
            | LexKind::ThQuote
            | LexKind::ThTypedQuote
            | LexKind::Tick
            | LexKind::DoubleTick
    ) {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::At
        && tok.no_space_before() == LexFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::Dollar
        && tok.no_space_before() == LexFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::LParen | LexKind::VarId
        )
    {
        return LexFlag::Yes;
    }
    LexFlag::No
}

/// Loop left-associative `Apply` arguments (`f a b c`).
pub(super) fn app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    if can_start_app_arg(parser) == LexFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == LexKind::At {
        let at_tok = parser.bump();
        parser.push_expr(HsExprFrame::AppLoop);
        parser.push_expr(HsExprFrame::BuildTypeApp {
            func,
            at_start: at_tok.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if is_block_expr_start(parser) == LexFlag::Yes {
        parser.push_expr(HsExprFrame::AppLoop);
        parser.push_expr(HsExprFrame::BuildApply { func });
        return expr_blocks::start_block_expr(parser);
    }
    if let HsOptionalIdx::At(arg) = try_parse_leaf_atom(parser)? {
        if has_postfix_here(parser) == LexFlag::Yes {
            parser.result = HsOptionalIdx::At(arg);
            parser.push_expr(HsExprFrame::AppLoop);
            parser.push_expr(HsExprFrame::BuildApply { func });
            parser.push_expr(HsExprFrame::PostfixLoop);
            return Ok(());
        }
        let func_span = arena::draft_span(parser.draft, func)?;
        let arg_span = arena::draft_span(parser.draft, arg)?;
        let app = parser.alloc(NodeKind::Apply, Field::None, func_span.start, arg_span.end)?;
        parser.attach(app, func, Field::Function)?;
        parser.attach(app, arg, Field::Argument)?;
        parser.result = HsOptionalIdx::At(app);
        if can_start_app_arg(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::AppLoop);
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::AppLoop);
    parser.push_expr(HsExprFrame::BuildApply { func });
    start_atom_expr(parser)
}

/// Combine callee and argument into left-associative `NodeKind::Apply`.
pub(super) fn build_apply(
    parser: &mut HsParserState<'_>,
    func: HsDraftNodeId,
) -> Result<(), ParseError> {
    let arg = parser.take_result()?;
    let func_span = arena::draft_span(parser.draft, func)?;
    let arg_span = arena::draft_span(parser.draft, arg)?;
    let app = parser.alloc(NodeKind::Apply, Field::None, func_span.start, arg_span.end)?;
    parser.attach(app, func, Field::Function)?;
    parser.attach(app, arg, Field::Argument)?;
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
        NodeKind::TypeApplication,
        Field::Argument,
        at_start,
        ty_span.end,
    )?;
    parser.attach(tapp, ty, Field::Type)?;
    let func_span = arena::draft_span(parser.draft, func)?;
    let app = parser.alloc(NodeKind::Apply, Field::None, func_span.start, ty_span.end)?;
    parser.attach(app, func, Field::Function)?;
    parser.attach(app, tapp, Field::Argument)?;
    parser.result = HsOptionalIdx::At(app);
    Ok(())
}

/// Whether a postfix `.field` projection or `{ f = e }` record update immediately follows.
#[inline]
fn has_postfix_here(parser: &HsParserState<'_>) -> LexFlag {
    if parser.at_layout_boundary() == LexFlag::Yes {
        return LexFlag::No;
    }
    let tok = parser.cur();
    if tok.kind == LexKind::LBrace {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::Dot
        && tok.no_space_before() == LexFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        return LexFlag::Yes;
    }
    LexFlag::No
}

/// Synchronously parse a simple leaf or qualified atomic expression without pushing any continuation frames.
#[inline]
pub(super) fn try_parse_leaf_atom(
    parser: &mut HsParserState<'_>,
) -> Result<HsOptionalIdx, ParseError> {
    let tok = parser.cur();
    if tok.kind == LexKind::ConId {
        let qual_segs = parser.count_qual_prefix_at(parser.pos);
        if qual_segs.0 > 0_usize {
            let final_tok = parser.tok_at(
                parser
                    .pos
                    .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
            );
            if matches!(final_tok.kind, LexKind::KwDo | LexKind::KwMdo) {
                return Ok(HsOptionalIdx::Absent);
            }
            return Ok(HsOptionalIdx::At(state_atoms::parse_qualified_ident(
                parser,
                Field::None,
            )?));
        }
        let con = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Constructor,
            Field::None,
            con.start,
            con.end,
        )?));
    }
    if matches!(
        tok.kind,
        LexKind::IntLit | LexKind::FloatLit | LexKind::CharLit | LexKind::StringLit
    ) {
        return Ok(HsOptionalIdx::At(state_atoms::parse_literal(
            parser,
            Field::None,
        )?));
    }
    if tok.kind == LexKind::Quasiquote {
        return Ok(HsOptionalIdx::At(state_atoms::parse_quasiquote(
            parser,
            Field::None,
        )?));
    }
    let leaf_kind = if tok.kind == LexKind::VarId {
        NodeKind::Variable
    } else if tok.kind == LexKind::Underscore {
        NodeKind::Wildcard
    } else if tok.kind == LexKind::ImplicitVar {
        NodeKind::ImplicitVariable
    } else if tok.kind == LexKind::Label {
        NodeKind::Label
    } else if tok.kind == LexKind::ThQuote {
        NodeKind::Quote
    } else if tok.kind == LexKind::ThTypedQuote {
        NodeKind::TypedQuote
    } else {
        return Ok(HsOptionalIdx::Absent);
    };
    let consumed = parser.bump();
    Ok(HsOptionalIdx::At(parser.alloc(
        leaf_kind,
        Field::None,
        consumed.start,
        consumed.end,
    )?))
}

/// Parse one atomic expression and push `PostfixLoop` for `.field` projections and `{ f = e }` record updates.
pub(super) fn start_atom_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if let HsOptionalIdx::At(leaf) = try_parse_leaf_atom(parser)? {
        parser.result = HsOptionalIdx::At(leaf);
        if has_postfix_here(parser) == LexFlag::Yes {
            parser.push_expr(HsExprFrame::PostfixLoop);
        }
        return Ok(());
    }
    parser.push_expr(HsExprFrame::PostfixLoop);
    let tok = parser.cur();

    if matches!(tok.kind, LexKind::Tick | LexKind::DoubleTick) {
        return parse_th_quoted_name(parser);
    }
    if tok.kind == LexKind::Dollar {
        return parse_dollar_splice(parser);
    }
    if matches!(tok.kind, LexKind::LParen | LexKind::LUnboxed) {
        return expr_delims::start_paren_expr(parser);
    }
    if tok.kind == LexKind::LBracket {
        return expr_delims::start_bracket_expr(parser);
    }
    Err(parser.error_here())
}

/// Parse Template Haskell quoted name (`'f`, `'Con`, `''Type`, `'(+)`, `'[]`).
pub(super) fn parse_th_quoted_name(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let tick = parser.bump();
    let qname = parser.alloc(NodeKind::ThQuotedName, Field::None, tick.start, tick.end)?;
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let id_node = state_atoms::parse_qualified_ident(parser, Field::None)?;
        parser.attach(qname, id_node, Field::None)?;
    } else if parser.cur().kind == LexKind::LParen {
        parser.jump_past_delim();
        parser.expand_to_prev(qname, tick.start)?;
    } else if parser.cur().kind == LexKind::LBracket
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::RBracket
    {
        parser.advance();
        let close = parser.bump();
        arena::expand_end(parser.draft, qname, close.end)?;
    } else if parser.cur().kind != LexKind::Eof {
        let id_tok = parser.bump();
        let kind = if id_tok.kind == LexKind::ConId {
            NodeKind::Constructor
        } else if id_tok.kind == LexKind::ConSym {
            NodeKind::ConstructorOperator
        } else if id_tok.kind == LexKind::VarSym {
            NodeKind::Operator
        } else {
            NodeKind::Variable
        };
        let child = parser.alloc(kind, Field::None, id_tok.start, id_tok.end)?;
        parser.attach(qname, child, Field::None)?;
    } else {
        return Err(parser.error_here());
    }
    parser.result = HsOptionalIdx::At(qname);
    Ok(())
}

/// Parse Template Haskell splice (`$x`, `$(expr)`, `$$x`, `$$(expr)`).
pub(super) fn parse_dollar_splice(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let dollar = parser.bump();
    if parser.cur().kind == LexKind::LParen {
        parser.advance();
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, dollar.end)?;
        parser.push_expr(HsExprFrame::FinishParenSplice { splice });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::Expression)?;
        let span = arena::draft_span(parser.draft, qual)?;
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, span.end)?;
        parser.attach(splice, qual, Field::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    if parser.cur().kind == LexKind::VarId {
        let var_tok = parser.bump();
        let var = parser.alloc(
            NodeKind::Variable,
            Field::Expression,
            var_tok.start,
            var_tok.end,
        )?;
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, var_tok.end)?;
        parser.attach(splice, var, Field::Expression)?;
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
    let close = parser.expect(LexKind::RParen)?;
    parser.attach(splice, expr, Field::Expression)?;
    arena::expand_end(parser.draft, splice, close.end)?;
    parser.result = HsOptionalIdx::At(splice);
    Ok(())
}

/// Postfix loop for `OverloadedRecordDot` (`e.f.g`) and record construction/update (`C { a = 1 }`).
pub(super) fn postfix_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let base = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::Yes {
        parser.result = HsOptionalIdx::At(base);
        return Ok(());
    }
    if parser.cur().kind == LexKind::Dot
        && parser.cur().no_space_before() == LexFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        parser.advance();
        let fld = parser.bump();
        let base_span = arena::draft_span(parser.draft, base)?;
        let proj = parser.alloc(NodeKind::Projection, Field::None, base_span.start, fld.end)?;
        let fname = parser.alloc(NodeKind::FieldName, Field::RecordSlot, fld.start, fld.end)?;
        parser.attach(proj, base, Field::Expression)?;
        parser.attach(proj, fname, Field::RecordSlot)?;
        parser.result = HsOptionalIdx::At(proj);
        parser.push_expr(HsExprFrame::PostfixLoop);
        return Ok(());
    }
    if parser.cur().kind == LexKind::LBrace {
        let open = parser.bump();
        let base_node = *arena::draft_node(parser.draft, base)?;
        let rec = parser.alloc(NodeKind::Record, Field::None, base_node.start(), open.end)?;
        let base_field = if matches!(
            base_node.kind(),
            NodeKind::Constructor | NodeKind::Qualified
        ) {
            Field::Constructor
        } else {
            Field::Expression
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
