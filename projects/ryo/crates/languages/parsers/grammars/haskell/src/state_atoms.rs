//! Module names, qualified identifiers, infix operators, literals, and quasiquotes on `HsParserState`.

use crate::arena;
use crate::fields::HaskellField;
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsBytePos, HsDraftNodeId, HsTokPos};
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Parse a module name chain `Foo.Bar.Baz` into `HaskellNodeKind::Module` containing `HaskellNodeKind::ModuleId` children.
pub(crate) fn parse_module_name(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let first = parser.expect(HaskellLexKind::ConId)?;
    let mod_node = parser.alloc(HaskellNodeKind::Module, field, first.start, first.end)?;
    let seg0 = parser.alloc(
        HaskellNodeKind::ModuleId,
        HaskellField::None,
        first.start,
        first.end,
    )?;
    parser.attach(mod_node, seg0, HaskellField::None)?;
    while parser.cur().kind == HaskellLexKind::Dot
        && parser.cur().no_space_before() == HaskellFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::ConId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
    {
        parser.advance();
        let seg = parser.bump();
        let seg_node = parser.alloc(
            HaskellNodeKind::ModuleId,
            HaskellField::None,
            seg.start,
            seg.end,
        )?;
        parser.attach(mod_node, seg_node, HaskellField::None)?;
    }
    Ok(mod_node)
}

/// Parse a qualified identifier `M.N.id` into `HaskellNodeKind::Qualified` (with `HaskellField::Module` and `HaskellField::Id`),
/// assuming `count_qual_prefix_at(parser.pos) > 0` and the final token is NOT `do`/`mdo`.
pub(crate) fn parse_qualified_ident(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let start = parser.cur().start;
    let mod_node = parser.alloc(HaskellNodeKind::Module, HaskellField::Module, start, start)?;
    loop {
        let seg = parser.expect(HaskellLexKind::ConId)?;
        let seg_node = parser.alloc(
            HaskellNodeKind::ModuleId,
            HaskellField::None,
            seg.start,
            seg.end,
        )?;
        parser.attach(mod_node, seg_node, HaskellField::None)?;
        let dot = parser.expect(HaskellLexKind::Dot)?;
        let mod_slot = arena::draft_node_mut(parser.draft, mod_node)?;
        mod_slot.set_end(dot.start);
        if parser.cur().kind == HaskellLexKind::ConId
            && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::Dot
            && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
            && parser.peek(HsTokPos(2_usize)).no_space_before() == HaskellFlag::Yes
            && matches!(
                parser.peek(HsTokPos(2_usize)).kind,
                HaskellLexKind::ConId
                    | HaskellLexKind::VarId
                    | HaskellLexKind::VarSym
                    | HaskellLexKind::ConSym
                    | HaskellLexKind::Bang
                    | HaskellLexKind::Dot
                    | HaskellLexKind::Minus
                    | HaskellLexKind::Dollar
                    | HaskellLexKind::Tilde
            )
        {
            continue;
        }
        break;
    }
    let id_tok = parser.bump();
    let id_kind = if id_tok.kind == HaskellLexKind::VarId {
        HaskellNodeKind::Variable
    } else if id_tok.kind == HaskellLexKind::ConId {
        HaskellNodeKind::Constructor
    } else if id_tok.kind == HaskellLexKind::ConSym {
        HaskellNodeKind::ConstructorOperator
    } else {
        HaskellNodeKind::Operator
    };
    let id_node = parser.alloc(id_kind, HaskellField::Id, id_tok.start, id_tok.end)?;
    let qual = parser.alloc(HaskellNodeKind::Qualified, field, start, id_tok.end)?;
    parser.attach(qual, mod_node, HaskellField::Module)?;
    parser.attach(qual, id_node, HaskellField::Id)?;
    Ok(qual)
}

/// Check whether `parser.pos` starts an infix operator (`VarSym`, `ConSym`, backtick `` `id` ``,
/// qualified operator `M.+`, or overloaded symbol `-`, `.`, `$`, `!`, `~`).
pub(crate) fn is_infix_op_here(parser: &HsParserState<'_>) -> HaskellFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        HaskellLexKind::VarSym
            | HaskellLexKind::ConSym
            | HaskellLexKind::Minus
            | HaskellLexKind::Dot
            | HaskellLexKind::Dollar
            | HaskellLexKind::Bang
            | HaskellLexKind::Tilde
            | HaskellLexKind::Backtick
    ) {
        if tok.kind == HaskellLexKind::Dot
            && tok.no_space_before() == HaskellFlag::Yes
            && parser.peek(HsTokPos(1_usize)).kind == HaskellLexKind::VarId
            && parser.peek(HsTokPos(1_usize)).no_space_before() == HaskellFlag::Yes
        {
            return HaskellFlag::No;
        }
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
            HaskellLexKind::VarSym
                | HaskellLexKind::ConSym
                | HaskellLexKind::Minus
                | HaskellLexKind::Dot
                | HaskellLexKind::Dollar
                | HaskellLexKind::Bang
                | HaskellLexKind::Tilde
        ) {
            return HaskellFlag::Yes;
        }
    }
    HaskellFlag::No
}

