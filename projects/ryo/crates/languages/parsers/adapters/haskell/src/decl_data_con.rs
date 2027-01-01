//! Strictly iterative record, prefix, infix ADT constructor and `deriving` clause parser (`NP-04`, `NP-18`).

use crate::arena;
use crate::constants::{HS_CTX_ANYCLASS, HS_CTX_STOCK, HS_CTX_VIA};
use crate::decl_frames::HsDeclFrame;
use crate::decl_head;
use crate::fields::Field;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Start parsing one ADT/newtype constructor (optional `forall`, optional `Context =>`, then record/prefix/infix body).
pub(crate) fn start_one_data_constructor(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, dc)?;
    if has_top_level_fat_arrow_in_con(parser) == LexFlag::Yes {
        parser.push_decl(HsDeclFrame::DataConBody { dc });
        parser.push_decl(HsDeclFrame::DataConAttachConstraint { dc });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    data_con_body(parser, dc)
}

/// Attach one parsed existential context constraint to `dc` and expect `=>`.
pub(crate) fn data_con_attach_constraint(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    let constraint = parser.take_result()?;
    let c_span = arena::draft_span(parser.draft, constraint)?;
    let arrow = parser.expect(LexKind::FatArrow)?;
    let ctx = parser.alloc(NodeKind::Context, Field::Context, c_span.start, arrow.end)?;
    parser.attach(ctx, constraint, Field::Constraint)?;
    parser.attach(dc, ctx, Field::Context)
}

/// Dispatch record, prefix, or infix body of `dc` after optional `forall`/`Context =>`.
pub(crate) fn data_con_body(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, dc)?;
    if has_top_level_fat_arrow_in_con(parser) == LexFlag::Yes {
        parser.push_decl(HsDeclFrame::DataConBody { dc });
        parser.push_decl(HsDeclFrame::DataConAttachConstraint { dc });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }

    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }

    if parser.cur().kind == LexKind::LBrace {
        let open = parser.bump();
        let rec = parser.alloc(NodeKind::Record, Field::Fields, open.start, open.end)?;
        let fields = parser.alloc(NodeKind::Fields, Field::Fields, open.start, open.end)?;
        parser.attach(rec, fields, Field::Fields)?;
        parser.attach(dc, rec, Field::Fields)?;
        parser.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
        return Ok(());
    }

    if parser.cur().kind == LexKind::ConId && parser.peek(HsTokPos(1_usize)).kind == LexKind::LBrace
    {
        return start_record_data_con(parser, dc);
    }

    if is_infix_data_con_here(parser) == LexFlag::No {
        if parser.cur().kind == LexKind::LParen
            && parser.peek(HsTokPos(1_usize)).kind == LexKind::ConSym
            && parser.peek(HsTokPos(2_usize)).kind == LexKind::RParen
        {
            return start_prefix_sym_con(parser, dc);
        }
        if parser.cur().kind == LexKind::ConId {
            return start_prefix_named_con(parser, dc);
        }
    }

    let inf_start = parser.cur().start;
    let inf = parser.alloc(NodeKind::Infix, Field::Constructor, inf_start, inf_start)?;
    parser.attach(dc, inf, Field::Constructor)?;
    parser.push_decl(HsDeclFrame::InfixConAfterLhs { inf });
    parser.push_type(HsTypeFrame::StartTypeApp);
    Ok(())
}

/// Start parsing a record ADT constructor `Con { ... }` attached to `dc`.
pub(super) fn start_record_data_con(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    let con_tok = parser.bump();
    let con_node = parser.alloc(
        NodeKind::Constructor,
        Field::Name,
        con_tok.start,
        con_tok.end,
    )?;
    let open = parser.expect(LexKind::LBrace)?;
    let rec = parser.alloc(
        NodeKind::Record,
        Field::Constructor,
        con_tok.start,
        open.end,
    )?;
    parser.attach(rec, con_node, Field::Name)?;
    let fields = parser.alloc(NodeKind::Fields, Field::Fields, open.start, open.end)?;
    parser.attach(rec, fields, Field::Fields)?;
    parser.attach(dc, rec, Field::Constructor)?;
    parser.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
    Ok(())
}

