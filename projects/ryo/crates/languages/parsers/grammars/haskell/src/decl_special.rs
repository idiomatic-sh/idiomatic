//! Strictly iterative parsers for `type role`, `type family`, `type instance`, standalone `deriving`,
//! `default`, and `foreign` declarations (`NP-03`, `NP-18`).

use crate::arena;
use crate::constants::{
    HS_CTX_ANYCLASS, HS_CTX_EXPORT, HS_CTX_INTERRUPTIBLE, HS_CTX_NOMINAL, HS_CTX_PHANTOM,
    HS_CTX_REPRESENTATIONAL, HS_CTX_SAFE, HS_CTX_STOCK, HS_CTX_UNSAFE, HS_CTX_VIA,
};
use crate::decl_frames::{HsClassOrInstKind, HsDeclFrame};
use crate::decl_head;
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::schema::{HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Parse `type role Name (nominal | representational | phantom | _)*` (`NP-03`, `NP-18`).
pub(crate) fn parse_type_role_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(
        HaskellNodeKind::RoleAnnotation,
        HaskellField::None,
        kw_start,
        kw_end,
    )?;
    arena::append_child(parser.draft, parent, node, child_field)?;

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Name)?;
        parser.attach(node, qual, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::ConId {
        let tok = parser.bump();
        let name = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            tok.start,
            tok.end,
        )?;
        parser.attach(node, name, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::LParen {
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
        parser.attach(node, pid, HaskellField::Name)?;
    } else {
        return Err(parser.error_here());
    }

    while parser.at_layout_boundary() == HaskellFlag::No {
        if matches!(
            parser.cur().kind,
            HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
        ) {
            break;
        }
        let role_tok = if parser.is_contextual(KeywordName(HS_CTX_NOMINAL))? == HaskellFlag::Yes {
            parser.bump_as_contextual(HaskellLexKind::KwNominal)?
        } else if parser.is_contextual(KeywordName(HS_CTX_REPRESENTATIONAL))? == HaskellFlag::Yes {
            parser.bump_as_contextual(HaskellLexKind::KwRepresentational)?
        } else if parser.is_contextual(KeywordName(HS_CTX_PHANTOM))? == HaskellFlag::Yes {
            parser.bump_as_contextual(HaskellLexKind::KwPhantom)?
        } else if parser.cur().kind == HaskellLexKind::Underscore {
            parser.bump()
        } else {
            return Err(parser.error_here());
        };
        let rnode = parser.alloc(
            HaskellNodeKind::TypeRole,
            HaskellField::Role,
            role_tok.start,
            role_tok.end,
        )?;
        parser.attach(node, rnode, HaskellField::Role)?;
    }

    parser.expand_to_prev(node, kw_start)
}

/// Parse `type family Name params [:: Kind | = r [| r -> a]] [where eqs]` (`NP-03`, `NP-18`).
pub(crate) fn parse_type_family_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(
        HaskellNodeKind::TypeFamily,
        HaskellField::None,
        kw_start,
        kw_end,
    )?;
    arena::append_child(parser.draft, parent, node, child_field)?;

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Name)?;
        parser.attach(node, qual, HaskellField::Name)?;
    } else if parser.cur().kind == HaskellLexKind::ConId {
        let nt = parser.bump();
        let name = parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            nt.start,
            nt.end,
        )?;
        parser.attach(node, name, HaskellField::Name)?;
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
        parser.attach(node, pid, HaskellField::Name)?;
    } else {
        // Infix type family head starts with LHS parameter.
    }

    decl_head::parse_data_head_params(parser, node)?;

    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Equals
    {
        parse_type_family_result_sig(parser, node)?;
    } else if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::DoubleColon
    {
        parser.advance();
        if has_where_in_type_family_head(parser) == HaskellFlag::Yes {
            parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop {
                node,
                eqs: HsDraftNodeId::NONE,
            });
        }
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl: node,
            field: HaskellField::Kind,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    } else {
        // Open type family without result/kind signature.
    }

    maybe_start_type_family_where(parser, node)
}