/// Return the token index immediately AFTER the infix operator starting at `parser.pos`, or `parser.pos` if none.
pub(crate) fn infix_op_end_idx(parser: &HsParserState<'_>) -> HsTokPos {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::Backtick {
        let mut idx = parser.pos.add_one();
        while idx.0 < parser.tokens.len() {
            let kind = parser.tok_at(idx).kind;
            if kind == HaskellLexKind::Backtick {
                return idx.add_one();
            }
            if matches!(kind, HaskellLexKind::Eof | HaskellLexKind::Semicolon) {
                return parser.pos;
            }
            idx = idx.add_one();
        }
        return parser.pos;
    }
    let qual_segs = parser.count_qual_prefix_at(parser.pos);
    if qual_segs.0 > 0_usize {
        return parser
            .pos
            .add(HsTokPos(qual_segs.0.saturating_mul(2_usize)))
            .add_one();
    }
    parser.pos.add_one()
}

/// Parse an infix operator (`+`, `:`, `` `f` ``, `M.+`) into a draft node (`Operator`, `ConstructorOperator`, `InfixId`, or `Qualified`).
pub(crate) fn parse_infix_op(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::Backtick {
        let open = parser.bump();
        let inner = if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
            parse_qualified_ident(parser, HaskellField::None)?
        } else {
            let id = parser.bump();
            let kind = if id.kind == HaskellLexKind::ConId {
                HaskellNodeKind::Constructor
            } else if id.kind == HaskellLexKind::VarId {
                HaskellNodeKind::Variable
            } else {
                return Err(parser.error_here());
            };
            parser.alloc(kind, HaskellField::None, id.start, id.end)?
        };
        let close = parser.expect(HaskellLexKind::Backtick)?;
        let infix_id = parser.alloc(HaskellNodeKind::InfixId, field, open.start, close.end)?;
        parser.attach(infix_id, inner, HaskellField::None)?;
        return Ok(infix_id);
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        return parse_qualified_ident(parser, field);
    }
    let op = parser.bump();
    let kind = if op.kind == HaskellLexKind::ConSym {
        HaskellNodeKind::ConstructorOperator
    } else {
        HaskellNodeKind::Operator
    };
    parser.alloc(kind, field, op.start, op.end)
}

/// Parse a literal token (`IntLit`, `FloatLit`, `CharLit`, `StringLit`) wrapped in `HaskellNodeKind::Literal`.
pub(crate) fn parse_literal(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.bump();
    let inner_kind = if tok.kind == HaskellLexKind::IntLit {
        HaskellNodeKind::Integer
    } else if tok.kind == HaskellLexKind::FloatLit {
        HaskellNodeKind::Float
    } else if tok.kind == HaskellLexKind::CharLit {
        HaskellNodeKind::Char
    } else if tok.kind == HaskellLexKind::StringLit {
        HaskellNodeKind::String
    } else {
        return Err(parser.error_here());
    };
    let lit = parser.alloc(HaskellNodeKind::Literal, field, tok.start, tok.end)?;
    let inner = parser.alloc(inner_kind, HaskellField::None, tok.start, tok.end)?;
    parser.attach(lit, inner, HaskellField::None)?;
    Ok(lit)
}

/// Parse a scanned quasiquote `[quoter|body|]` into `HaskellNodeKind::Quasiquote` (`HaskellField::Quoter`, `HaskellField::Body`).
pub(crate) fn parse_quasiquote(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.bump();
    let text = parser.tok_text(tok)?;
    let qq = parser.alloc(HaskellNodeKind::Quasiquote, field, tok.start, tok.end)?;
    if let Some(pipe_off) = text.0.find('|') {
        let tok_start_u32 = u32::from(tok.start);
        let tok_end_u32 = u32::from(tok.end);
        let q_start = tok_start_u32.saturating_add(1_u32);
        let pipe_u32 = u32::from(arena::checked_source_offset(HsBytePos(pipe_off))?);
        let q_end = tok_start_u32.saturating_add(pipe_u32);
        if q_start < q_end {
            let quoter = parser.alloc(
                HaskellNodeKind::Quoter,
                HaskellField::Quoter,
                SourceOffset::from(q_start),
                SourceOffset::from(q_end),
            )?;
            parser.attach(qq, quoter, HaskellField::Quoter)?;
        }
        let b_start = q_end.saturating_add(1_u32);
        let b_end = tok_end_u32.saturating_sub(2_u32);
        if b_start <= b_end {
            let body = parser.alloc(
                HaskellNodeKind::QuasiquoteBody,
                HaskellField::Body,
                SourceOffset::from(b_start),
                SourceOffset::from(b_end),
            )?;
            parser.attach(qq, body, HaskellField::Body)?;
        }
    }
    Ok(qq)
}

/// Parse a declared identifier (`foo`, `(+)`, or `ConId` for kind sig).
pub(crate) fn parse_decl_ident_or_op(
    parser: &mut HsParserState<'_>,
    field: HaskellField,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::LParen {
        let open = parser.bump();
        let op = parse_infix_op(parser, HaskellField::None)?;
        let close = parser.expect(HaskellLexKind::RParen)?;
        let pid = parser.alloc(HaskellNodeKind::PrefixId, field, open.start, close.end)?;
        parser.attach(pid, op, HaskellField::None)?;
        return Ok(pid);
    }
    let id_tok = parser.bump();
    let kind = if id_tok.kind == HaskellLexKind::ConId {
        HaskellNodeKind::Constructor
    } else if id_tok.kind == HaskellLexKind::ConSym {
        HaskellNodeKind::ConstructorOperator
    } else if id_tok.kind == HaskellLexKind::VarSym {
        HaskellNodeKind::Operator
    } else {
        HaskellNodeKind::Variable
    };
    parser.alloc(kind, field, id_tok.start, id_tok.end)
}
