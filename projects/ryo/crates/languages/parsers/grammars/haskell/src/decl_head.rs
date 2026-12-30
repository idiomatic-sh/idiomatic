//! Shared declaration-head helpers (`forall`, type parameters, and type-family injectivity).

use crate::arena;
use crate::constants::HS_CTX_FORALL;
use crate::decl_frames::HsDeclFrame;
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Parse one optional `forall ... .` quantifier prefix onto `owner`.
pub(crate) fn parse_optional_decl_forall(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind != HaskellLexKind::KwForallUnicode
        && parser.is_contextual(KeywordName(HS_CTX_FORALL))? == HaskellFlag::No
    {
        return Ok(());
    }
    let kw = if parser.cur().kind == HaskellLexKind::KwForallUnicode {
        parser.bump()
    } else {
        parser.bump_as_contextual(HaskellLexKind::KwForall)?
    };
    let fa = parser.alloc(
        HaskellNodeKind::Forall,
        HaskellField::Forall,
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
    while !matches!(parser.cur().kind, HaskellLexKind::Dot | HaskellLexKind::Eof) {
        if parser.at_layout_boundary() == HaskellFlag::Yes {
            break;
        }
        let tok = parser.cur();
        if tok.kind == HaskellLexKind::LParen || tok.kind == HaskellLexKind::LBrace {
            parser.jump_past_delim();
            let kind = if tok.kind == HaskellLexKind::LBrace {
                HaskellNodeKind::Inferred
            } else {
                HaskellNodeKind::TypeBinder
            };
            let binder = parser.alloc(kind, HaskellField::None, tok.start, parser.prev_end())?;
            parser.attach(qvars, binder, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
            continue;
        }
        let id = parser.bump();
        let var = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::None,
            id.start,
            id.end,
        )?;
        parser.attach(qvars, var, HaskellField::None)?;
        has_vars = HaskellFlag::Yes;
    }
    if has_vars == HaskellFlag::Yes {
        parser.attach(fa, qvars, HaskellField::Variables)?;
    }
    let dot = parser.expect(HaskellLexKind::Dot)?;
    arena::expand_end(parser.draft, fa, dot.end)?;
    parser.attach(owner, fa, HaskellField::Forall)
}

/// Parse type parameters on a `data`, `newtype`, `data family`, `type`, or `type family` head.
pub(crate) fn parse_data_head_params(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let mut params_node = HsOptionalIdx::Absent;
    while parser.at_layout_boundary() == HaskellFlag::No {
        let kind = parser.cur().kind;
        if matches!(
            kind,
            HaskellLexKind::Equals
                | HaskellLexKind::DoubleColon
                | HaskellLexKind::KwWhere
                | HaskellLexKind::KwDeriving
                | HaskellLexKind::Semicolon
                | HaskellLexKind::RBrace
                | HaskellLexKind::Eof
        ) {
            break;
        }
        let p_start = parser.cur().start;
        let param = if matches!(
            kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            parser.jump_past_delim();
            let p_kind = if kind == HaskellLexKind::LBrace {
                HaskellNodeKind::Inferred
            } else {
                HaskellNodeKind::TypeBinder
            };
            parser.alloc(p_kind, HaskellField::None, p_start, parser.prev_end())?
        } else if kind == HaskellLexKind::At {
            let at_tok = parser.bump();
            let end = if parser.cur().kind == HaskellLexKind::Eof {
                at_tok.end
            } else {
                parser.bump().end
            };
            parser.alloc(HaskellNodeKind::Invisible, HaskellField::None, p_start, end)?
        } else if kind == HaskellLexKind::ConId
            && parser.count_qual_prefix_at(parser.pos).0 > 0_usize
        {
            state_atoms::parse_qualified_ident(parser, HaskellField::None)?
        } else {
            let tok = parser.bump();
            let node_kind = if tok.kind == HaskellLexKind::ConId {
                HaskellNodeKind::Constructor
            } else if tok.kind == HaskellLexKind::ConSym {
                HaskellNodeKind::ConstructorOperator
            } else if tok.kind == HaskellLexKind::VarSym {
                HaskellNodeKind::Operator
            } else if tok.kind == HaskellLexKind::Underscore {
                HaskellNodeKind::Wildcard
            } else {
                HaskellNodeKind::Variable
            };
            parser.alloc(node_kind, HaskellField::None, tok.start, tok.end)?
        };
        let container = match params_node {
            HsOptionalIdx::At(idx) => idx,
            HsOptionalIdx::Absent => {
                let container = parser.alloc(
                    HaskellNodeKind::TypeParams,
                    HaskellField::None,
                    p_start,
                    p_start,
                )?;
                parser.attach(decl, container, HaskellField::None)?;
                params_node = HsOptionalIdx::At(container);
                container
            }
        };
        parser.attach(container, param, HaskellField::None)?;
    }
    Ok(())
}

/// Parse type family injectivity annotation `| r -> a b` into `HaskellNodeKind::TypeFamilyInjectivity`.
pub(crate) fn parse_type_family_injectivity(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pipe = parser.expect(HaskellLexKind::Pipe)?;
    let inj = parser.alloc(
        HaskellNodeKind::TypeFamilyInjectivity,
        HaskellField::None,
        pipe.start,
        pipe.end,
    )?;
    let res_tok = parser.expect(HaskellLexKind::VarId)?;
    let res_node = parser.alloc(
        HaskellNodeKind::Variable,
        HaskellField::Result,
        res_tok.start,
        res_tok.end,
    )?;
    parser.attach(inj, res_node, HaskellField::Result)?;
    let arrow = parser.expect(HaskellLexKind::Arrow)?;
    arena::expand_end(parser.draft, inj, arrow.end)?;
    while parser.at_layout_boundary() == HaskellFlag::No
        && parser.cur().kind == HaskellLexKind::VarId
    {
        let det_tok = parser.bump();
        let det = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::Determined,
            det_tok.start,
            det_tok.end,
        )?;
        parser.attach(inj, det, HaskellField::Determined)?;
    }
    parser.attach(owner, inj, HaskellField::None)
}