/// Start parsing a named prefix ADT constructor `Con arg1 arg2` attached to `dc`.
pub(super) fn start_prefix_named_con(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    let con_tok = parser.bump();
    let con_node = parser.alloc(
        NodeKind::Constructor,
        Field::Name,
        con_tok.start,
        con_tok.end,
    )?;
    finish_prefix_data_con(parser, dc, con_tok.start, con_node)
}

/// Start parsing a parenthesized symbolic prefix ADT constructor `(:+:) arg1 arg2` attached to `dc`.
pub(super) fn start_prefix_sym_con(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
) -> Result<(), ParseError> {
    let open = parser.bump();
    let op = state_atoms::parse_infix_op(parser, Field::None)?;
    let close = parser.expect(LexKind::RParen)?;
    let pid = parser.alloc(NodeKind::PrefixId, Field::Name, open.start, close.end)?;
    parser.attach(pid, op, Field::None)?;
    finish_prefix_data_con(parser, dc, open.start, pid)
}

/// Attach `con_node` as the `Name` of a new `Prefix` constructor and schedule its argument loop.
pub(super) fn finish_prefix_data_con(
    parser: &mut HsParserState<'_>,
    dc: HsDraftNodeId,
    start: SourceOffset,
    con_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let con_span = arena::draft_span(parser.draft, con_node)?;
    let prefix = parser.alloc(NodeKind::Prefix, Field::Constructor, start, con_span.end)?;
    parser.attach(prefix, con_node, Field::Name)?;
    parser.attach(dc, prefix, Field::Constructor)?;
    parser.push_decl(HsDeclFrame::PrefixConArgsLoop { prefix });
    Ok(())
}

/// Iteratively parse record fields `name1, name2 :: Type` inside `Con { ... }` (`NP-04`).
pub(crate) fn record_con_fields_loop(
    parser: &mut HsParserState<'_>,
    rec: HsDraftNodeId,
    fields: HsDraftNodeId,
) -> Result<(), ParseError> {
    while matches!(parser.cur().kind, LexKind::Comma | LexKind::Pragma) {
        parser.advance();
    }
    if parser.cur().kind == LexKind::RBrace {
        let close = parser.bump();
        arena::expand_end(parser.draft, fields, close.end)?;
        arena::expand_end(parser.draft, rec, close.end)?;
        return Ok(());
    }
    if parser.cur().kind == LexKind::Eof {
        return Err(parser.error_here());
    }

    let fd_start = parser.cur().start;
    let field_decl = parser.alloc(NodeKind::FieldDecl, Field::RecordSlot, fd_start, fd_start)?;
    parser.attach(fields, field_decl, Field::RecordSlot)?;

    loop {
        if parser.cur().kind == LexKind::VarId {
            let nt = parser.bump();
            let var = parser.alloc(NodeKind::Variable, Field::Name, nt.start, nt.end)?;
            parser.attach(field_decl, var, Field::Name)?;
        } else if parser.cur().kind == LexKind::LParen {
            let open = parser.bump();
            let op = state_atoms::parse_infix_op(parser, Field::None)?;
            let close = parser.expect(LexKind::RParen)?;
            let pid = parser.alloc(NodeKind::PrefixId, Field::Name, open.start, close.end)?;
            parser.attach(pid, op, Field::None)?;
            parser.attach(field_decl, pid, Field::Name)?;
        } else {
            return Err(parser.error_here());
        }
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
            continue;
        }
        break;
    }

    parser.expect_token(LexKind::DoubleColon)?;
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    parser.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
    parser.push_decl(HsDeclFrame::RecordConFieldAfterType { field_decl });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Attach parsed field type to `FieldDecl` (`NP-04`).
pub(crate) fn record_con_field_after_type(
    parser: &mut HsParserState<'_>,
    field_decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(field_decl, ty, Field::Type)
}