/// Parse `= r` / `= (r :: k)` and optional injectivity `| r -> a b` on a `type family`.
pub(super) fn parse_type_family_result_sig(
    parser: &mut HsParserState<'_>,
    node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let eq = parser.bump();
    let res_start = parser.cur().start;
    let res = parser.alloc(
        HaskellNodeKind::TypeFamilyResult,
        HaskellField::Result,
        eq.start,
        res_start,
    )?;
    parser.attach(node, res, HaskellField::Result)?;
    if parser.cur().kind == HaskellLexKind::LParen {
        parser.jump_past_delim();
        let binder = parser.alloc(
            HaskellNodeKind::TypeBinder,
            HaskellField::None,
            res_start,
            parser.prev_end(),
        )?;
        parser.attach(res, binder, HaskellField::None)?;
    } else if parser.cur().kind == HaskellLexKind::VarId {
        let rv = parser.bump();
        let rvn = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::None,
            rv.start,
            rv.end,
        )?;
        parser.attach(res, rvn, HaskellField::None)?;
    } else {
        return Err(parser.error_here());
    }
    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Pipe {
        decl_head::parse_type_family_injectivity(parser, node)?;
    }
    Ok(())
}

/// Iteratively parse closed `type family ... where` equations (`LHS = RHS`).
pub(crate) fn type_family_eqs_loop(
    parser: &mut HsParserState<'_>,
    node: HsDraftNodeId,
    eqs: HsDraftNodeId,
) -> Result<(), ParseError> {
    if eqs == HsDraftNodeId::NONE {
        return maybe_start_type_family_where(parser, node);
    }
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, eqs, end)?;
        arena::expand_end(parser.draft, node, end)?;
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
        parser.attach(eqs, pnode, HaskellField::None)?;
        parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
        return Ok(());
    }
    let eq_start = parser.cur().start;
    let eq = parser.alloc(
        HaskellNodeKind::Equation,
        HaskellField::Equation,
        eq_start,
        eq_start,
    )?;
    parser.attach(eqs, eq, HaskellField::Equation)?;
    parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
    parser.push_decl(HsDeclFrame::TypeFamilyEqAfterLhs { eq });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// After LHS of a closed type family equation, expect `=` and parse RHS type.
pub(crate) fn type_family_eq_after_lhs(
    parser: &mut HsParserState<'_>,
    eq: HsDraftNodeId,
) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    parser.attach(eq, lhs, HaskellField::Type)?;
    parser.expect_token(HaskellLexKind::Equals)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: eq,
        field: HaskellField::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Parse `type instance [forall ...] LHS = RHS` (`NP-03`).
pub(crate) fn parse_type_instance_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(
        HaskellNodeKind::TypeInstance,
        HaskellField::None,
        kw_start,
        kw_end,
    )?;
    arena::append_child(parser.draft, parent, node, child_field)?;
    parser.push_decl(HsDeclFrame::TypeInstanceAfterLhs { node });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// After LHS of `type instance`, expect `=` and parse RHS type.
