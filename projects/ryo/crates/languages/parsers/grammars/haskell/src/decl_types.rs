//! Strictly iterative parser for `type` synonyms, `class`, `instance`, fixity, and `pattern` declarations (`NP-03`, `NP-17`).

use crate::arena;
use crate::constants::{HS_CTX_FAMILY, HS_CTX_ROLE, HS_KW_DATA};
use crate::decl_data;
use crate::decl_frames::{HsClassOrInstKind, HsDeclFrame, HsDeclPlacement};
use crate::decl_head;
use crate::decl_special;
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Active side while parsing a `class` functional dependency (`matched -> determined`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsFundepSide {
    /// Collecting left-hand `Matched` variables before `->`.
    Matched,
    /// Collecting right-hand `Determined` variables after `->`.
    Determined,
}

/// Dispatch keyword-led Haskell declarations (`data`, `newtype`, `type`, `class`, `instance`, `deriving`, `default`, `infix*`, `foreign`).
pub(crate) fn parse_keyword_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if kind == HaskellLexKind::KwData {
        return decl_data::parse_data_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwNewtype {
        return decl_data::parse_newtype_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwType {
        return parse_type_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwClass {
        return parse_class_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwInstance {
        return parse_instance_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwDeriving {
        return decl_special::parse_standalone_deriving(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwDefault {
        return decl_special::parse_default_decl(parser, parent, child_field);
    }
    if matches!(
        kind,
        HaskellLexKind::KwInfix | HaskellLexKind::KwInfixl | HaskellLexKind::KwInfixr
    ) {
        return parse_fixity_decl(parser, parent, child_field);
    }
    if kind == HaskellLexKind::KwForeign {
        return decl_special::parse_foreign_decl(parser, parent, child_field);
    }
    Err(parser.error_here())
}

/// Parse `type` synonym, `type family`, `type instance`, `type role`, or standalone kind signature `type Foo :: Kind`.
pub(super) fn parse_type_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();

    if parser.is_contextual(KeywordName(HS_CTX_ROLE))? == HaskellFlag::Yes {
        let role_kw = parser.bump_as_contextual(HaskellLexKind::KwRole)?;
        return decl_special::parse_type_role_decl(
            parser,
            parent,
            child_field,
            kw.start,
            role_kw.end,
        );
    }

    if parser.is_contextual(KeywordName(HS_CTX_FAMILY))? == HaskellFlag::Yes {
        let fam_kw = parser.bump_as_contextual(HaskellLexKind::KwFamily)?;
        return decl_special::parse_type_family_decl(
            parser,
            parent,
            child_field,
            kw.start,
            fam_kw.end,
        );
    }

    if parser.cur().kind == HaskellLexKind::KwInstance {
        let inst_kw = parser.bump();
        return decl_special::parse_type_instance_decl(
            parser,
            parent,
            child_field,
            kw.start,
            inst_kw.end,
        );
    }

    let decl = parser.alloc(
        HaskellNodeKind::TypeSynonym,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Name)?;
        parser.attach(decl, qual, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::ConId {
        let nt = parser.bump();
        let name = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            nt.start,
            nt.end,
        )?;
        parser.attach(decl, name, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::LParen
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
        parser.attach(decl, pid, HaskellField::Name)?;
    } else {
        // Infix or parameterized type synonym LHS starts with a parameter.
    }

    decl_head::parse_data_head_params(parser, decl)?;

    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        arena::draft_node_mut(parser.draft, decl)?.set_kind(HaskellNodeKind::KindSignature);
        parser.push_decl(HsDeclFrame::FinishTypeSynonym { syn: decl });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Equals
    {
        parser.advance();
        parser.push_decl(HsDeclFrame::FinishTypeSynonym { syn: decl });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    parser.expand_to_prev(decl, kw.start)
}

/// Attach parsed RHS type to `TypeSynonym` or `KindSignature`, and parse optional injectivity `| r -> x`.
pub(crate) fn finish_type_synonym(
    parser: &mut HsParserState<'_>,
    syn: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(syn, ty, HaskellField::Type)?;
    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Pipe {
        decl_head::parse_type_family_injectivity(parser, syn)?;
    }
    Ok(())
}

/// Parse `class [Context =>] Name params [| fundeps] [where class_decls]`.
pub(super) fn parse_class_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let decl = parser.alloc(HaskellNodeKind::Class, HaskellField::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    parser.push_decl(HsDeclFrame::ClassOrInstContextLoop {
        decl,
        kind: HsClassOrInstKind::Class,
    });
    Ok(())
}

/// Parse `instance [pragma] [Context =>] Head [where instance_decls]`.
pub(super) fn parse_instance_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let decl = parser.alloc(
        HaskellNodeKind::Instance,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    while parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(decl, pnode, HaskellField::None)?;
    }

    parser.push_decl(HsDeclFrame::ClassOrInstContextLoop {
        decl,
        kind: HsClassOrInstKind::Instance,
    });
    Ok(())
}

/// Parse optional `forall` and `Context =>` constraints on `Class`/`Instance`/`DerivingInstance`, then declared `Name` (`NP-17`).
pub(crate) fn class_or_inst_context_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    kind: HsClassOrInstKind,
) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(decl, pnode, HaskellField::None)?;
    }
    decl_head::parse_optional_decl_forall(parser, decl)?;
    if has_top_level_fat_arrow_in_class_head(parser) == HaskellFlag::Yes {
        parser.push_decl(HsDeclFrame::ClassOrInstContextLoop { decl, kind });
        parser.push_decl(HsDeclFrame::ClassOrInstAfterConstraint { decl });
        parser.push_type(HsTypeFrame::StartTypeConstraint);
        return Ok(());
    }

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Name)?;
        parser.attach(decl, qual, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::ConId {
        let nt = parser.bump();
        let name = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            nt.start,
            nt.end,
        )?;
        parser.attach(decl, name, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::LParen
        && matches!(
            parser.peek(HsTokPos(1_usize)).kind,
            HaskellLexKind::ConSym | HaskellLexKind::VarSym | HaskellLexKind::Tilde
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
        parser.attach(decl, pid, HaskellField::Name)?;
    } else {
        // Infix or parenthesized class/instance head continues into head args.
    }

    parser.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
    Ok(())
}

/// Expect `=>`, wrap parsed constraint in `Context`, and attach as `HaskellField::Context` (`NP-17`).
pub(crate) fn class_or_inst_after_constraint(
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

/// Iteratively parse head type arguments after class/instance `Name`, then optional fundeps and `where` block.
pub(crate) fn class_or_inst_head_args_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    kind: HsClassOrInstKind,
) -> Result<(), ParseError> {
    while parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::Pragma
    {
        let pragma = parser.bump();
        let pnode = parser.alloc(
            HaskellNodeKind::Pragma,
            HaskellField::None,
            pragma.start,
            pragma.end,
        )?;
        parser.attach(decl, pnode, HaskellField::None)?;
    }

    if parser.at_layout_boundary() == HaskellFlag::Yes
        || matches!(
            parser.cur().kind,
            HaskellLexKind::KwWhere
                | HaskellLexKind::Pipe
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        )
    {
        return finish_class_or_inst_head(parser, decl, kind);
    }

    if parser.cur().kind == HaskellLexKind::DoubleColon {
        parser.advance();
        parser.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Kind,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }

    if parser.cur().kind == HaskellLexKind::At {
        parser.advance();
    }

    if matches!(
        parser.cur().kind,
        HaskellLexKind::ConSym | HaskellLexKind::VarSym | HaskellLexKind::Backtick
    ) {
        let op = state_atoms::parse_infix_op(parser, HaskellField::Operator)?;
        parser.attach(decl, op, HaskellField::Operator)?;
        parser.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
        return Ok(());
    }

    parser.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl,
        field: HaskellField::Type,
    });
    parser.push_type(HsTypeFrame::StartTypeAtom);
    Ok(())
}

/// Finish class/instance/standalone-deriving head: parse optional fundeps and optional `where` body.
pub(super) fn finish_class_or_inst_head(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    kind: HsClassOrInstKind,
) -> Result<(), ParseError> {
    if kind == HsClassOrInstKind::Class
        && parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::Pipe
    {
        parse_fundeps(parser, decl)?;
    }

    if kind != HsClassOrInstKind::StandaloneDeriving
        && parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::KwWhere
    {
        let where_kw = parser.bump();
        arena::expand_end(parser.draft, decl, where_kw.end)?;
        let opened = parser.open_layout(HsLayoutKind::DeclBlock);
        if opened == HaskellFlag::Yes {
            let body_start = parser.cur().start;
            let body_kind = if kind == HsClassOrInstKind::Class {
                HaskellNodeKind::ClassDeclarations
            } else {
                HaskellNodeKind::InstanceDeclarations
            };
            let body = parser.alloc(
                body_kind,
                HaskellField::Declarations,
                body_start,
                body_start,
            )?;
            parser.attach(decl, body, HaskellField::Declarations)?;
            parser.push_decl(HsDeclFrame::FinishBlockDecl { decl, body });
            parser.push_decl(HsDeclFrame::DeclBlockLoop {
                container: body,
                child_field: HaskellField::Declaration,
                placement: HsDeclPlacement::NestedBlock,
            });
            return Ok(());
        }
    }

    let end = parser.prev_end();
    arena::expand_end(parser.draft, decl, end)
}

/// Finalize `Class` or `Instance` span after its `where` declaration block completes.
pub(crate) fn finish_block_decl(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    body: HsDraftNodeId,
) -> Result<(), ParseError> {
    let span = arena::draft_span(parser.draft, body)?;
    arena::expand_end(parser.draft, decl, span.end)
}

/// Attach a parsed type (`parser.result`) to `decl` under `field`.
pub(crate) fn attach_decl_type(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    field: HaskellField,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(decl, ty, field)
}

/// Check if `=>` appears at depth 0 before `where`, `|`, `;`, `}`, EOF, or layout boundary.
fn has_top_level_fat_arrow_in_class_head(parser: &HsParserState<'_>) -> HaskellFlag {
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
            HaskellLexKind::KwWhere
                | HaskellLexKind::Pipe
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

/// Parse `| a b -> c, d -> e` functional dependencies on a `class` declaration.
pub(super) fn parse_fundeps(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pipe = parser.expect(HaskellLexKind::Pipe)?;
    let fundeps = parser.alloc(
        HaskellNodeKind::Fundeps,
        HaskellField::Fundeps,
        pipe.start,
        pipe.end,
    )?;
    parser.attach(decl, fundeps, HaskellField::Fundeps)?;
    let mut active_fd = HsOptionalIdx::Absent;
    let mut side = HsFundepSide::Matched;
    while parser.at_layout_boundary() == HaskellFlag::No {
        let kind = parser.cur().kind;
        if matches!(
            kind,
            HaskellLexKind::KwWhere
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        ) {
            break;
        }
        if kind == HaskellLexKind::Comma {
            parser.advance();
            active_fd = HsOptionalIdx::Absent;
            side = HsFundepSide::Matched;
            continue;
        }
        let fd = match active_fd {
            HsOptionalIdx::At(idx) => idx,
            HsOptionalIdx::Absent => {
                let fd_start = parser.cur().start;
                let created = parser.alloc(
                    HaskellNodeKind::Fundep,
                    HaskellField::Fundep,
                    fd_start,
                    fd_start,
                )?;
                parser.attach(fundeps, created, HaskellField::Fundep)?;
                active_fd = HsOptionalIdx::At(created);
                created
            }
        };
        if kind == HaskellLexKind::Arrow {
            let arrow = parser.bump();
            arena::expand_end(parser.draft, fd, arrow.end)?;
            side = HsFundepSide::Determined;
            continue;
        }
        if kind == HaskellLexKind::VarId {
            let var_tok = parser.bump();
            let field = match side {
                HsFundepSide::Matched => HaskellField::Matched,
                HsFundepSide::Determined => HaskellField::Determined,
            };
            let vn = parser.alloc(HaskellNodeKind::Variable, field, var_tok.start, var_tok.end)?;
            parser.attach(fd, vn, field)?;
            continue;
        }
        return Err(parser.error_here());
    }
    Ok(())
}

/// Parse `infix` / `infixl` / `infixr` fixity declaration.
pub(super) fn parse_fixity_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let decl = parser.alloc(
        HaskellNodeKind::Fixity,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    if parser.cur().kind == HaskellLexKind::IntLit {
        let prec = state_atoms::parse_literal(parser, HaskellField::Precedence)?;
        parser.attach(decl, prec, HaskellField::Precedence)?;
    }
    while parser.at_layout_boundary() == HaskellFlag::No {
        let kind = parser.cur().kind;
        if matches!(
            kind,
            HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
        ) {
            break;
        }
        if kind == HaskellLexKind::Comma {
            parser.advance();
            continue;
        }
        if kind == HaskellLexKind::KwType
            || parser.is_contextual(KeywordName(HS_KW_DATA))? == HaskellFlag::Yes
        {
            let ns_tok = parser.bump();
            let ns = parser.alloc(
                HaskellNodeKind::Namespace,
                HaskellField::Namespace,
                ns_tok.start,
                ns_tok.end,
            )?;
            parser.attach(decl, ns, HaskellField::Namespace)?;
            continue;
        }
        if state_atoms::is_infix_op_here(parser) == HaskellFlag::Yes {
            let op = state_atoms::parse_infix_op(parser, HaskellField::Operator)?;
            parser.attach(decl, op, HaskellField::Operator)?;
        } else {
            return Err(parser.error_here());
        }
    }
    parser.expand_to_prev(decl, kw.start)
}

/// Check whether contextual `pattern` starts a `PatternSynonym` declaration rather than `pattern x = ...`.
pub(crate) fn looks_like_pattern_synonym(parser: &HsParserState<'_>) -> HaskellFlag {
    let next = parser.peek(HsTokPos(1_usize));
    if next.kind == HaskellLexKind::ConId {
        return HaskellFlag::Yes;
    }
    if next.kind == HaskellLexKind::LParen {
        let after = parser.skip_delim_at(parser.pos.add_one());
        if matches!(
            parser.tok_at(after).kind,
            HaskellLexKind::DoubleColon
                | HaskellLexKind::Equals
                | HaskellLexKind::LeftArrow
                | HaskellLexKind::Comma
        ) {
            return HaskellFlag::Yes;
        }
    }
    if next.kind == HaskellLexKind::VarId
        && matches!(
            parser.peek(HsTokPos(2_usize)).kind,
            HaskellLexKind::ConSym | HaskellLexKind::Backtick
        )
    {
        return HaskellFlag::Yes;
    }
    HaskellFlag::No
}

/// Parse a `PatternSynonym` declaration (`pattern Foo :: ...`, `pattern Foo x = ...`, `pattern Foo x <- ... [where ...]`).
pub(crate) fn parse_pattern_synonym(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump_as_contextual(HaskellLexKind::KwPattern)?;
    let decl = parser.alloc(
        HaskellNodeKind::PatternSynonym,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    while parser.at_layout_boundary() == HaskellFlag::No {
        let kind = parser.cur().kind;
        if matches!(
            kind,
            HaskellLexKind::KwWhere
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        ) {
            break;
        }
        if matches!(
            kind,
            HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LBrace
        ) {
            parser.jump_past_delim();
        } else {
            parser.advance();
        }
    }
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::KwWhere
    {
        let where_kw = parser.bump();
        arena::expand_end(parser.draft, decl, where_kw.end)?;
        let opened = parser.open_layout(HsLayoutKind::Where);
        if opened == HaskellFlag::Yes {
            let body_start = parser.cur().start;
            let body = parser.alloc(
                HaskellNodeKind::LocalBinds,
                HaskellField::Binds,
                body_start,
                body_start,
            )?;
            parser.attach(decl, body, HaskellField::Binds)?;
            parser.push_decl(HsDeclFrame::FinishBlockDecl { decl, body });
            parser.push_decl(HsDeclFrame::DeclBlockLoop {
                container: body,
                child_field: HaskellField::Decl,
                placement: HsDeclPlacement::NestedBlock,
            });
            return Ok(());
        }
    }
    parser.expand_to_prev(decl, kw.start)
}
