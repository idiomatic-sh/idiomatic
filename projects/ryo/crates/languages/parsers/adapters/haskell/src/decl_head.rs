//! Shared declaration-head helpers (`forall`, type parameters, and type-family injectivity).

use crate::arena;
use crate::constants::HS_CTX_FORALL;
use crate::decl_frames::HsDeclFrame;
use crate::fields::Field;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;

/// Parse one optional `forall ... .` quantifier prefix onto `owner`.
pub(crate) fn parse_optional_decl_forall(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind != LexKind::KwForallUnicode
        && parser.is_contextual(KeywordName(HS_CTX_FORALL))? == LexFlag::No
    {
        return Ok(());
    }
    let kw = if parser.cur().kind == LexKind::KwForallUnicode {
        parser.bump()
    } else {
        parser.bump_as_contextual(LexKind::KwForall)?
    };
    let fa = parser.alloc(NodeKind::Forall, Field::Forall, kw.start, kw.end)?;
    let vars_start = parser.cur().start;
    let qvars = parser.alloc(
        NodeKind::QuantifiedVariables,
        Field::Variables,
        vars_start,
        vars_start,
    )?;
    let mut has_vars = LexFlag::No;
    while !matches!(parser.cur().kind, LexKind::Dot | LexKind::Eof) {
        if parser.at_layout_boundary() == LexFlag::Yes {
            break;
        }
        let tok = parser.cur();
        if tok.kind == LexKind::LParen || tok.kind == LexKind::LBrace {
            parser.jump_past_delim();
            let kind = if tok.kind == LexKind::LBrace {
                NodeKind::Inferred
            } else {
                NodeKind::TypeBinder
            };
            let binder = parser.alloc(kind, Field::None, tok.start, parser.prev_end())?;
            parser.attach(qvars, binder, Field::None)?;
            has_vars = LexFlag::Yes;
            continue;
        }
        let id = parser.bump();
        let var = parser.alloc(NodeKind::Variable, Field::None, id.start, id.end)?;
        parser.attach(qvars, var, Field::None)?;
        has_vars = LexFlag::Yes;
    }
    if has_vars == LexFlag::Yes {
        parser.attach(fa, qvars, Field::Variables)?;
    }
    let dot = parser.expect(LexKind::Dot)?;
    arena::expand_end(parser.draft, fa, dot.end)?;
    parser.attach(owner, fa, Field::Forall)
}

/// Parse type parameters on a `data`, `newtype`, `data family`, `type`, or `type family` head.
pub(crate) fn parse_data_head_params(
    parser: &mut HsParserState<'_>,
    decl: HsDraftNodeId,
) -> Result<(), ParseError> {
    let mut params_node = HsOptionalIdx::Absent;
    while parser.at_layout_boundary() == LexFlag::No {
        let kind = parser.cur().kind;
        if matches!(
            kind,
            LexKind::Equals
                | LexKind::DoubleColon
                | LexKind::KwWhere
                | LexKind::KwDeriving
                | LexKind::Semicolon
                | LexKind::RBrace
                | LexKind::Eof
        ) {
            break;
        }
        let p_start = parser.cur().start;
        let param = if matches!(
            kind,
            LexKind::LParen | LexKind::LBracket | LexKind::LBrace | LexKind::LUnboxed
        ) {
            parser.jump_past_delim();
            let p_kind = if kind == LexKind::LBrace {
                NodeKind::Inferred
            } else {
                NodeKind::TypeBinder
            };
            parser.alloc(p_kind, Field::None, p_start, parser.prev_end())?
        } else if kind == LexKind::At {
            let at_tok = parser.bump();
            let end = if parser.cur().kind == LexKind::Eof {
                at_tok.end
            } else {
                parser.bump().end
            };
            parser.alloc(NodeKind::Invisible, Field::None, p_start, end)?
        } else if kind == LexKind::ConId && parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
            state_atoms::parse_qualified_ident(parser, Field::None)?
        } else {
            let tok = parser.bump();
            let node_kind = if tok.kind == LexKind::ConId {
                NodeKind::Constructor
            } else if tok.kind == LexKind::ConSym {
                NodeKind::ConstructorOperator
            } else if tok.kind == LexKind::VarSym {
                NodeKind::Operator
            } else if tok.kind == LexKind::Underscore {
                NodeKind::Wildcard
            } else {
                NodeKind::Variable
            };
            parser.alloc(node_kind, Field::None, tok.start, tok.end)?
        };
        let container = match params_node {
            HsOptionalIdx::At(idx) => idx,
            HsOptionalIdx::Absent => {
                let container =
                    parser.alloc(NodeKind::TypeParams, Field::None, p_start, p_start)?;
                parser.attach(decl, container, Field::None)?;
                params_node = HsOptionalIdx::At(container);
                container
            }
        };
        parser.attach(container, param, Field::None)?;
    }
    Ok(())
}