/// Iteratively parse positional argument types of a prefix ADT constructor (`NP-04`).
pub(crate) fn prefix_con_args_loop(parser: &mut HsParserState<'_>, prefix: HsDraftNodeId) {
    while parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    if parser.at_layout_boundary() == LexFlag::Yes
        || matches!(
            parser.cur().kind,
            LexKind::Pipe
                | LexKind::KwDeriving
                | LexKind::Semicolon
                | LexKind::RBrace
                | LexKind::Eof
        )
    {
        return;
    }
    parser.push_decl(HsDeclFrame::PrefixConArgsLoop { prefix });
    parser.push_decl(HsDeclFrame::PrefixConAppendArg { prefix });
    parser.push_type(HsTypeFrame::StartTypeAtom);
}

/// Attach one parsed positional argument type to `Prefix` (`NP-04`).
pub(crate) fn prefix_con_append_arg(
    parser: &mut HsParserState<'_>,
    prefix: HsDraftNodeId,
) -> Result<(), ParseError> {
    let arg_ty = parser.take_result()?;
    parser.attach(prefix, arg_ty, Field::RecordSlot)
}

/// After LHS type operand of an infix constructor `T1 :+: T2`, parse constructor op and RHS type (`NP-04`).
pub(crate) fn infix_con_after_lhs(
    parser: &mut HsParserState<'_>,
    inf: HsDraftNodeId,
) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    parser.attach(inf, lhs, Field::LeftOperand)?;
    let op = if parser.cur().kind == LexKind::ConSym
        || parser.cur().kind == LexKind::Backtick
        || parser.count_qual_prefix_at(parser.pos).0 > 0_usize
    {
        state_atoms::parse_infix_op(parser, Field::Operator)?
    } else {
        return Err(parser.error_here());
    };
    parser.attach(inf, op, Field::Operator)?;
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    parser.push_decl(HsDeclFrame::InfixConAfterRhs { inf });
    parser.push_type(HsTypeFrame::StartTypeApp);
    Ok(())
}

/// Attach RHS type operand to `Infix` constructor (`NP-04`).
pub(crate) fn infix_con_after_rhs(
    parser: &mut HsParserState<'_>,
    inf: HsDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    parser.attach(inf, rhs, Field::RightOperand)
}

