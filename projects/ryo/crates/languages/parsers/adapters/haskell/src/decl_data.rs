//! Strictly iterative `data`, `data family`, `data instance`, `newtype`, ADT/GADT constructor parser (`NP-03`, `NP-04`).

use crate::arena;
use crate::constants::{HS_CTX_FAMILY, HS_CTX_FORALL};
use crate::decl_data_con;
use crate::decl_frames::{HsDataDeclFlavor, HsDeclFrame};
use crate::decl_head;
use crate::fields::Field;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::{HsLayoutKind, HsLayoutMode, LexKind};
use crate::schema::{HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Parse `data`, `data family`, or `data instance`.
pub(crate) fn parse_data_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    if parser.is_contextual(KeywordName(HS_CTX_FAMILY))? == LexFlag::Yes {
        let fam_kw = parser.bump_as_contextual(LexKind::KwFamily)?;
        return parse_data_family_decl(parser, parent, child_field, kw.start, fam_kw.end);
    }
    let kind = if parser.cur().kind == LexKind::KwInstance {
        parser.advance();
        NodeKind::DataInstance
    } else {
        NodeKind::DataType
    };
    let decl = parser.alloc(kind, Field::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    start_data_or_newtype_head(parser, decl, HsDataDeclFlavor::Data)
}

/// Parse `data family Name params [:: Kind]` without opaque skipping (`NP-03`).
pub(super) fn parse_data_family_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(NodeKind::DataFamily, Field::None, kw_start, kw_end)?;
    arena::append_child(parser.draft, parent, node, child_field)?;
    parse_data_head_name(parser, node)?;
    decl_head::parse_data_head_params(parser, node)?;
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl: node,
            field: Field::Kind,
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
    child_field: Field,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let kind = if parser.cur().kind == LexKind::KwInstance {
        parser.advance();
        NodeKind::DataInstance
    } else {
        NodeKind::Newtype
    };
    let decl = parser.alloc(kind, Field::None, kw.start, kw.end)?;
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
    if has_top_level_fat_arrow_in_head(parser) == LexFlag::Yes {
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
    let arrow = parser.expect(LexKind::FatArrow)?;
    let ctx = parser.alloc(NodeKind::Context, Field::Context, c_span.start, arrow.end)?;
    parser.attach(ctx, constraint, Field::Constraint)?;
    parser.attach(decl, ctx, Field::Context)
}

/// Parse `data`/`newtype` head name, type parameters, optional kind signature, body, and deriving clauses.
pub(crate) fn data_head_after_context(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    flavor: HsDataDeclFlavor,
) -> Result<(), ParseError> {
    decl_head::parse_optional_decl_forall(parser, decl)?;
    if has_top_level_fat_arrow_in_head(parser) == LexFlag::Yes {
        parser.push_decl(HsDeclFrame::DataHeadAfterContext { decl, flavor });
        parser.push_decl(HsDeclFrame::DataHeadAttachConstraint { decl });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    parse_data_head_name(parser, decl)?;
    decl_head::parse_data_head_params(parser, decl)?;

    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::DoubleColon {
        parser.advance();
        parser.push_decl(HsDeclFrame::DataHeadAfterContext { decl, flavor });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: Field::Kind,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    if flavor == HsDataDeclFlavor::Newtype {
        if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Equals {
            parser.advance();
            let nc_start = parser.cur().start;
            let nc = parser.alloc(
                NodeKind::NewtypeConstructor,
                Field::Constructor,
                nc_start,
                nc_start,
            )?;
            parser.attach(decl, nc, Field::Constructor)?;
            parser.push_decl(HsDeclFrame::FinishNewtypeCon { decl });
            return decl_data_con::start_one_data_constructor(parser, nc);
        }
        if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::KwWhere {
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
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Equals {
        let eq = parser.bump();
        let cons = parser.alloc(
            NodeKind::DataConstructors,
            Field::Constructors,
            eq.end,
            eq.end,
        )?;
        parser.attach(decl, cons, Field::Constructors)?;
        parser.push_decl(HsDeclFrame::DataConLoop { decl, cons });
        return Ok(());
    }
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::KwWhere {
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
    let dc = parser.alloc(NodeKind::DataConstructor, Field::Constructor, start, start)?;
    parser.attach(cons, dc, Field::Constructor)?;
    parser.push_decl(HsDeclFrame::DataConAfterOne { decl, cons });
    decl_data_con::start_one_data_constructor(parser, dc)
}

/// After one ADT constructor finishes, continue on `|` or transition to `DerivingLoop`.
pub(crate) fn data_con_after_one(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    cons: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Pipe {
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
    if opened == LexFlag::No {
        parser.push_decl(HsDeclFrame::DerivingLoop { decl });
        return Ok(());
    }
    let block_start = parser.cur().start;
    let gcons = parser.alloc(
        NodeKind::GadtConstructors,
        Field::Constructors,
        block_start,
        block_start,
    )?;
    parser.attach(decl, gcons, Field::Constructors)?;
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
    if parser.at_block_end() == LexFlag::Yes
        || (parser.cur().kind == LexKind::KwDeriving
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
    if parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(gcons, pnode, Field::None)?;
        parser.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
        return Ok(());
    }

    let con_start = parser.cur().start;
    let gc = parser.alloc(
        NodeKind::GadtConstructor,
        Field::Constructor,
        con_start,
        con_start,
    )?;
    parser.attach(gcons, gc, Field::Constructor)?;
    decl_data_con::parse_gadt_con_names(parser, gc)?;
    parser.expect_token(LexKind::DoubleColon)?;

    parser.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
    if is_gadt_record_body_here(parser)? == LexFlag::Yes {
        return start_gadt_record_body(parser, gc);
    }

    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: gc,
        field: Field::Type,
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
    if decl_data_con::has_top_level_fat_arrow_before_brace(parser) == LexFlag::Yes {
        parser.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
        parser.push_decl(HsDeclFrame::DataConBody { dc: gc });
        parser.push_decl(HsDeclFrame::DataConAttachConstraint { dc: gc });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }
    let open = parser.expect(LexKind::LBrace)?;
    let rec = parser.alloc(NodeKind::Record, Field::Fields, open.start, open.end)?;
    let fields = parser.alloc(NodeKind::Fields, Field::Fields, open.start, open.end)?;
    parser.attach(rec, fields, Field::Fields)?;
    parser.attach(gc, rec, Field::Fields)?;
    parser.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
    parser.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
    Ok(())
}

/// After `{ fields }` in a GADT record constructor, expect `->` and parse the result type.
pub(crate) fn gadt_record_after_fields(
    parser: &mut HsParserState<'_>,
    gc: HsDraftNodeId,
) -> Result<(), ParseError> {
    parser.expect_token(LexKind::Arrow)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: gc,
        field: Field::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Check whether a GADT constructor body after `::` uses record `{ ... } -> Res` form.
fn is_gadt_record_body_here(parser: &HsParserState<'_>) -> Result<LexFlag, ParseError> {
    let mut idx = parser.pos;
    let col = parser.active_implicit_col();
    let mut in_forall = LexFlag::No;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == LexFlag::Yes
            && tok.col.0 <= col.0
        {
            return Ok(LexFlag::No);
        }
        if in_forall == LexFlag::Yes {
            if tok.kind == LexKind::Dot {
                in_forall = LexFlag::No;
                idx = idx.add_one();
            } else if matches!(tok.kind, LexKind::LParen | LexKind::LBrace) {
                idx = parser.skip_delim_at(idx);
            } else if matches!(
                tok.kind,
                LexKind::Eof | LexKind::Semicolon | LexKind::RBrace
            ) {
                return Ok(LexFlag::No);
            } else {
                idx = idx.add_one();
            }
            continue;
        }
        if tok.kind == LexKind::LBrace {
            return Ok(LexFlag::Yes);
        }
        if tok.kind == LexKind::KwForallUnicode
            || (tok.kind == LexKind::VarId && parser.tok_text(tok)?.0 == HS_CTX_FORALL)
        {
            in_forall = LexFlag::Yes;
            idx = idx.add_one();
            continue;
        }
        if matches!(
            tok.kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if matches!(
            tok.kind,
            LexKind::Arrow | LexKind::Semicolon | LexKind::RBrace | LexKind::Eof
        ) {
            return Ok(LexFlag::No);
        }
        idx = idx.add_one();
    }
    Ok(LexFlag::No)
}

/// Check if `=>` appears before `=`, `where`, `deriving`, or layout boundary in a `data` head.
fn has_top_level_fat_arrow_in_head(parser: &HsParserState<'_>) -> LexFlag {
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
            LexKind::Equals
                | LexKind::DoubleColon
                | LexKind::KwWhere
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

/// Parse the declared type constructor name of `data`/`newtype`/`data family` if present here.
pub(super) fn parse_data_head_name(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::Name)?;
        return parser.attach(decl, qual, Field::Name);
    }
    if parser.cur().kind == LexKind::ConId {
        let name_tok = parser.bump();
        let name = parser.alloc(
            NodeKind::Constructor,
            Field::Name,
            name_tok.start,
            name_tok.end,
        )?;
        return parser.attach(decl, name, Field::Name);
    }
    if parser.cur().kind == LexKind::LParen
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            LexKind::ConSym | LexKind::VarSym
        )
        && parser.peek(HsTokPos(2_usize)).kind == LexKind::RParen
    {
        let open = parser.bump();
        let op = state_atoms::parse_infix_op(parser, Field::None)?;
        let close = parser.expect(LexKind::RParen)?;
        let pid = parser.alloc(NodeKind::PrefixId, Field::Name, open.start, close.end)?;
        parser.attach(pid, op, Field::None)?;
        return parser.attach(decl, pid, Field::Name);
    }
    Ok(())
}
