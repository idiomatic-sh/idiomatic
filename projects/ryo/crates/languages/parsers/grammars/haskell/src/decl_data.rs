//! Strictly iterative `data`, `data family`, `data instance`, `newtype`, ADT/GADT constructor parser (`NP-03`, `NP-04`).

use crate::arena;
use crate::constants::{HS_CTX_FAMILY, HS_CTX_FORALL};
use crate::decl_data_con;
use crate::decl_frames::{HsDataDeclFlavor, HsDeclFrame};
use crate::decl_head;
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind, HsLayoutMode};
use crate::schema::{HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Parse `data`, `data family`, or `data instance`.
pub(crate) fn parse_data_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    if parser.is_contextual(KeywordName(HS_CTX_FAMILY))? == HaskellFlag::Yes {
        let fam_kw = parser.bump_as_contextual(HaskellLexKind::KwFamily)?;
        return parse_data_family_decl(parser, parent, child_field, kw.start, fam_kw.end);
    }
    let kind = if parser.cur().kind == HaskellLexKind::KwInstance {
        parser.advance();
        HaskellNodeKind::DataInstance
    } else {
        HaskellNodeKind::DataType
    };
    let decl = parser.alloc(kind, HaskellField::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    start_data_or_newtype_head(parser, decl, HsDataDeclFlavor::Data)
}

/// Parse `data family Name params [:: Kind]` without opaque skipping (`NP-03`).
pub(super) fn parse_data_family_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(
        HaskellNodeKind::DataFamily,
        HaskellField::None,
        kw_start,
        kw_end,
    )?;
    arena::append_child(parser.draft, parent, node, child_field)?;
    parse_data_head_name(parser, node)?;
    decl_head::parse_data_head_params(parser, node)?;
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl: node,
            field: HaskellField::Kind,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    parser.expand_to_prev(node, kw_start)
}

/// Parse `newtype [instance] [Context =>] Name tparams = Con arg [deriving ...]`.
pub(crate) fn parse_newtype_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let kind = if parser.cur().kind == HaskellLexKind::KwInstance {
        parser.advance();
        HaskellNodeKind::DataInstance
    } else {
        HaskellNodeKind::Newtype
    };
    let decl = parser.alloc(kind, HaskellField::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    start_data_or_newtype_head(parser, decl, HsDataDeclFlavor::Newtype)
}

/// Parse optional `forall` and `Context =>` before a `data`/`newtype` head, then schedule `DataHeadAfterContext`.
pub(super) fn start_data_or_newtype_head(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    flavor: HsDataDeclFlavor,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, decl)?;
    if has_top_level_fat_arrow_in_head(parser) == HaskellFlag::Yes {
        parser.push_decl(HsDeclFrame::DataHeadAfterContext { decl, flavor });
        parser.push_decl(HsDeclFrame::DataHeadAttachConstraint { decl });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    data_head_after_context(parser, decl, flavor)
}

/// Attach one parsed `data`/`newtype` head context constraint and expect `=>`.
pub(crate) fn data_head_attach_constraint(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let constraint = parser.take_result()?;
    let c_span = arena::draft_span(parser.draft, constraint)?;
    let arrow = parser.expect(HaskellLexKind::FatArrow)?;
    let ctx = parser.alloc(
        HaskellNodeKind::Context,
        HaskellField::Context,
        c_span.start,
        arrow.end,
    )?;
    parser.attach(ctx, constraint, HaskellField::Constraint)?;
    parser.attach(decl, ctx, HaskellField::Context)
}

/// Parse `data`/`newtype` head name, type parameters, optional kind signature, body, and deriving clauses.
pub(crate) fn data_head_after_context(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    flavor: HsDataDeclFlavor,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, decl)?;
    if has_top_level_fat_arrow_in_head(parser) == HaskellFlag::Yes {
        parser.push_decl(HsDeclFrame::DataHeadAfterContext { decl, flavor });
        parser.push_decl(HsDeclFrame::DataHeadAttachConstraint { decl });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    parse_data_head_name(parser, decl)?;
    decl_head::parse_data_head_params(parser, decl)?;

    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        parser.push_decl(HsDeclFrame::DataHeadAfterContext { decl, flavor });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Kind,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    if flavor == HsDataDeclFlavor::Newtype {
        if parser.at_layout_boundary() == HaskellFlag::No
            && parser.cur().kind == HaskellLexKind::Equals
        {
            parser.advance();
            let nc_start = parser.cur().start;
            let nc = parser.alloc(
                HaskellNodeKind::NewtypeConstructor,
                HaskellField::Constructor,
                nc_start,
                nc_start,
            )?;
            parser.attach(decl, nc, HaskellField::Constructor)?;
            parser.push_decl(HsDeclFrame::FinishNewtypeCon { decl });
            return decl_data_con::start_one_data_constructor(parser, nc);
        }
        if parser.at_layout_boundary() == HaskellFlag::No
            && parser.cur().kind == HaskellLexKind::KwWhere
        {
            return start_gadt_constructors(parser, decl);
        }
        parser.push_decl(HsDeclFrame::DerivingLoop { decl });
        return Ok(());
    }

    parse_data_body_and_deriving(parser, decl)
}