/// Parse type family injectivity annotation `| r -> a b` into `NodeKind::TypeFamilyInjectivity`.
pub(crate) fn parse_type_family_injectivity(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pipe = parser.expect(LexKind::Pipe)?;
    let inj = parser.alloc(
        NodeKind::TypeFamilyInjectivity,
        Field::None,
        pipe.start,
        pipe.end,
    )?;
    let res_tok = parser.expect(LexKind::VarId)?;
    let res_node = parser.alloc(
        NodeKind::Variable,
        Field::Result,
        res_tok.start,
        res_tok.end,
    )?;
    parser.attach(inj, res_node, Field::Result)?;
    let arrow = parser.expect(LexKind::Arrow)?;
    arena::expand_end(parser.draft, inj, arrow.end)?;
    while parser.at_layout_boundary() == LexFlag::No && parser.cur().kind == LexKind::VarId {
        let det_tok = parser.bump();
        let det = parser.alloc(
            NodeKind::Variable,
            Field::Determined,
            det_tok.start,
            det_tok.end,
        )?;
        parser.attach(inj, det, Field::Determined)?;
    }
    parser.attach(owner, inj, Field::None)
}

/// Parse `foo :: Type` or `foo, bar :: Type` into `NodeKind::Signature`.
pub(crate) fn parse_signature_decl(
    parser: &mut HsParserState<'_>,
    parent: HsDraftNodeId,
    child_field: Field,
) -> Result<(), ParseError> {
    let start = parser.cur().start;
    let sig = parser.alloc(NodeKind::Signature, Field::None, start, start)?;
    arena::append_child(parser.draft, parent, sig, child_field)?;

    let first_name = state_atoms::parse_decl_ident_or_op(parser, Field::Name)?;
    if parser.cur().kind == LexKind::Comma {
        let bl_start = arena::draft_span(parser.draft, first_name)?.start;
        let bl = parser.alloc(NodeKind::BindingList, Field::Names, bl_start, bl_start)?;
        parser.attach(bl, first_name, Field::Name)?;
        while parser.cur().kind == LexKind::Comma {
            parser.advance();
            let next_name = state_atoms::parse_decl_ident_or_op(parser, Field::Name)?;
            parser.attach(bl, next_name, Field::Name)?;
        }
        parser.attach(sig, bl, Field::Names)?;
    } else {
        parser.attach(sig, first_name, Field::Name)?;
    }

    parser.expect_token(LexKind::DoubleColon)?;
    parser.push_decl(HsDeclFrame::DeclAfterSigType { sig });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Attach parsed type to `NodeKind::Signature`.
pub(crate) fn decl_after_sig_type(
    parser: &mut HsParserState<'_>,
    sig: HsDraftNodeId,
) -> Result<(), ParseError> {
    let ty = parser.take_result()?;
    parser.attach(sig, ty, Field::Type)
}
