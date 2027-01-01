//! Strictly iterative Haskell type expression parser (zero recursion).

use crate::arena;
use crate::constants::{
    HS_CTX_ANYCLASS, HS_CTX_FORALL, HS_CTX_STOCK, HS_CTX_VIA, HS_SYM_PERCENT, HS_SYM_STAR,
};
use crate::fields::Field;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use crate::ty_atoms;
use ryo_parser::tree::errors::ParseError;

/// Dispatch one type-related `HsTypeFrame`.
pub(crate) fn step_type(
    parser: &mut HsParserState<'_>,
    frame: HsTypeFrame,
) -> Result<(), ParseError> {
    match frame {
        HsTypeFrame::StartTypeFull => start_type_full(parser),
        HsTypeFrame::StartTypeConstraint => start_type_constraint(parser),
        HsTypeFrame::TypeConstraintAfterApp => type_constraint_after_app(parser),
        HsTypeFrame::StartTypeApp => {
            parser.push_type(HsTypeFrame::TypeAppLoop);
            parser.push_type(HsTypeFrame::StartTypeAtom);
            Ok(())
        }
        HsTypeFrame::StartTypeAtom => ty_atoms::start_type_atom(parser),
        HsTypeFrame::FinishForallType { forall } => finish_forall_type(parser, forall),
        HsTypeFrame::TypeAfterApp => type_after_app(parser),
        HsTypeFrame::BuildTypeBinary { lhs, op_node, kind } => {
            build_type_binary(parser, lhs, op_node, kind)
        }
        HsTypeFrame::TypeAppLoop => type_app_loop(parser),
        HsTypeFrame::BuildTypeApply { func } => build_type_apply(parser, func),
        HsTypeFrame::TypeParenAfterFirst { lparen_start, form } => {
            ty_atoms::type_paren_after_first(parser, lparen_start, form)
        }
        HsTypeFrame::TypeTupleLoop { tuple, form } => {
            ty_atoms::type_tuple_loop(parser, tuple, form)
        }
        HsTypeFrame::TypeTupleAppend { tuple } => ty_atoms::type_tuple_append(parser, tuple),
        HsTypeFrame::FinishListType { lbrack_start } => {
            ty_atoms::finish_list_type(parser, lbrack_start)
        }
        HsTypeFrame::TypeListLoop { list } => ty_atoms::type_list_loop(parser, list),
        HsTypeFrame::FinishFieldModType { kind, prefix_start } => {
            ty_atoms::finish_field_mod_type(parser, kind, prefix_start)
        }
        HsTypeFrame::FinishPromotedType { tick_start } => {
            ty_atoms::finish_promoted_type(parser, tick_start)
        }
    }
}

/// Begin parsing a full Haskell type (`forall`, implicit param, context, arrow, or application).
pub(super) fn start_type_full(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == LexKind::KwForallUnicode
        || parser.is_contextual(KeywordName(HS_CTX_FORALL))? == LexFlag::Yes
    {
        return start_forall_type(parser);
    }
    if parser.cur().kind == LexKind::ImplicitVar
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::DoubleColon
    {
        let var = parser.bump();
        parser.advance();
        let iv = parser.alloc(
            NodeKind::ImplicitVariable,
            Field::Implicit,
            var.start,
            var.end,
        )?;
        let ip = parser.alloc(NodeKind::ImplicitParameter, Field::None, var.start, var.end)?;
        parser.attach(ip, iv, Field::Implicit)?;
        parser.push_type(HsTypeFrame::TypeAfterApp);
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs: ip,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::ImplicitParameter,
        });
        parser.push_type(HsTypeFrame::StartTypeApp);
        return Ok(());
    }
    parser.push_type(HsTypeFrame::TypeAfterApp);
    parser.push_type(HsTypeFrame::StartTypeApp);
    Ok(())
}

/// Begin parsing a single constraint before `=>` (stops before `=>` and `->`).
pub(super) fn start_type_constraint(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == LexKind::ImplicitVar
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::DoubleColon
    {
        let var = parser.bump();
        parser.advance();
        let iv = parser.alloc(
            NodeKind::ImplicitVariable,
            Field::Implicit,
            var.start,
            var.end,
        )?;
        let ip = parser.alloc(NodeKind::ImplicitParameter, Field::None, var.start, var.end)?;
        parser.attach(ip, iv, Field::Implicit)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs: ip,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::ImplicitParameter,
        });
        parser.push_type(HsTypeFrame::StartTypeApp);
        return Ok(());
    }
    parser.push_type(HsTypeFrame::TypeConstraintAfterApp);
    parser.push_type(HsTypeFrame::StartTypeApp);
    Ok(())
}