/// Parse `= constructors`, `where gadt_constructors`, and trailing `deriving` clauses on `DataType` / `DataInstance`.
pub(super) fn parse_data_body_and_deriving(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Equals
    {
        let eq = parser.bump();
        let cons = parser.alloc(
            HaskellNodeKind::DataConstructors,
            HaskellField::Constructors,
            eq.end,
            eq.end,
        )?;
        parser.attach(decl, cons, HaskellField::Constructors)?;
        parser.push_decl(HsDeclFrame::DataConLoop { decl, cons });
        return Ok(());
    }
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::KwWhere
    {
        return start_gadt_constructors(parser, decl);
    }
    parser.push_decl(HsDeclFrame::DerivingLoop { decl });
    Ok(())
}

/// Start one `|`-separated ADT constructor and schedule `DataConAfterOne`.
pub(crate) fn data_con_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    cons: HsDraftNodeId,
) -> Result<(), ParseError> {
    let start = parser.cur().start;
    let dc = parser.alloc(
        HaskellNodeKind::DataConstructor,
        HaskellField::Constructor,
        start,
        start,
    )?;
    parser.attach(cons, dc, HaskellField::Constructor)?;
    parser.push_decl(HsDeclFrame::DataConAfterOne { decl, cons });
    decl_data_con::start_one_data_constructor(parser, dc)
}

/// After one ADT constructor finishes, continue on `|` or transition to `DerivingLoop`.
pub(crate) fn data_con_after_one(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    cons: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Pipe {
        parser.advance();
        parser.push_decl(HsDeclFrame::DataConLoop { decl, cons });
        return Ok(());
    }
    let cons_span = arena::draft_span(parser.draft, cons)?;
    arena::expand_end(parser.draft, decl, cons_span.end)?;
    parser.push_decl(HsDeclFrame::DerivingLoop { decl });
    Ok(())
}

/// After a `newtype` constructor finishes, transition to `DerivingLoop`.
pub(crate) fn finish_newtype_con(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let end = parser.prev_end();
    arena::expand_end(parser.draft, decl, end)?;
    parser.push_decl(HsDeclFrame::DerivingLoop { decl });
    Ok(())
}

/// Open GADT `where` constructor block (`data Expr a where ...`).
pub(super) fn start_gadt_constructors(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let where_kw = parser.bump();
    arena::expand_end(parser.draft, decl, where_kw.end)?;
    let opened = parser.open_layout(HsLayoutKind::DeclBlock);
    if opened == HaskellFlag::No {
        parser.push_decl(HsDeclFrame::DerivingLoop { decl });
        return Ok(());
    }
    let block_start = parser.cur().start;
    let gcons = parser.alloc(
        HaskellNodeKind::GadtConstructors,
        HaskellField::Constructors,
        block_start,
        block_start,
    )?;
    parser.attach(decl, gcons, HaskellField::Constructors)?;
    parser.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
    Ok(())
}

/// Iteratively parse GADT constructors inside `gcons` without `skip_to_decl_end` (`NP-03`).
pub(crate) fn gadt_cons_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    gcons: HsDraftNodeId,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes
        || (parser.cur().kind == HaskellLexKind::KwDeriving
            && matches!(
                parser.layout.last().map(|entry| entry.mode),
                Some(HsLayoutMode::Implicit(_))
            ))
    {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, gcons, end)?;
        arena::expand_end(parser.draft, decl, end)?;
        parser.push_decl(HsDeclFrame::DerivingLoop { decl });
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(gcons, pnode, HaskellField::None)?;
        parser.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
        return Ok(());
    }

    let con_start = parser.cur().start;
    let gc = parser.alloc(
        HaskellNodeKind::GadtConstructor,
        HaskellField::Constructor,
        con_start,
        con_start,
    )?;
    parser.attach(gcons, gc, HaskellField::Constructor)?;
    decl_data_con::parse_gadt_con_names(parser, gc)?;
    parser.expect_token(HaskellLexKind::DoubleColon)?;

    parser.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
    if is_gadt_record_body_here(parser)? == HaskellFlag::Yes {
        return start_gadt_record_body(parser, gc);
    }

    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: gc,
        field: HaskellField::Type,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Start parsing a GADT record constructor body `[forall ...] [Context =>] { fields } -> Res`.
