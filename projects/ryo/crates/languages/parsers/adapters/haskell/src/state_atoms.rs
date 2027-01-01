//! Module names, qualified identifiers, infix operators, literals, and quasiquotes on `HsParserState`.

use crate::arena;
use crate::fields::Field;
use crate::lex_tokens::LexKind;
use crate::schema::{HsBytePos, HsDraftNodeId, HsTokPos};
use crate::state::HsParserState;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Parse a module name chain `Foo.Bar.Baz` into `NodeKind::Module` containing `NodeKind::ModuleId` children.
pub(crate) fn parse_module_name(
    parser: &mut HsParserState<'_>,
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let first = parser.expect(LexKind::ConId)?;
    let mod_node = parser.alloc(NodeKind::Module, field, first.start, first.end)?;
    let seg0 = parser.alloc(NodeKind::ModuleId, Field::None, first.start, first.end)?;
    parser.attach(mod_node, seg0, Field::None)?;
    while parser.cur().kind == LexKind::Dot
        && parser.cur().no_space_before() == LexFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::ConId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        parser.advance();
        let seg = parser.bump();
        let seg_node = parser.alloc(NodeKind::ModuleId, Field::None, seg.start, seg.end)?;
        parser.attach(mod_node, seg_node, Field::None)?;
    }
    Ok(mod_node)
}

/// Parse a qualified identifier `M.N.id` into `NodeKind::Qualified` (with `Field::Module` and `Field::Id`),
/// assuming `count_qual_prefix_at(parser.pos) > 0` and the final token is NOT `do`/`mdo`.
pub(crate) fn parse_qualified_ident(
    parser: &mut HsParserState<'_>,
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let start = parser.cur().start;
    let mod_node = parser.alloc(NodeKind::Module, Field::Module, start, start)?;
    loop {
        let seg = parser.expect(LexKind::ConId)?;
        let seg_node = parser.alloc(NodeKind::ModuleId, Field::None, seg.start, seg.end)?;
        parser.attach(mod_node, seg_node, Field::None)?;
        let dot = parser.expect(LexKind::Dot)?;
        let mod_slot = arena::draft_node_mut(parser.draft, mod_node)?;
        mod_slot.set_end(dot.start);
        if parser.cur().kind == LexKind::ConId
            && parser.peek(HsTokPos(1_usize)).kind == LexKind::Dot
            && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
            && parser.peek(HsTokPos(2_usize)).no_space_before() == LexFlag::Yes
            && matches!(
                parser.peek(HsTokPos(2_usize)).kind,
                LexKind::ConId
                    | LexKind::VarId
                    | LexKind::VarSym
                    | LexKind::ConSym
                    | LexKind::Bang
                    | LexKind::Dot
                    | LexKind::Minus
                    | LexKind::Dollar
                    | LexKind::Tilde
            )
        {
            continue;
        }
        break;
    }
    let id_tok = parser.bump();
    let id_kind = if id_tok.kind == LexKind::VarId {
        NodeKind::Variable
    } else if id_tok.kind == LexKind::ConId {
        NodeKind::Constructor
    } else if id_tok.kind == LexKind::ConSym {
        NodeKind::ConstructorOperator
    } else {
        NodeKind::Operator
    };
    let id_node = parser.alloc(id_kind, Field::Id, id_tok.start, id_tok.end)?;
    let qual = parser.alloc(NodeKind::Qualified, field, start, id_tok.end)?;
    parser.attach(qual, mod_node, Field::Module)?;
    parser.attach(qual, id_node, Field::Id)?;
    Ok(qual)
}

/// Check whether `parser.pos` starts an infix operator (`VarSym`, `ConSym`, backtick `` `id` ``,
/// qualified operator `M.+`, or overloaded symbol `-`, `.`, `$`, `!`, `~`).
pub(crate) fn is_infix_op_here(parser: &HsParserState<'_>) -> LexFlag {
    let tok = parser.cur();
    if matches!(
        tok.kind,
        LexKind::VarSym
            | LexKind::ConSym
            | LexKind::Minus
            | LexKind::Dot
            | LexKind::Dollar
            | LexKind::Bang
            | LexKind::Tilde
            | LexKind::Backtick
    ) {
        if tok.kind == LexKind::Dot
            && tok.no_space_before() == LexFlag::Yes
            && parser.peek(HsTokPos(1_usize)).kind == LexKind::VarId
            && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
        {
            return LexFlag::No;
        }
        return LexFlag::Yes;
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
            LexKind::VarSym
                | LexKind::ConSym
                | LexKind::Minus
                | LexKind::Dot
                | LexKind::Dollar
                | LexKind::Bang
                | LexKind::Tilde
        ) {
            return LexFlag::Yes;
        }
    }
    LexFlag::No
}

