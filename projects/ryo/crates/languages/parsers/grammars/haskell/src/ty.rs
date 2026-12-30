//! Strictly iterative Haskell type expression parser (zero recursion).

use crate::arena;
use crate::constants::{
    HS_CTX_ANYCLASS, HS_CTX_FORALL, HS_CTX_STOCK, HS_CTX_VIA, HS_SYM_PERCENT, HS_SYM_STAR,
};
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use crate::ty_atoms;
use ryo_parser::ParseError;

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
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == HaskellLexKind::KwForallUnicode
        || parser.is_contextual(KeywordName(HS_CTX_FORALL))? == HaskellFlag::Yes
    {
        return start_forall_type(parser);
    }
    if parser.cur().kind == HaskellLexKind::ImplicitVar
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::DoubleColon
    {
        let var = parser.bump();
        parser.advance();
        let iv = parser.alloc(
            HaskellNodeKind::ImplicitVariable,
            HaskellField::Implicit,
            var.start,
            var.end,
        )?;
        let ip = parser.alloc(
            HaskellNodeKind::ImplicitParameter,
            HaskellField::None,
            var.start,
            var.end,
        )?;
        parser.attach(ip, iv, HaskellField::Implicit)?;
        parser.push_type(HsTypeFrame::TypeAfterApp);
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs: ip,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::ImplicitParameter,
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
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    if parser.cur().kind == HaskellLexKind::ImplicitVar
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::DoubleColon
    {
        let var = parser.bump();
        parser.advance();
        let iv = parser.alloc(
            HaskellNodeKind::ImplicitVariable,
            HaskellField::Implicit,
            var.start,
            var.end,
        )?;
        let ip = parser.alloc(
            HaskellNodeKind::ImplicitParameter,
            HaskellField::None,
            var.start,
            var.end,
        )?;
        parser.attach(ip, iv, HaskellField::Implicit)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs: ip,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::ImplicitParameter,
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
    let kw = if parser.cur().kind == HaskellLexKind::KwForallUnicode {
        parser.bump()
    } else {
        parser.bump_as_contextual(HaskellLexKind::KwForall)?
    };
    let forall_node = parser.alloc(
        HaskellNodeKind::Forall,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    let vars_start = parser.cur().start;
    let qvars = parser.alloc(
        HaskellNodeKind::QuantifiedVariables,
        HaskellField::Variables,
        vars_start,
        vars_start,
    )?;
    let mut has_vars = HaskellFlag::No;
    while !matches!(
        parser.cur().kind,
        HaskellLexKind::Dot
            | HaskellLexKind::Arrow
            | HaskellLexKind::Eof
            | HaskellLexKind::RParen
            | HaskellLexKind::RBracket
    ) {
        if parser.at_layout_boundary() == HaskellFlag::Yes {
            break;
        }
        let tok = parser.cur();
        if tok.kind == HaskellLexKind::LParen {
            parser.jump_past_delim();
            let binder = parser.alloc(
                HaskellNodeKind::TypeBinder,
                HaskellField::None,
                tok.start,
                parser.prev_end(),
            )?;
            parser.attach(qvars, binder, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
        } else if tok.kind == HaskellLexKind::LBrace {
            parser.jump_past_delim();
            let binder = parser.alloc(
                HaskellNodeKind::Inferred,
                HaskellField::None,
                tok.start,
                parser.prev_end(),
            )?;
            parser.attach(qvars, binder, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
        } else if tok.kind == HaskellLexKind::At {
            let at_tok = parser.bump();
            if parser.cur().kind == HaskellLexKind::VarId {
                let var_tok = parser.bump();
                let inv = parser.alloc(
                    HaskellNodeKind::Invisible,
                    HaskellField::None,
                    at_tok.start,
                    var_tok.end,
                )?;
                parser.attach(qvars, inv, HaskellField::None)?;
                has_vars = HaskellFlag::Yes;
            }
        } else {
            let id_tok = parser.bump();
            let var_node = parser.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                id_tok.start,
                id_tok.end,
            )?;
            parser.attach(qvars, var_node, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
        }
    }
    if has_vars == HaskellFlag::Yes {
        parser.attach(forall_node, qvars, HaskellField::Variables)?;
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Dot | HaskellLexKind::Arrow
    ) {
        parser.advance();
    }
    parser.push_type(HsTypeFrame::FinishForallType {
        forall: forall_node,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Attach quantified body type to `HaskellNodeKind::Forall`.
pub(super) fn finish_forall_type(
    parser: &mut HsParserState<'_>,
    forall: HsDraftNodeId,
) -> Result<(), ParseError> {
    let body = parser.take_result()?;
    parser.attach(forall, body, HaskellField::Type)?;
    parser.result = HsOptionalIdx::At(forall);
    Ok(())
}

/// Handle `=>`, `->`, linear `%m ->`, `::`, and infix type operators after a type application.
pub(super) fn type_after_app(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::FatArrow {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::Context,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::Arrow {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::Function,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::VarSym
        && parser.tok_text(tok)?.0 == HS_SYM_PERCENT
        && parser.peek(HsTokPos(2_usize)).kind == HaskellLexKind::Arrow
    {
        parser.advance();
        parser.advance();
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::LinearFunction,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if is_type_infix_op(parser) == HaskellFlag::Yes {
        let op_node = parse_type_infix_op(parser)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node,
            kind: HaskellNodeKind::Infix,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::DoubleColon {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::Annotated,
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
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    if is_type_infix_op(parser) == HaskellFlag::Yes {
        let op_node = parse_type_infix_op(parser)?;
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node,
            kind: HaskellNodeKind::Infix,
        });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::DoubleColon {
        parser.advance();
        parser.push_type(HsTypeFrame::BuildTypeBinary {
            lhs,
            op_node: HsDraftNodeId::NONE,
            kind: HaskellNodeKind::Annotated,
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
    kind: HaskellNodeKind,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    if kind == HaskellNodeKind::ImplicitParameter {
        parser.attach(lhs, rhs, HaskellField::Type)?;
        parser.result = HsOptionalIdx::At(lhs);
        return Ok(());
    }
    let lhs_span = arena::draft_span(parser.draft, lhs)?;
    let rhs_span = arena::draft_span(parser.draft, rhs)?;
    let node = parser.alloc(kind, HaskellField::None, lhs_span.start, rhs_span.end)?;
    if kind == HaskellNodeKind::Context {
        parser.attach(node, lhs, HaskellField::Context)?;
        parser.attach(node, rhs, HaskellField::Type)?;
    } else if matches!(
        kind,
        HaskellNodeKind::Function | HaskellNodeKind::LinearFunction
    ) {
        parser.attach(node, lhs, HaskellField::Parameter)?;
        parser.attach(node, rhs, HaskellField::Result)?;
    } else if kind == HaskellNodeKind::Infix {
        parser.attach(node, lhs, HaskellField::LeftOperand)?;
        if op_node != HsDraftNodeId::NONE {
            parser.attach(node, op_node, HaskellField::Operator)?;
        }
        parser.attach(node, rhs, HaskellField::RightOperand)?;
    } else if kind == HaskellNodeKind::Annotated {
        parser.attach(node, lhs, HaskellField::Type)?;
        parser.attach(node, rhs, HaskellField::Kind)?;
    } else {
        parser.attach(node, lhs, HaskellField::None)?;
        parser.attach(node, rhs, HaskellField::None)?;
    }
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Check if current token starts a type application argument.
fn can_start_type_atom(parser: &HsParserState<'_>) -> Result<HaskellFlag, ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::Yes {
        return Ok(HaskellFlag::No);
    }
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::VarId {
        let text = parser.tok_text(tok)?.0;
        if matches!(
            text,
            HS_CTX_VIA | HS_CTX_STOCK | HS_CTX_ANYCLASS | HS_CTX_FORALL
        ) {
            return Ok(HaskellFlag::No);
        }
        return Ok(HaskellFlag::Yes);
    }
    if matches!(
        tok.kind,
        HaskellLexKind::ConId
            | HaskellLexKind::LParen
            | HaskellLexKind::LBracket
            | HaskellLexKind::LUnboxed
            | HaskellLexKind::Underscore
            | HaskellLexKind::IntLit
            | HaskellLexKind::StringLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StarUnicode
            | HaskellLexKind::Quasiquote
            | HaskellLexKind::ThQuote
            | HaskellLexKind::At
    ) {
        return Ok(HaskellFlag::Yes);
    }
    if tok.kind == HaskellLexKind::Dollar
        && tok.no_space_before() == HaskellFlag::No
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::LParen | HaskellLexKind::VarId | HaskellLexKind::ConId
        )
    {
        return Ok(HaskellFlag::Yes);
    }
    if tok.kind == HaskellLexKind::Tick {
        if matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::ConSym | HaskellLexKind::VarSym
        ) {
            return Ok(HaskellFlag::No);
        }
        return Ok(HaskellFlag::Yes);
    }
    if tok.kind == HaskellLexKind::VarSym && parser.tok_text(tok)?.0 == HS_SYM_STAR {
        return Ok(HaskellFlag::Yes);
    }
    if matches!(tok.kind, HaskellLexKind::Bang | HaskellLexKind::Tilde)
        && tok.no_space_before() == HaskellFlag::No
    {
        let next = parser.peek(HsTokPos(1_usize));
        if next.no_space_before() == HaskellFlag::Yes
            && matches!(
                next.kind,
                HaskellLexKind::VarId
                    | HaskellLexKind::ConId
                    | HaskellLexKind::LParen
                    | HaskellLexKind::LBracket
                    | HaskellLexKind::LUnboxed
                    | HaskellLexKind::Underscore
            )
        {
            return Ok(HaskellFlag::Yes);
        }
    }
    Ok(HaskellFlag::No)
}

/// Loop left-associative type applications (`Maybe Int`, `Either a b`).
pub(super) fn type_app_loop(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let func = parser.take_result()?;
    if can_start_type_atom(parser)? == HaskellFlag::No {
        parser.result = HsOptionalIdx::At(func);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::At {
        parser.advance();
    }
    parser.push_type(HsTypeFrame::TypeAppLoop);
    parser.push_type(HsTypeFrame::BuildTypeApply { func });
    parser.push_type(HsTypeFrame::StartTypeAtom);
    Ok(())
}

/// Combine type function and argument into `HaskellNodeKind::Apply`.
pub(super) fn build_type_apply(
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

/// Whether the current token is an infix type operator (`~`, `:+:`, `+`, `'Op`, `` `Op` ``, `M.+`).
fn is_type_infix_op(parser: &HsParserState<'_>) -> HaskellFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        HaskellLexKind::VarSym
            | HaskellLexKind::ConSym
            | HaskellLexKind::Tilde
            | HaskellLexKind::Backtick
            | HaskellLexKind::Minus
            | HaskellLexKind::Dollar
    ) {
        return HaskellFlag::Yes;
    }
    if tok.kind == HaskellLexKind::Tick
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::ConSym | HaskellLexKind::VarSym
        )
    {
        return HaskellFlag::Yes;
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
            HaskellLexKind::VarSym | HaskellLexKind::ConSym | HaskellLexKind::Tilde
        ) {
            return HaskellFlag::Yes;
        }
    }
    HaskellFlag::No
}

/// Parse an infix type operator (including promoted `'Op`).
pub(super) fn parse_type_infix_op(
    parser: &mut HsParserState<'_>,
) -> Result<HsDraftNodeId, ParseError> {
    if parser.cur().kind == HaskellLexKind::Tick {
        let tick = parser.bump();
        let inner = state_atoms::parse_infix_op(parser, HaskellField::None)?;
        let inner_span = arena::draft_span(parser.draft, inner)?;
        let prom = parser.alloc(
            HaskellNodeKind::Promoted,
            HaskellField::Operator,
            tick.start,
            inner_span.end,
        )?;
        parser.attach(prom, inner, HaskellField::None)?;
        return Ok(prom);
    }
    state_atoms::parse_infix_op(parser, HaskellField::Operator)
}