pub(super) fn start_gadt_record_body(
    parser: &mut HsParserState<'_>,
    gc: HsDraftNodeId,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, gc)?;
    if decl_data_con::has_top_level_fat_arrow_before_brace(parser) == HaskellFlag::Yes {
        parser.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
        parser.push_decl(HsDeclFrame::DataConBody { dc: gc });
        parser.push_decl(HsDeclFrame::DataConAttachConstraint { dc: gc });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    let open = parser.expect(HaskellLexKind::LBrace)?;
    let rec = parser.alloc(
        HaskellNodeKind::Record,
        HaskellField::Fields,
        open.start,
        open.end,
    )?;
    let fields = parser.alloc(
        HaskellNodeKind::Fields,
        HaskellField::Fields,
        open.start,
        open.end,
    )?;
    parser.attach(rec, fields, HaskellField::Fields)?;
    parser.attach(gc, rec, HaskellField::Fields)?;
    parser.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
    parser.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
    Ok(())
}

/// After `{ fields }` in a GADT record constructor, expect `->` and parse the result type.
pub(crate) fn gadt_record_after_fields(
    parser: &mut HsParserState<'_>,
    gc: HsDraftNodeId,
) -> Result<(), ParseError> {
    parser.expect_token(HaskellLexKind::Arrow)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: gc,
        field: HaskellField::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Check whether a GADT constructor body after `::` uses record `{ ... } -> Res` form.
fn is_gadt_record_body_here(parser: &HsParserState<'_>) -> Result<HaskellFlag, ParseError> {
    let mut idx = parser.pos;
    let col = parser.active_implicit_col();
    let mut in_forall = HaskellFlag::No;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == HaskellFlag::Yes
            && tok.col.0 <= col.0
        {
            return Ok(HaskellFlag::No);
        }
        if in_forall == HaskellFlag::Yes {
            if tok.kind == HaskellLexKind::Dot {
                in_forall = HaskellFlag::No;
                idx = idx.add_one();
            } else if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LBrace) {
                idx = parser.skip_delim_at(idx);
            } else if matches!(
                tok.kind,
                HaskellLexKind::Eof | HaskellLexKind::Semicolon | HaskellLexKind::RBrace
            ) {
                return Ok(HaskellFlag::No);
            } else {
                idx = idx.add_one();
            }
            continue;
        }
        if tok.kind == HaskellLexKind::LBrace {
            return Ok(HaskellFlag::Yes);
        }
        if tok.kind == HaskellLexKind::KwForallUnicode
            || (tok.kind == HaskellLexKind::VarId && parser.tok_text(tok)?.0 == HS_CTX_FORALL)
        {
            in_forall = HaskellFlag::Yes;
            idx = idx.add_one();
            continue;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::Arrow
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        ) {
            return Ok(HaskellFlag::No);
        }
        idx = idx.add_one();
    }
    Ok(HaskellFlag::No)
}

/// Check if `=>` appears before `=`, `where`, `deriving`, or layout boundary in a `data` head.
fn has_top_level_fat_arrow_in_head(parser: &HsParserState<'_>) -> HaskellFlag {
    let mut idx = parser.pos;
    let col = parser.active_implicit_col();
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == HaskellFlag::Yes
            && tok.col.0 <= col.0
        {
            return HaskellFlag::No;
        }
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
        if tok.kind == HaskellLexKind::FatArrow {
            return HaskellFlag::Yes;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::Equals
                | HaskellLexKind::DoubleColon
                | HaskellLexKind::KwWhere
                | HaskellLexKind::KwDeriving
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        ) {
            return HaskellFlag::No;
        }
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// Parse the declared type constructor name of `data`/`newtype`/`data family` if present here.
pub(super) fn parse_data_head_name(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Name)?;
        return parser.attach(decl, qual, HaskellField::Name);
    }
    if parser.cur().kind == HaskellLexKind::ConId {
        let name_tok = parser.bump();
        let name = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            name_tok.start,
            name_tok.end,
        )?;
        return parser.attach(decl, name, HaskellField::Name);
    }
    if parser.cur().kind == HaskellLexKind::LParen
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::ConSym | HaskellLexKind::VarSym
        )
        && parser.peek(HsTokPos(2_usize)).kind == HaskellLexKind::RParen
    {
        let open = parser.bump();
        let op = state_atoms::parse_infix_op(parser, HaskellField::None)?;
        let close = parser.expect(HaskellLexKind::RParen)?;
        let pid = parser.alloc(
            HaskellNodeKind::PrefixId,
            HaskellField::Name,
            open.start,
            close.end,
        )?;
        parser.attach(pid, op, HaskellField::None)?;
        return parser.attach(decl, pid, HaskellField::Name);
    }
    Ok(())
}