/// Parse `foo :: Type` or `foo, bar :: Type` into `HaskellNodeKind::Signature`.
pub(crate) fn parse_signature_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: HaskellField,
) -> Result<(), ParseError> {
    let start = parser.cur().start;
    let sig = parser.alloc(HaskellNodeKind::Signature, HaskellField::None, start, start)?;
    arena::append_child(parser.draft, parent, sig, child_field)?;

    let first_name = state_atoms::parse_decl_ident_or_op(parser, HaskellField::Name)?;
    if parser.cur().kind == HaskellLexKind::Comma {
        let bl_start = arena::draft_span(parser.draft, first_name)?.start;
        let bl = parser.alloc(
            HaskellNodeKind::BindingList,
            HaskellField::Names,
            bl_start,
            bl_start,
        )?;
        parser.attach(bl, first_name, HaskellField::Name)?;
        while parser.cur().kind == HaskellLexKind::Comma {
            parser.advance();
            let next_name = state_atoms::parse_decl_ident_or_op(parser, HaskellField::Name)?;
            parser.attach(bl, next_name, HaskellField::Name)?;
        }
        parser.attach(sig, bl, HaskellField::Names)?;
    } else {
        parser.attach(sig, first_name, HaskellField::Name)?;
    }

    parser.expect_token(HaskellLexKind::DoubleColon)?;
    parser.push_decl(HsDeclFrame::DeclAfterSigType { sig });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Attach parsed type to `HaskellNodeKind::Signature`.
pub(crate) fn decl_after_sig_type(
    parser: &mut HsParserState<'_>,
    sig: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(sig, ty, HaskellField::Type)
}
