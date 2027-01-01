//! Strictly iterative parsers for `type role`, `type family`, `type instance`, standalone `deriving`,
//! `default`, and `foreign` declarations (`NP-03`, `NP-18`).

use crate::arena;
use crate::constants::{
    HS_CTX_ANYCLASS, HS_CTX_EXPORT, HS_CTX_INTERRUPTIBLE, HS_CTX_NOMINAL, HS_CTX_PHANTOM,
    HS_CTX_REPRESENTATIONAL, HS_CTX_SAFE, HS_CTX_STOCK, HS_CTX_UNSAFE, HS_CTX_VIA,
};
use crate::decl_frames::{HsClassOrInstKind, HsDeclFrame};
use crate::decl_head;
use crate::fields::Field;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::{HsLayoutKind, LexKind};
use crate::schema::{HsDraftNodeId, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Parse `type role Name (nominal | representational | phantom | _)*` (`NP-03`, `NP-18`).
pub(crate) fn parse_type_role_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(NodeKind::RoleAnnotation, Field::None, kw_start, kw_end)?;
    arena::append_child(parser.draft, parent, node, child_field)?;

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::Name)?;
        parser.attach(node, qual, Field::Name)?;
    } else if parser.cur().kind == LexKind::ConId {
        let tok = parser.bump();
        let name = parser.alloc(NodeKind::Constructor, Field::Name, tok.start, tok.end)?;
        parser.attach(node, name, Field::Name)?;
    } else if parser.cur().kind == LexKind::LParen {
        let open = parser.bump();
        let op = state_atoms::parse_infix_op(parser, Field::None)?;
        let close = parser.expect(LexKind::RParen)?;
        let pid = parser.alloc(NodeKind::PrefixId, Field::Name, open.start, close.end)?;
        parser.attach(pid, op, Field::None)?;
        parser.attach(node, pid, Field::Name)?;
    } else {
        return Err(parser.error_here());
    }

    while parser.at_layout_boundary() == LexFlag::No {
        if matches!(
            parser.cur().kind,
            LexKind::Semicolon | LexKind::RBrace | LexKind::Eof
        ) {
            break;
        }
        let role_tok = if parser.is_contextual(KeywordName(HS_CTX_NOMINAL))? == LexFlag::Yes {
            parser.bump_as_contextual(LexKind::KwNominal)?
        } else if parser.is_contextual(KeywordName(HS_CTX_REPRESENTATIONAL))? == LexFlag::Yes {
            parser.bump_as_contextual(LexKind::KwRepresentational)?
        } else if parser.is_contextual(KeywordName(HS_CTX_PHANTOM))? == LexFlag::Yes {
            parser.bump_as_contextual(LexKind::KwPhantom)?
        } else if parser.cur().kind == LexKind::Underscore {
            parser.bump()
        } else {
            return Err(parser.error_here());
        };
        let rnode = parser.alloc(
            NodeKind::TypeRole,
            Field::Role,
            role_tok.start,
            role_tok.end,
        )?;
        parser.attach(node, rnode, Field::Role)?;
    }

    parser.expand_to_prev(node, kw_start)
}

