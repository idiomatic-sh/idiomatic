//! Atomic Haskell types: identifiers, literals, parens, tuples, unboxed sums, lists, strict/lazy/promoted modifiers, and TH type splices.

use crate::arena;
use crate::constants::HS_SYM_STAR;
use crate::fields::Field;
use crate::frames::{HsExprFrame, HsParenContext, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::NodeKind;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Parse one atomic Haskell type.
pub(crate) fn start_type_atom(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == LexKind::Pragma {
        parser.advance();
    }
    let tok = parser.cur();

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::None)?;
        parser.result = HsOptionalIdx::At(qual);
        return Ok(());
    }

    if let HsOptionalIdx::At(leaf) = try_parse_leaf_type_atom(parser, tok.kind)? {
        parser.result = HsOptionalIdx::At(leaf);
        return Ok(());
    }

    if tok.kind == LexKind::Bang {
        let bang = parser.bump();
        parser.push_type(HsTypeFrame::FinishFieldModType {
            kind: NodeKind::StrictField,
            prefix_start: bang.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == LexKind::Tilde {
        let tilde = parser.bump();
        parser.push_type(HsTypeFrame::FinishFieldModType {
            kind: NodeKind::LazyField,
            prefix_start: tilde.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == LexKind::Tick {
        let tick = parser.bump();
        parser.push_type(HsTypeFrame::FinishPromotedType {
            tick_start: tick.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == LexKind::LBracket {
        return start_list_type(parser);
    }
    if matches!(tok.kind, LexKind::LParen | LexKind::LUnboxed) {
        return start_paren_type(parser);
    }
    if tok.kind == LexKind::Dollar {
        return parse_splice_type(parser);
    }
    Err(parser.error_here())
}

/// Synchronously parse a leaf type atom (variable, constructor, wildcard, star, literal, quasiquote, quote).
pub(super) fn try_parse_leaf_type_atom(
    parser: &mut HsParserState<'_>,
    kind: LexKind,
) -> Result<HsOptionalIdx, ParseError> {
    if kind == LexKind::VarId {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Variable,
            Field::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == LexKind::ConId {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Constructor,
            Field::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == LexKind::Underscore {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Wildcard,
            Field::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == LexKind::StarUnicode
        || (kind == LexKind::VarSym && parser.tok_text(parser.cur())?.0 == HS_SYM_STAR)
    {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Star,
            Field::None,
            tok.start,
            tok.end,
        )?));
    }
    if matches!(
        kind,
        LexKind::IntLit | LexKind::FloatLit | LexKind::CharLit | LexKind::StringLit
    ) {
        return Ok(HsOptionalIdx::At(state_atoms::parse_literal(
            parser,
            Field::None,
        )?));
    }
    if kind == LexKind::Quasiquote {
        return Ok(HsOptionalIdx::At(state_atoms::parse_quasiquote(
            parser,
            Field::None,
        )?));
    }
    if matches!(kind, LexKind::ThQuote | LexKind::ThTypedQuote) {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            NodeKind::Quote,
            Field::None,
            tok.start,
            tok.end,
        )?));
    }
    Ok(HsOptionalIdx::Absent)
}

/// Parse `[T]`, `[]`, or promoted type-level list `'[T1, T2]`.
pub(super) fn start_list_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    if parser.cur().kind == LexKind::RBracket {
        let close = parser.bump();
        let node = parser.alloc(NodeKind::PrefixList, Field::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    parser.push_type(HsTypeFrame::FinishListType {
        lbrack_start: open.start,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Parse type-level Template Haskell splice `$t` or `$(expr)` iteratively (`NP-05`).
pub(super) fn parse_splice_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let dollar = parser.bump();
    if parser.cur().kind == LexKind::LParen {
        parser.advance();
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, dollar.end)?;
        parser.push_expr(HsExprFrame::FinishParenSplice { splice });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, Field::Expression)?;
        let span = arena::draft_span(parser.draft, qual)?;
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, span.end)?;
        parser.attach(splice, qual, Field::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    if parser.cur().kind == LexKind::VarId {
        let var_tok = parser.bump();
        let var = parser.alloc(
            NodeKind::Variable,
            Field::Expression,
            var_tok.start,
            var_tok.end,
        )?;
        let splice = parser.alloc(NodeKind::Splice, Field::None, dollar.start, var_tok.end)?;
        parser.attach(splice, var, Field::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Handle `(...)` and `(# ... #)` in type position (`()`, `(,)`, `(->)`, `((+))`, `(a)`, `(a, b)`, `(# a | b #)`).
pub(super) fn start_paren_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    let form = if open.kind == LexKind::LUnboxed {
        HsTupleForm::Unboxed
    } else {
        HsTupleForm::Boxed
    };
    let close_kind = match form {
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };

    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let kind = match form {
            HsTupleForm::Unboxed => NodeKind::UnboxedUnit,
            HsTupleForm::Boxed => NodeKind::Unit,
        };
        let node = parser.alloc(kind, Field::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if parser.cur().kind == LexKind::Comma {
        while parser.cur().kind == LexKind::Comma {
            parser.advance();
        }
        let close = parser.expect(close_kind)?;
        let kind = match form {
            HsTupleForm::Unboxed => NodeKind::PrefixUnboxedTuple,
            HsTupleForm::Boxed => NodeKind::PrefixTuple,
        };
        let node = parser.alloc(kind, Field::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if matches!(
        parser.cur().kind,
        LexKind::Arrow
            | LexKind::FatArrow
            | LexKind::VarSym
            | LexKind::ConSym
            | LexKind::Tilde
            | LexKind::Minus
            | LexKind::Dot
            | LexKind::Dollar
            | LexKind::Bang
    ) && parser.peek(HsTokPos(1_usize)).kind == close_kind
    {
        let op_tok = parser.bump();
        let close = parser.bump();
        let pid = parser.alloc(NodeKind::PrefixId, Field::None, open.start, close.end)?;
        let op_kind = if op_tok.kind == LexKind::ConSym {
            NodeKind::ConstructorOperator
        } else {
            NodeKind::Operator
        };
        let op_node = parser.alloc(op_kind, Field::None, op_tok.start, op_tok.end)?;
        parser.attach(pid, op_node, Field::None)?;
        parser.result = HsOptionalIdx::At(pid);
        return Ok(());
    }

    parser.push_type(HsTypeFrame::TypeParenAfterFirst {
        lparen_start: open.start,
        form,
    });
    parser.push_type(HsTypeFrame::StartTypeFull);
    Ok(())
}

/// Finish `Parens`, `Tuple`, `UnboxedTuple`, or `UnboxedSum` type after first inner type.
pub(crate) fn type_paren_after_first(
    parser: &mut HsParserState<'_>,
    lparen_start: SourceOffset,
    form: HsTupleForm,
) -> Result<(), ParseError> {
    let first = parser.take_result()?;
    let close_kind = match form {
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let (kind, field) = match form {
            HsTupleForm::Unboxed => (NodeKind::UnboxedTuple, Field::Element),
            HsTupleForm::Boxed => (NodeKind::Parens, Field::Type),
        };
        let node = parser.alloc(kind, Field::None, lparen_start, close.end)?;
        parser.attach(node, first, field)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(parser.cur().kind, LexKind::Comma | LexKind::Pipe) {
        let kind = match form {
            HsTupleForm::Unboxed if parser.cur().kind == LexKind::Pipe => NodeKind::UnboxedSum,
            HsTupleForm::Unboxed => NodeKind::UnboxedTuple,
            HsTupleForm::Boxed => NodeKind::Tuple,
        };
        let tuple = parser.alloc(kind, Field::None, lparen_start, parser.prev_end())?;
        parser.attach(tuple, first, Field::Element)?;
        parser.push_type(HsTypeFrame::TypeTupleLoop { tuple, form });
        return Ok(());
    }
    Err(parser.error_here())
}

/// Loop remaining comma/pipe-separated elements of a tuple/unboxed-sum type.
pub(crate) fn type_tuple_loop(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
    form: HsTupleForm,
) -> Result<(), ParseError> {
    let close_kind = match form {
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        arena::expand_end(parser.draft, tuple, close.end)?;
        parser.result = HsOptionalIdx::At(tuple);
        return Ok(());
    }
    if matches!(parser.cur().kind, LexKind::Comma | LexKind::Pipe) {
        parser.advance();
        if parser.cur().kind == close_kind {
            let close = parser.bump();
            arena::expand_end(parser.draft, tuple, close.end)?;
            parser.result = HsOptionalIdx::At(tuple);
            return Ok(());
        }
        parser.push_type(HsTypeFrame::TypeTupleLoop { tuple, form });
        parser.push_type(HsTypeFrame::TypeTupleAppend { tuple });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Append parsed element to tuple/sum type.
pub(crate) fn type_tuple_append(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
) -> Result<(), ParseError> {
    let elem = parser.take_result()?;
    parser.attach(tuple, elem, Field::Element)
}

/// Finish `[T]` or promoted type-level list `'[T1, T2]`.
pub(crate) fn finish_list_type(
    parser: &mut HsParserState<'_>,
    lbrack_start: SourceOffset,
) -> Result<(), ParseError> {
    let first = parser.take_result()?;
    let list = parser.alloc(NodeKind::List, Field::None, lbrack_start, parser.prev_end())?;
    parser.attach(list, first, Field::Element)?;
    if parser.cur().kind == LexKind::Comma {
        parser.push_type(HsTypeFrame::TypeListLoop { list });
        return Ok(());
    }
    let close = parser.expect(LexKind::RBracket)?;
    arena::expand_span(parser.draft, list, lbrack_start, close.end)?;
    parser.result = HsOptionalIdx::At(list);
    Ok(())
}

/// Loop remaining elements of a promoted type-level list `'[a, b, c]` until `]`.
pub(crate) fn type_list_loop(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::RBracket {
        let close = parser.bump();
        arena::expand_end(parser.draft, list, close.end)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    if parser.cur().kind == LexKind::Comma {
        parser.advance();
        if parser.cur().kind == LexKind::RBracket {
            let close = parser.bump();
            arena::expand_end(parser.draft, list, close.end)?;
            parser.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        parser.push_type(HsTypeFrame::TypeListLoop { list });
        parser.push_type(HsTypeFrame::TypeTupleAppend { tuple: list });
        parser.push_type(HsTypeFrame::StartTypeFull);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Finish `StrictField` (`!T`) or `LazyField` (`~T`).
pub(crate) fn finish_field_mod_type(
    parser: &mut HsParserState<'_>,
    kind: NodeKind,
    prefix_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let span = arena::draft_span(parser.draft, inner)?;
    let node = parser.alloc(kind, Field::None, prefix_start, span.end)?;
    parser.attach(node, inner, Field::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}

/// Finish `Promoted` (`'T`).
pub(crate) fn finish_promoted_type(
    parser: &mut HsParserState<'_>,
    tick_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let span = arena::draft_span(parser.draft, inner)?;
    let node = parser.alloc(NodeKind::Promoted, Field::None, tick_start, span.end)?;
    parser.attach(node, inner, Field::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}