/// Parse `forall vars . type` or `forall vars -> type` header, then push body type parse.
pub(super) fn start_forall_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let kw = if parser.cur().kind == LexKind::KwForallUnicode {
        parser.bump()
    } else {
        parser.bump_as_contextual(LexKind::KwForall)?
    };
    let forall_node = parser.alloc(NodeKind::Forall, Field::None, kw.start, kw.end)?;
    let vars_start = parser.cur().start;
    let qvars = parser.alloc(
        NodeKind::QuantifiedVariables,
        Field::Variables,
        vars_start,
        vars_start,
    )?;
    let mut has_vars = LexFlag::No;
    while !matches!(
        parser.cur().kind,
        LexKind::Dot | LexKind::Arrow | LexKind::Eof | LexKind::RParen | LexKind::RBracket
    ) {
        if parser.at_layout_boundary() == LexFlag::Yes {
            break;
        }
        let tok = parser.cur();
        if tok.kind == LexKind::LParen {
            parser.jump_past_delim();
            let binder = parser.alloc(
                NodeKind::TypeBinder,
                Field::None,
                tok.start,
                parser.prev_end(),
            )?;
            parser.attach(qvars, binder, Field::None)?;
            has_vars = LexFlag::Yes;
        } else if tok.kind == LexKind::LBrace {
            parser.jump_past_delim();
            let binder = parser.alloc(
                NodeKind::Inferred,
                Field::None,
                tok.start,
                parser.prev_end(),
            )?;
            parser.attach(qvars, binder, Field::None)?;
            has_vars = LexFlag::Yes;
        } else if tok.kind == LexKind::At {
            let at_tok = parser.bump();
            if parser.cur().kind == LexKind::VarId {
                let var_tok = parser.bump();
                let inv =
                    parser.alloc(NodeKind::Invisible, Field::None, at_tok.start, var_tok.end)?;
                parser.attach(qvars, inv, Field::None)?;
                has_vars = LexFlag::Yes;
            }
        } else {
            let id_tok = parser.bump();
            let var_node =
                parser.alloc(NodeKind::Variable, Field::None, id_tok.start, id_tok.end)?;
            parser.attach(qvars, var_node, Field::None)?;
            has_vars = LexFlag::Yes;
        }
    }
    if has_vars == LexFlag::Yes {
        parser.attach(forall_node, qvars, Field::Variables)?;
    }
    if matches!(parser.cur().kind, LexKind::Dot | LexKind::Arrow) {
        parser.advance();
    }
    parser.push_type(HsTypeFrame::FinishForallType {
        forall: forall_node,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Attach quantified body type to `NodeKind::Forall`.
pub(super) fn finish_forall_type(
    parser: &mut HsParserState<'_>,
    forall: HsDraftNodeId,
) -> Result<(), ParseError> {
    let body = parser.take_result()?;
    parser.attach(forall, body, Field::Type)?;
    parser.result = HsOptionalIdx::At(forall);
    Ok(())
}

/// Handle `=>`, `->`, linear `%m ->`, `::`, and infix type operators after a type application.
pub(super) fn type_after_app(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    let tok = parser.cur();
    if tok.kind == LexKind::FatArrow {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::Context,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == LexKind::Arrow {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::Function,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == LexKind::VarSym
        && parser.tok_text(tok)?.0 == HS_SYM_PERCENT
        && parser.peek(HsTokPos(2_usize)).kind == LexKind::Arrow
    {
        parser.advance();
        parser.advance();
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::LinearFunction,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if is_type_infix_op(parser) == LexFlag::Yes {
        let op_node = parse_type_infix_op(parser)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node,
            kind: NodeKind::Infix,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::Annotated,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(lhs);
    Ok(())
}

/// Handle infix type operators (`~`) and kind annotations (`::`) inside a constraint before `=>`.
pub(super) fn type_constraint_after_app(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == LexFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if is_type_infix_op(parser) == LexFlag::Yes {
        let op_node = parse_type_infix_op(parser)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node,
            kind: NodeKind::Infix,
        });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    if parser.cur().kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: NodeKind::Annotated,
        });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    parser.result = HsOptionalIdx::At(lhs);
    Ok(())
}

/// Build `Context`, `Function`, `LinearFunction`, `Infix`, `Annotated`, or `ImplicitParameter` type node.
pub(super) fn build_type_binary(
    parser: &mut HsParserState<'_>,
    lhs: HsDraftNodeId,
    op_node: HsDraftNodeId,
    kind: NodeKind,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    if kind == NodeKind::ImplicitParameter {
        parser.attach(lhs, rhs, Field::Type)?;
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    let lhs_span = arena::draft_span(parser.draft, lhs)?;
    let rhs_span = arena::draft_span(parser.draft, rhs)?;
    let node = parser.alloc(kind, Field::None, lhs_span.start, rhs_span.end)?;
    if kind == NodeKind::Context {
        parser.attach(node, lhs, Field::Context)?;
        parser.attach(node, rhs, Field::Type)?;
    } else if matches!(kind, NodeKind::Function | NodeKind::LinearFunction) {
        parser.attach(node, lhs, Field::Parameter)?;
        parser.attach(node, rhs, Field::Result)?;
    } else if kind == NodeKind::Infix {
        parser.attach(node, lhs, Field::LeftOperand)?;
        if op_node != HsDraftNodeId::NONE {
            parser.attach(node, op_node, Field::Operator)?;
        }
        parser.attach(node, rhs, Field::RightOperand)?;
    } else if kind == NodeKind::Annotated {
        parser.attach(node, lhs, Field::Type)?;
        parser.attach(node, rhs, Field::Kind)?;
    } else {
        parser.attach(node, lhs, Field::None)?;
        parser.attach(node, rhs, Field::None)?;
    }
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Check if current token starts a type application argument.
fn can_start_type_atom(parser: &HsParserState<'_>) -> Result<LexFlag, ParseError> {
    if parser.at_layout_boundary() == LexFlag::Yes {
        return Ok(LexFlag::No);
    }
    let tok = parser.cur();
    if tok.kind == LexKind::VarId {
        let text = parser.tok_text(tok)?.0;
        if matches!(
            text,
            HS_CTX_VIA | HS_CTX_STOCK | HS_CTX_ANYCLASS | HS_CTX_FORALL
        ) {
            return Ok(LexFlag::No);
        }
        return Ok(LexFlag::Yes);
    }
    if matches!(
        tok.kind,
        LexKind::ConId
            | LexKind::LParen
            | LexKind::LBracket
            | LexKind::LUnboxed
            | LexKind::Underscore
            | LexKind::IntLit
            | LexKind::StringLit
            | LexKind::CharLit
            | LexKind::StarUnicode
            | LexKind::Quasiquote
            | LexKind::ThQuote
            | LexKind::At
    ) {
        return Ok(LexFlag::Yes);
    }
    if tok.kind == LexKind::Dollar
        && tok.no_space_before() == LexFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::LParen | LexKind::VarId | LexKind::ConId
        )
    {
        return Ok(LexFlag::Yes);
    }
    if tok.kind == LexKind::Tick {
        if matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::ConSym | LexKind::VarSym
        ) {
            return Ok(LexFlag::No);
        }
        return Ok(LexFlag::Yes);
    }
    if tok.kind == LexKind::VarSym && parser.tok_text(tok)?.0 == HS_SYM_STAR {
        return Ok(LexFlag::Yes);
    }
    if matches!(tok.kind, LexKind::Bang | LexKind::Tilde) && tok.no_space_before() == LexFlag::No {
        let next = parser.peek(HsTokPos(1_usize));
        if next.no_space_before() == LexFlag::Yes
            && matches!(
                next.kind,
                LexKind::VarId
                    | LexKind::ConId
                    | LexKind::LParen
                    | LexKind::LBracket
                    | LexKind::LUnboxed
                    | LexKind::Underscore
            )
        {
            return Ok(LexFlag::Yes);
        }
    }
    Ok(LexFlag::No)
}

/// Loop left-associative type applications (`Maybe Int`, `Either a b`).
pub(super) fn type_app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    if can_start_type_atom(parser)? == LexFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == LexKind::At {
        parser.advance();
    }
    parser.push_type(HsTypeFrame::TypeAppLoop);
    parser.push_type(HsTypeFrame::BuildTypeApply { func });
    parser.push_type(HsTypeFrame::StartTypeAtom);
    Ok(())
}

/// Combine type function and argument into `NodeKind::Apply`.
pub(super) fn build_type_apply(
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

/// Whether the current token is an infix type operator (`~`, `:+:`, `+`, `'Op`, `` `Op` ``, `M.+`).
fn is_type_infix_op(parser: &HsParserState<'_>) -> LexFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        LexKind::VarSym
            | LexKind::ConSym
            | LexKind::Tilde
            | LexKind::Backtick
            | LexKind::Minus
            | LexKind::Dollar
    ) {
        return LexFlag::Yes;
    }
    if tok.kind == LexKind::Tick
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::ConSym | LexKind::VarSym
        )
    {
        return LexFlag::Yes;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        let final_tok = parser.tok_at(
            parser
                .pos
                .add(HsTokPos(qual_segs.0.saturating_mul(2_usize))),
        );
        if matches!(
            final_tok.kind,
            LexKind::VarSym | LexKind::ConSym | LexKind::Tilde
        ) {
            return LexFlag::Yes;
        }
    }
    LexFlag::No
}

/// Parse an infix type operator (including promoted `'Op`).
pub(super) fn parse_type_infix_op(
    parser: &mut HsParserState<'_>,
) -> Result<HsDraftNodeId, ParseError> {
    if parser.cur().kind == LexKind::Tick {
        let tick = parser.bump();
        let inner = state_atoms::parse_infix_op(parser, Field::None)?;
        let inner_span = arena::draft_span(parser.draft, inner)?;
        let prom = parser.alloc(
            NodeKind::Promoted,
            Field::Operator,
            tick.start,
            inner_span.end,
        )?;
        parser.attach(prom, inner, Field::None)?;
        return Ok(prom);
    }
    state_atoms::parse_infix_op(parser, Field::Operator)
}