pub(crate) fn type_instance_after_lhs(
    parser: &mut HsParserState<'_>,
    node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let lhs = parser.take_result()?;
    parser.attach(node, lhs, HaskellField::Type)?;
    parser.expect_token(HaskellLexKind::Equals)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: node,
        field: HaskellField::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Parse standalone `deriving [stock|newtype|anyclass|via T] instance [Context =>] Head` (`NP-03`, `NP-18`).
pub(crate) fn parse_standalone_deriving(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let decl = parser.alloc(
        HaskellNodeKind::DerivingInstance,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    if parser.is_contextual(KeywordName(HS_CTX_VIA))? == HaskellFlag::Yes {
        let via_kw = parser.bump_as_contextual(HaskellLexKind::KwVia)?;
        let via = parser.alloc(
            HaskellNodeKind::Via,
            HaskellField::Via,
            via_kw.start,
            via_kw.end,
        )?;
        parser.attach(decl, via, HaskellField::Via)?;
        parser.push_decl(HsDeclFrame::StandaloneDerivingAfterVia { decl, via });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    if parser.cur().kind == HaskellLexKind::KwNewtype {
        let strategy = parser.bump();
        let snode = parser.alloc(
            HaskellNodeKind::DerivingStrategy,
            HaskellField::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, HaskellField::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_STOCK))? == HaskellFlag::Yes {
        let strategy = parser.bump_as_contextual(HaskellLexKind::KwStock)?;
        let snode = parser.alloc(
            HaskellNodeKind::DerivingStrategy,
            HaskellField::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, HaskellField::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_ANYCLASS))? == HaskellFlag::Yes {
        let strategy = parser.bump_as_contextual(HaskellLexKind::KwAnyclass)?;
        let snode = parser.alloc(
            HaskellNodeKind::DerivingStrategy,
            HaskellField::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, HaskellField::Strategy)?;
    } else {
        // Default deriving strategy.
    }

    parser.expect_token(HaskellLexKind::KwInstance)?;
    parser.push_decl(HsDeclFrame::ClassOrInstContextLoop {
        decl,
        kind: HsClassOrInstKind::StandaloneDeriving,
    });
    Ok(())
}

/// After `via <Type>` in standalone `deriving via T instance ...`, parse `instance [Context =>] Head`.
pub(crate) fn standalone_deriving_after_via(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    via: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(via, ty, HaskellField::Type)?;
    parser.expect_token(HaskellLexKind::KwInstance)?;
    parser.push_decl(HsDeclFrame::ClassOrInstContextLoop {
        decl,
        kind: HsClassOrInstKind::StandaloneDeriving,
    });
    Ok(())
}

/// Parse `default [Class] (T1, T2)` or class `default foo :: Type` (`NP-03`).
pub(crate) fn parse_default_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let is_named_default = parser.cur().kind == HaskellLexKind::ConId
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::LParen;
    if parser.cur().kind == HaskellLexKind::LParen || is_named_default {
        let decl = parser.alloc(
            HaskellNodeKind::DefaultTypes,
            HaskellField::None,
            kw.start,
            kw.end,
        )?;
        arena::append_child(parser.draft, parent, decl, child_field)?;
        if is_named_default {
            let cls = parser.bump();
            let cnode = parser.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                cls.start,
                cls.end,
            )?;
            parser.attach(decl, cnode, HaskellField::Name)?;
        }
        parser.expect_token(HaskellLexKind::LParen)?;
        if parser.cur().kind == HaskellLexKind::RParen {
            let close = parser.bump();
            return arena::expand_end(parser.draft, decl, close.end);
        }
        parser.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Type,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    let decl = parser.alloc(
        HaskellNodeKind::DefaultSignature,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    loop {
        let name = state_atoms::parse_decl_ident_or_op(parser, HaskellField::Name)?;
        parser.attach(decl, name, HaskellField::Name)?;
        if parser.cur().kind == HaskellLexKind::Comma {
            parser.advance();
            continue;
        }
        break;
    }
    parser.expect_token(HaskellLexKind::DoubleColon)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl,
        field: HaskellField::Type,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Iteratively parse comma-separated types inside `default (T1, T2)`.
pub(crate) fn default_types_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::RParen {
        let close = parser.bump();
        return arena::expand_end(parser.draft, decl, close.end);
    }
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
        if parser.cur().kind == HaskellLexKind::RParen {
            let close = parser.bump();
            return arena::expand_end(parser.draft, decl, close.end);
        }
        parser.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Type,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Parse `foreign import/export cconv [safety] [entity] var :: Type` (`NP-03`, `NP-18`).
pub(crate) fn parse_foreign_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let kind = if parser.is_contextual(KeywordName(HS_CTX_EXPORT))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwExport)?;
        HaskellNodeKind::ForeignExport
    } else {
        parser.expect_token(HaskellLexKind::KwImport)?;
        HaskellNodeKind::ForeignImport
    };
    let decl = parser.alloc(kind, HaskellField::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    if parser.cur().kind == HaskellLexKind::VarId {
        let cconv_tok = parser.bump();
        let cconv = parser.alloc(
            HaskellNodeKind::CallingConvention,
            HaskellField::CallingConvention,
            cconv_tok.start,
            cconv_tok.end,
        )?;
        parser.attach(decl, cconv, HaskellField::CallingConvention)?;
    } else {
        return Err(parser.error_here());
    }

    if parser.cur().kind == HaskellLexKind::VarId
        && parser.peek(HsTokPos(1_usize)).kind != HaskellLexKind::DoubleColon
        && matches!(
            parser.tok_text(parser.cur())?.0,
            HS_CTX_SAFE | HS_CTX_UNSAFE | HS_CTX_INTERRUPTIBLE
        )
    {
        let safety_tok = parser.bump();
        let safety = parser.alloc(
            HaskellNodeKind::Safety,
            HaskellField::Safety,
            safety_tok.start,
            safety_tok.end,
        )?;
        parser.attach(decl, safety, HaskellField::Safety)?;
    }

    if parser.cur().kind == HaskellLexKind::StringLit {
        let ent_tok = parser.bump();
        let ent = parser.alloc(
            HaskellNodeKind::Entity,
            HaskellField::Entity,
            ent_tok.start,
            ent_tok.end,
        )?;
        parser.attach(decl, ent, HaskellField::Entity)?;
    }

    let sig_start = parser.cur().start;
    let sig = parser.alloc(
        HaskellNodeKind::Signature,
        HaskellField::Signature,
        sig_start,
        sig_start,
    )?;
    parser.attach(decl, sig, HaskellField::Signature)?;
    let name = state_atoms::parse_decl_ident_or_op(parser, HaskellField::Name)?;
    parser.attach(sig, name, HaskellField::Name)?;
    parser.expect_token(HaskellLexKind::DoubleColon)?;
    parser.push_decl(HsDeclFrame::ForeignAfterType { decl, sig });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// After parsing type of `foreign import`/`export`, attach to `Signature` and expand `decl`.
pub(crate) fn foreign_after_type(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
    sig: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(sig, ty, HaskellField::Type)?;
    let span = arena::draft_span(parser.draft, sig)?;
    arena::expand_end(parser.draft, decl, span.end)
}

/// Open optional `where` closed-family equations block on `TypeFamily`.
pub(super) fn maybe_start_type_family_where(
    parser: &mut HsParserState<'_>,
    node: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::KwWhere
    {
        let where_kw = parser.bump();
        arena::expand_end(parser.draft, node, where_kw.end)?;
        let opened = parser.open_layout(HsLayoutKind::DeclBlock);
        if opened == HaskellFlag::Yes {
            let block_start = parser.cur().start;
            let eqs = parser.alloc(
                HaskellNodeKind::Equations,
                HaskellField::ClosedFamily,
                block_start,
                block_start,
            )?;
            parser.attach(node, eqs, HaskellField::ClosedFamily)?;
            parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
            return Ok(());
        }
    }
    let end = parser.prev_end();
    arena::expand_end(parser.draft, node, end)
}

/// Check if `where` follows a type family's `:: Kind` signature before layout boundary.
fn has_where_in_type_family_head(parser: &HsParserState<'_>) -> HaskellFlag {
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
            HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LBrace
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == HaskellLexKind::KwWhere {
            return HaskellFlag::Yes;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
        ) {
            return HaskellFlag::No;
        }
        idx = idx.add_one();
    }
    HaskellFlag::No
}