/// Parse `type family Name params [:: Kind | = r [| r -> a]] [where eqs]` (`NP-03`, `NP-18`).
pub(crate) fn parse_type_family_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(NodeKind::TypeFamily, Field::None, kw_start, kw_end)?;
    arena::append_child(parser.draft, parent, node, child_field)?;

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::Name)?;
        parser.attach(node, qual, Field::Name)?;
    } else if parser.cur().kind == LexKind::ConId {
        let nt = parser.bump();
        let name = parser.alloc(NodeKind::Constructor, Field::Name, nt.start, nt.end)?;
        parser.attach(node, name, Field::Name)?;
    } else if parser.cur().kind == LexKind::LParen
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
        parser.attach(node, pid, Field::Name)?;
    } else {
        // Infix type family head starts with LHS parameter.
    }

    decl_head::parse_data_head_params(parser, node)?;

    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Equals {
        parse_type_family_result_sig(parser, node)?;
    } else if parser.at_layout_boundary() == LexFlag::No
        && parser.cur().kind == LexKind::DoubleColon
    {
        parser.advance();
        if has_where_in_type_family_head(parser) == LexFlag::Yes {
            parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop {
                node,
                eqs: HsDraftNodeId::NONE,
            });
        }
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl: node,
            field: Field::Kind,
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
        NodeKind::TypeFamilyResult,
        Field::Result,
        eq.start,
        res_start,
    )?;
    parser.attach(node, res, Field::Result)?;
    if parser.cur().kind == LexKind::LParen {
        parser.jump_past_delim();
        let binder = parser.alloc(
            NodeKind::TypeBinder,
            Field::None,
            res_start,
            parser.prev_end(),
        )?;
        parser.attach(res, binder, Field::None)?;
    } else if parser.cur().kind == LexKind::VarId {
        let rv = parser.bump();
        let rvn = parser.alloc(NodeKind::Variable, Field::None, rv.start, rv.end)?;
        parser.attach(res, rvn, Field::None)?;
    } else {
        return Err(parser.error_here());
    }
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::Pipe {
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
    if parser.at_block_end() == LexFlag::Yes {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, eqs, end)?;
        arena::expand_end(parser.draft, node, end)?;
        return Ok(());
    }
    if parser.cur().kind == LexKind::Pragma {
        let pragma = parser.bump();
        let pnode = parser.alloc(NodeKind::Pragma, Field::None, pragma.start, pragma.end)?;
        parser.attach(eqs, pnode, Field::None)?;
        parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
        return Ok(());
    }
    let eq_start = parser.cur().start;
    let eq = parser.alloc(NodeKind::Equation, Field::Equation, eq_start, eq_start)?;
    parser.attach(eqs, eq, Field::Equation)?;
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
    parser.attach(eq, lhs, Field::Type)?;
    parser.expect_token(LexKind::Equals)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: eq,
        field: Field::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Parse `type instance [forall ...] LHS = RHS` (`NP-03`).