/// Check if an infix constructor operator (`ConSym` or backtick `` `Con` ``) appears at depth 0 before `|`/`deriving`.
fn is_infix_data_con_here(parser: &HsParserState<'_>) -> LexFlag {
    let mut idx = if parser.cur().kind == LexKind::LParen {
        parser.skip_delim_at(parser.pos)
    } else {
        parser.pos.add_one()
    };
    let col = parser.active_implicit_col();
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if col.0 > 0_u32 && tok.is_line_start() == LexFlag::Yes && tok.col.0 <= col.0 {
            return LexFlag::No;
        }
        if matches!(
            tok.kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LBrace | LexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if matches!(tok.kind, LexKind::ConSym | LexKind::Backtick) {
            return LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::Pipe
                | LexKind::KwDeriving
                | LexKind::Semicolon
                | LexKind::RBrace
                | LexKind::Eof
        ) {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    LexFlag::No
}

/// Iteratively parse zero or more `deriving [stock|newtype|anyclass] (C1, C2) [via T]` clauses on `decl`.
pub(crate) fn deriving_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == LexFlag::Yes || parser.cur().kind != LexKind::KwDeriving {
        return Ok(());
    }
    let kw = parser.bump();
    let der = parser.alloc(NodeKind::Deriving, Field::Deriving, kw.start, kw.end)?;
    parser.attach(decl, der, Field::Deriving)?;
    if parser.cur().kind == LexKind::KwNewtype {
        let strategy = parser.bump();
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(der, snode, Field::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_STOCK))? == LexFlag::Yes {
        let strategy = parser.bump_as_contextual(LexKind::KwStock)?;
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(der, snode, Field::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_ANYCLASS))? == LexFlag::Yes {
        let strategy = parser.bump_as_contextual(LexKind::KwAnyclass)?;
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(der, snode, Field::Strategy)?;
    } else {
        // Default strategy (no keyword).
    }
    parser.push_decl(HsDeclFrame::DerivingAfterClasses { decl, der });
    parser.push_type(HsTypeFrame::StartTypeAtom);
    Ok(())
}

/// Attach parsed derived classes to `Deriving` and check for optional `via <Type>`.
pub(crate) fn deriving_after_classes(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    der: HsDraftNodeId,
) -> Result<(), ParseError> {
    let classes = parser.take_result()?;
    parser.attach(der, classes, Field::Classes)?;
    if parser.at_layout_boundary() == LexFlag::No
        && parser.is_contextual(KeywordName(HS_CTX_VIA))? == LexFlag::Yes
    {
        let via_kw = parser.bump_as_contextual(LexKind::KwVia)?;
        let via = parser.alloc(NodeKind::Via, Field::Via, via_kw.start, via_kw.end)?;
        parser.attach(der, via, Field::Via)?;
        parser.push_decl(HsDeclFrame::DerivingAfterVia { decl, der, via });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    let der_span = arena::draft_span(parser.draft, der)?;
    arena::expand_end(parser.draft, decl, der_span.end)?;
    parser.push_decl(HsDeclFrame::DerivingLoop { decl });
    Ok(())
}

/// Attach parsed `via` target type to `Via`, attach `Via` to `Deriving`, and continue `DerivingLoop`.
pub(crate) fn deriving_after_via(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    der: HsDraftNodeId,
    via: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(via, ty, Field::Type)?;
    let via_span = arena::draft_span(parser.draft, via)?;
    arena::expand_end(parser.draft, der, via_span.end)?;
    arena::expand_end(parser.draft, decl, via_span.end)?;
    parser.push_decl(HsDeclFrame::DerivingLoop { decl });
    Ok(())
}

/// Check if `=>` appears before `|`, `deriving`, `;`, or layout boundary inside a data constructor.
fn has_top_level_fat_arrow_in_con(parser: &HsParserState<'_>) -> LexFlag {
    let mut idx = parser.pos;
    let col = parser.active_implicit_col();
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == LexFlag::Yes
            && tok.col.0 <= col.0
        {
            return LexFlag::No;
        }
        if matches!(
            tok.kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LBrace | LexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == LexKind::FatArrow {
            return LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::Pipe
                | LexKind::KwDeriving
                | LexKind::Semicolon
                | LexKind::RBrace
                | LexKind::Eof
        ) {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    LexFlag::No
}

/// Parse one or more comma-separated GADT constructor names before `::`.
pub(crate) fn parse_gadt_con_names(
    parser: &mut HsParserState<'_>,
    gc: HsDraftNodeId,
) -> Result<(), ParseError> {
    loop {
        if parser.cur().kind == LexKind::ConId {
            let tok = parser.bump();
            let node = parser.alloc(NodeKind::Constructor, Field::Name, tok.start, tok.end)?;
            parser.attach(gc, node, Field::Name)?;
        } else if parser.cur().kind == LexKind::LParen {
            let open = parser.bump();
            let op = state_atoms::parse_infix_op(parser, Field::None)?;
            let close = parser.expect(LexKind::RParen)?;
            let pid = parser.alloc(NodeKind::PrefixId, Field::Name, open.start, close.end)?;
            parser.attach(pid, op, Field::None)?;
            parser.attach(gc, pid, Field::Name)?;
        } else {
            return Err(parser.error_here());
        }
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
            continue;
        }
        break;
    }
    Ok(())
}

/// Check if `=>` appears before `{`, `->`, `;`, or `}` in a GADT record constructor.
pub(crate) fn has_top_level_fat_arrow_before_brace(parser: &HsParserState<'_>) -> LexFlag {
    let mut idx = parser.pos;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == LexKind::FatArrow {
            return LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::LBrace | LexKind::Arrow | LexKind::Semicolon | LexKind::RBrace | LexKind::Eof
        ) {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    LexFlag::No
}