/// Return the token index immediately AFTER the infix operator starting at `parser.pos`, or `parser.pos` if none.
pub(crate) fn infix_op_end_idx(parser: &HsParserState<'_>) -> HsTokPos {
    let tok = parser.cur();
    if tok.kind == LexKind::Backtick {
        let mut idx = parser.pos.add_one();
        while idx.0 < parser.tokens.len() {
            let kind = parser.tok_at(idx).kind;
            if kind == LexKind::Backtick {
                return idx.add_one();
            }
            if matches!(kind, LexKind::Eof | LexKind::Semicolon) {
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
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.cur();
    if tok.kind == LexKind::Backtick {
        let open = parser.bump();
        let inner = if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
            parse_qualified_ident(parser, Field::None)?
        } else {
            let id = parser.bump();
            let kind = if id.kind == LexKind::ConId {
                NodeKind::Constructor
            } else if id.kind == LexKind::VarId {
                NodeKind::Variable
            } else {
                return Err(parser.error_here());
            };
            parser.alloc(kind, Field::None, id.start, id.end)?
        };
        let close = parser.expect(LexKind::Backtick)?;
        let infix_id = parser.alloc(NodeKind::InfixId, field, open.start, close.end)?;
        parser.attach(infix_id, inner, Field::None)?;
        return Ok(infix_id);
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        return parse_qualified_ident(parser, field);
    }
    let op = parser.bump();
    let kind = if op.kind == LexKind::ConSym {
        NodeKind::ConstructorOperator
    } else {
        NodeKind::Operator
    };
    parser.alloc(kind, field, op.start, op.end)
}

/// Parse a literal token (`IntLit`, `FloatLit`, `CharLit`, `StringLit`) wrapped in `NodeKind::Literal`.
pub(crate) fn parse_literal(
    parser: &mut HsParserState<'_>,
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.bump();
    let inner_kind = if tok.kind == LexKind::IntLit {
        NodeKind::Integer
    } else if tok.kind == LexKind::FloatLit {
        NodeKind::Float
    } else if tok.kind == LexKind::CharLit {
        NodeKind::Char
    } else if tok.kind == LexKind::StringLit {
        NodeKind::String
    } else {
        return Err(parser.error_here());
    };
    let lit = parser.alloc(NodeKind::Literal, field, tok.start, tok.end)?;
    let inner = parser.alloc(inner_kind, Field::None, tok.start, tok.end)?;
    parser.attach(lit, inner, Field::None)?;
    Ok(lit)
}

/// Parse a scanned quasiquote `[quoter|body|]` into `NodeKind::Quasiquote` (`Field::Quoter`, `Field::Body`).
pub(crate) fn parse_quasiquote(
    parser: &mut HsParserState<'_>,
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.bump();
    let text = parser.tok_text(tok)?;
    let qq = parser.alloc(NodeKind::Quasiquote, field, tok.start, tok.end)?;
    if let Some(pipe_off) = text.0.find('|') {
        let tok_start_u32 = u32::from(tok.start);
        let tok_end_u32 = u32::from(tok.end);
        let q_start = tok_start_u32.saturating_add(1_u32);
        let pipe_u32 = u32::from(arena::checked_source_offset(HsBytePos(pipe_off))?);
        let q_end = tok_start_u32.saturating_add(pipe_u32);
        if q_start < q_end {
            let quoter = parser.alloc(
                NodeKind::Quoter,
                Field::Quoter,
                SourceOffset::from(q_start),
                SourceOffset::from(q_end),
            )?;
            parser.attach(qq, quoter, Field::Quoter)?;
        }
        let b_start = q_end.saturating_add(1_u32);
        let b_end = tok_end_u32.saturating_sub(2_u32);
        if b_start <= b_end {
            let body = parser.alloc(
                NodeKind::QuasiquoteBody,
                Field::Body,
                SourceOffset::from(b_start),
                SourceOffset::from(b_end),
            )?;
            parser.attach(qq, body, Field::Body)?;
        }
    }
    Ok(qq)
}

/// Parse a declared identifier (`foo`, `(+)`, or `ConId` for kind sig).
pub(crate) fn parse_decl_ident_or_op(
    parser: &mut HsParserState<'_>,
    field: Field,
) -> Result<HsDraftNodeId, ParseError> {
    let tok = parser.cur();
    if tok.kind == LexKind::LParen {
        let open = parser.bump();
        let op = parse_infix_op(parser, Field::None)?;
        let close = parser.expect(LexKind::RParen)?;
        let pid = parser.alloc(NodeKind::PrefixId, field, open.start, close.end)?;
        parser.attach(pid, op, Field::None)?;
        return Ok(pid);
    }
    let id_tok = parser.bump();
    let kind = if id_tok.kind == LexKind::ConId {
        NodeKind::Constructor
    } else if id_tok.kind == LexKind::ConSym {
        NodeKind::ConstructorOperator
    } else if id_tok.kind == LexKind::VarSym {
        NodeKind::Operator
    } else {
        NodeKind::Variable
    };
    parser.alloc(kind, field, id_tok.start, id_tok.end)
}