pub(crate) fn parse_type_instance_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
    kw_start: SourceOffset,
    kw_end: SourceOffset,
) -> Result<(), ParseError> {
    let node = parser.alloc(NodeKind::TypeInstance, Field::None, kw_start, kw_end)?;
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
    parser.attach(node, lhs, Field::Type)?;
    parser.expect_token(LexKind::Equals)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl: node,
        field: Field::Result,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Parse standalone `deriving [stock|newtype|anyclass|via T] instance [Context =>] Head` (`NP-03`, `NP-18`).
pub(crate) fn parse_standalone_deriving(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let decl = parser.alloc(NodeKind::DerivingInstance, Field::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    if parser.is_contextual(KeywordName(HS_CTX_VIA))? == LexFlag::Yes {
        let via_kw = parser.bump_as_contextual(LexKind::KwVia)?;
        let via = parser.alloc(NodeKind::Via, Field::Via, via_kw.start, via_kw.end)?;
        parser.attach(decl, via, Field::Via)?;
        parser.push_decl(HsDeclFrame::StandaloneDerivingAfterVia { decl, via });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    if parser.cur().kind == LexKind::KwNewtype {
        let strategy = parser.bump();
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, Field::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_STOCK))? == LexFlag::Yes {
        let strategy = parser.bump_as_contextual(LexKind::KwStock)?;
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, Field::Strategy)?;
    } else if parser.is_contextual(KeywordName(HS_CTX_ANYCLASS))? == LexFlag::Yes {
        let strategy = parser.bump_as_contextual(LexKind::KwAnyclass)?;
        let snode = parser.alloc(
            NodeKind::DerivingStrategy,
            Field::Strategy,
            strategy.start,
            strategy.end,
        )?;
        parser.attach(decl, snode, Field::Strategy)?;
    } else {
        // Default deriving strategy.
    }

    parser.expect_token(LexKind::KwInstance)?;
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
    parser.attach(via, ty, Field::Type)?;
    parser.expect_token(LexKind::KwInstance)?;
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
    child_field: Field,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let is_named_default = parser.cur().kind == LexKind::ConId
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::LParen;
    if parser.cur().kind == LexKind::LParen || is_named_default {
        let decl = parser.alloc(NodeKind::DefaultTypes, Field::None, kw.start, kw.end)?;
        arena::append_child(parser.draft, parent, decl, child_field)?;
        if is_named_default {
            let cls = parser.bump();
            let cnode = parser.alloc(NodeKind::Constructor, Field::Name, cls.start, cls.end)?;
            parser.attach(decl, cnode, Field::Name)?;
        }
        parser.expect_token(LexKind::LParen)?;
        if parser.cur().kind == LexKind::RParen {
            let close = parser.bump();
            return arena::expand_end(parser.draft, decl, close.end);
        }
        parser.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: Field::Type,
        });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }

    let decl = parser.alloc(NodeKind::DefaultSignature, Field::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;
    loop {
        let name = state_atoms::parse_decl_ident_or_op(parser, Field::Name)?;
        parser.attach(decl, name, Field::Name)?;
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
            continue;
        }
        break;
    }
    parser.expect_token(LexKind::DoubleColon)?;
    parser.push_decl(HsDeclFrame::AttachDeclType {
        decl,
        field: Field::Type,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Iteratively parse comma-separated types inside `default (T1, T2)`.
pub(crate) fn default_types_loop(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::RParen {
        let close = parser.bump();
        return arena::expand_end(parser.draft, decl, close.end);
    }
    if parser.cur().kind == LexKind::Comma {
        parser.advance();
        if parser.cur().kind == LexKind::RParen {
            let close = parser.bump();
            return arena::expand_end(parser.draft, decl, close.end);
        }
        parser.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
        parser.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: Field::Type,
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
    child_field: Field,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let kind = if parser.is_contextual(KeywordName(HS_CTX_EXPORT))? == LexFlag::Yes {
        parser.advance_as_contextual(LexKind::KwExport)?;
        NodeKind::ForeignExport
    } else {
        parser.expect_token(LexKind::KwImport)?;
        NodeKind::ForeignImport
    };
    let decl = parser.alloc(kind, Field::None, kw.start, kw.end)?;
    arena::append_child(parser.draft, parent, decl, child_field)?;

    if parser.cur().kind == LexKind::VarId {
        let cconv_tok = parser.bump();
        let cconv = parser.alloc(
            NodeKind::CallingConvention,
            Field::CallingConvention,
            cconv_tok.start,
            cconv_tok.end,
        )?;
        parser.attach(decl, cconv, Field::CallingConvention)?;
    } else {
        return Err(parser.error_here());
    }

    if parser.cur().kind == LexKind::VarId
        && parser.peek(HsTokPos(1_usize)).kind != LexKind::DoubleColon
        && matches!(
            parser.tok_text(parser.cur())?.0,
            HS_CTX_SAFE | HS_CTX_UNSAFE | HS_CTX_INTERRUPTIBLE
        )
    {
        let safety_tok = parser.bump();
        let safety = parser.alloc(
            NodeKind::Safety,
            Field::Safety,
            safety_tok.start,
            safety_tok.end,
        )?;
        parser.attach(decl, safety, Field::Safety)?;
    }

    if parser.cur().kind == LexKind::StringLit {
        let ent_tok = parser.bump();
        let ent = parser.alloc(NodeKind::Entity, Field::Entity, ent_tok.start, ent_tok.end)?;
        parser.attach(decl, ent, Field::Entity)?;
    }

    let sig_start = parser.cur().start;
    let sig = parser.alloc(NodeKind::Signature, Field::Signature, sig_start, sig_start)?;
    parser.attach(decl, sig, Field::Signature)?;
    let name = state_atoms::parse_decl_ident_or_op(parser, Field::Name)?;
    parser.attach(sig, name, Field::Name)?;
    parser.expect_token(LexKind::DoubleColon)?;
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
    parser.attach(sig, ty, Field::Type)?;
    let span = arena::draft_span(parser.draft, sig)?;
    arena::expand_end(parser.draft, decl, span.end)
}

/// Open optional `where` closed-family equations block on `TypeFamily`.
pub(super) fn maybe_start_type_family_where(
    parser: &mut HsParserState<'_>,
    node: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::KwWhere {
        let where_kw = parser.bump();
        arena::expand_end(parser.draft, node, where_kw.end)?;
        let opened = parser.open_layout(HsLayoutKind::DeclBlock);
        if opened == LexFlag::Yes {
            let block_start = parser.cur().start;
            let eqs = parser.alloc(
                NodeKind::Equations,
                Field::ClosedFamily,
                block_start,
                block_start,
            )?;
            parser.attach(node, eqs, Field::ClosedFamily)?;
            parser.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
            return Ok(());
        }
    }
    let end = parser.prev_end();
    arena::expand_end(parser.draft, node, end)
}

/// Check if `where` follows a type family's `:: Kind` signature before layout boundary.
fn has_where_in_type_family_head(parser: &HsParserState<'_>) -> LexFlag {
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
            LexKind::LParen | LexKind::LBracket | LexKind::LBrace
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == LexKind::KwWhere {
            return LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::Semicolon | LexKind::RBrace | LexKind::Eof
        ) {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    LexFlag::No
}
