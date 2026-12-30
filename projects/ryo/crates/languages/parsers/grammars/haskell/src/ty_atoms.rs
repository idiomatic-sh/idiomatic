//! Atomic Haskell types: identifiers, literals, parens, tuples, unboxed sums, lists, strict/lazy/promoted modifiers, and TH type splices.

use crate::arena;
use crate::constants::HS_SYM_STAR;
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::HaskellNodeKind;
use ryo_parser::{ParseError, SourceOffset};

/// Parse one atomic Haskell type.
pub(crate) fn start_type_atom(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    while parser.cur().kind == HaskellLexKind::Pragma {
        parser.advance();
    }
    let tok = parser.cur();

    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::None)?;
        parser.result = HsOptionalIdx::At(qual);
        return Ok(());
    }

    if let HsOptionalIdx::At(leaf) = try_parse_leaf_type_atom(parser, tok.kind)? {
        parser.result = HsOptionalIdx::At(leaf);
        return Ok(());
    }

    if tok.kind == HaskellLexKind::Bang {
        let bang = parser.bump();
        parser.push_type(HsTypeFrame::FinishFieldModType {
            kind: HaskellNodeKind::StrictField,
            prefix_start: bang.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::Tilde {
        let tilde = parser.bump();
        parser.push_type(HsTypeFrame::FinishFieldModType {
            kind: HaskellNodeKind::LazyField,
            prefix_start: tilde.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::Tick {
        let tick = parser.bump();
        parser.push_type(HsTypeFrame::FinishPromotedType {
            tick_start: tick.start,
        });
        parser.push_type(HsTypeFrame::StartTypeAtom);
        return Ok(());
    }
    if tok.kind == HaskellLexKind::LBracket {
        return start_list_type(parser);
    }
    if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
        return start_paren_type(parser);
    }
    if tok.kind == HaskellLexKind::Dollar {
        return parse_splice_type(parser);
    }
    Err(parser.error_here())
}

/// Synchronously parse a leaf type atom (variable, constructor, wildcard, star, literal, quasiquote, quote).
pub(super) fn try_parse_leaf_type_atom(
    parser: &mut HsParserState<'_>,
    kind: HaskellLexKind,
) -> Result<HsOptionalIdx, ParseError> {
    if kind == HaskellLexKind::VarId {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == HaskellLexKind::ConId {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == HaskellLexKind::Underscore {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Wildcard,
            HaskellField::None,
            tok.start,
            tok.end,
        )?));
    }
    if kind == HaskellLexKind::StarUnicode
        || (kind == HaskellLexKind::VarSym && parser.tok_text(parser.cur())?.0 == HS_SYM_STAR)
    {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Star,
            HaskellField::None,
            tok.start,
            tok.end,
        )?));
    }
    if matches!(
        kind,
        HaskellLexKind::IntLit
            | HaskellLexKind::FloatLit
            | HaskellLexKind::CharLit
            | HaskellLexKind::StringLit
    ) {
        return Ok(HsOptionalIdx::At(state_atoms::parse_literal(
            parser,
            HaskellField::None,
        )?));
    }
    if kind == HaskellLexKind::Quasiquote {
        return Ok(HsOptionalIdx::At(state_atoms::parse_quasiquote(
            parser,
            HaskellField::None,
        )?));
    }
    if matches!(kind, HaskellLexKind::ThQuote | HaskellLexKind::ThTypedQuote) {
        let tok = parser.bump();
        return Ok(HsOptionalIdx::At(parser.alloc(
            HaskellNodeKind::Quote,
            HaskellField::None,
            tok.start,
            tok.end,
        )?));
    }
    Ok(HsOptionalIdx::Absent)
}

/// Parse `[T]`, `[]`, or promoted type-level list `'[T1, T2]`.
pub(super) fn start_list_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    if parser.cur().kind == HaskellLexKind::RBracket {
        let close = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::PrefixList,
            HaskellField::None,
            open.start,
            close.end,
        )?;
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
    if parser.cur().kind == HaskellLexKind::LParen {
        parser.advance();
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            dollar.end,
        )?;
        parser.push_expr(HsExprFrame::FinishParenSplice { splice });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let qual = state_atoms::parse_qualified_ident(parser, HaskellField::Expression)?;
        let span = arena::draft_span(parser.draft, qual)?;
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            span.end,
        )?;
        parser.attach(splice, qual, HaskellField::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::VarId {
        let var_tok = parser.bump();
        let var = parser.alloc(
            HaskellNodeKind::Variable,
            HaskellField::Expression,
            var_tok.start,
            var_tok.end,
        )?;
        let splice = parser.alloc(
            HaskellNodeKind::Splice,
            HaskellField::None,
            dollar.start,
            var_tok.end,
        )?;
        parser.attach(splice, var, HaskellField::Expression)?;
        parser.result = HsOptionalIdx::At(splice);
        return Ok(());
    }
    Err(parser.error_here())
}

/// Handle `(...)` and `(# ... #)` in type position (`()`, `(,)`, `(->)`, `((+))`, `(a)`, `(a, b)`, `(# a | b #)`).
pub(super) fn start_paren_type(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    let form = if open.kind == HaskellLexKind::LUnboxed {
        HsTupleForm::Unboxed
    } else {
        HsTupleForm::Boxed
    };
    let close_kind = match form {
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };

    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let kind = match form {
            HsTupleForm::Unboxed => HaskellNodeKind::UnboxedUnit,
            HsTupleForm::Boxed => HaskellNodeKind::Unit,
        };
        let node = parser.alloc(kind, HaskellField::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if parser.cur().kind == HaskellLexKind::Comma {
        while parser.cur().kind == HaskellLexKind::Comma {
            parser.advance();
        }
        let close = parser.expect(close_kind)?;
        let kind = match form {
            HsTupleForm::Unboxed => HaskellNodeKind::PrefixUnboxedTuple,
            HsTupleForm::Boxed => HaskellNodeKind::PrefixTuple,
        };
        let node = parser.alloc(kind, HaskellField::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if matches!(
        parser.cur().kind,
        HaskellLexKind::Arrow
            | HaskellLexKind::FatArrow
            | HaskellLexKind::VarSym
            | HaskellLexKind::ConSym
            | HaskellLexKind::Tilde
            | HaskellLexKind::Minus
            | HaskellLexKind::Dot
            | HaskellLexKind::Dollar
            | HaskellLexKind::Bang
    ) && parser.peek(HsTokPos(1_usize)).kind == close_kind
    {
        let op_tok = parser.bump();
        let close = parser.bump();
        let pid = parser.alloc(
            HaskellNodeKind::PrefixId,
            HaskellField::None,
            open.start,
            close.end,
        )?;
        let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else {
            HaskellNodeKind::Operator
        };
        let op_node = parser.alloc(op_kind, HaskellField::None, op_tok.start, op_tok.end)?;
        parser.attach(pid, op_node, HaskellField::None)?;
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
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        let (kind, field) = match form {
            HsTupleForm::Unboxed => (HaskellNodeKind::UnboxedTuple, HaskellField::Element),
            HsTupleForm::Boxed => (HaskellNodeKind::Parens, HaskellField::Type),
        };
        let node = parser.alloc(kind, HaskellField::None, lparen_start, close.end)?;
        parser.attach(node, first, field)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Comma | HaskellLexKind::Pipe
    ) {
        let kind = match form {
            HsTupleForm::Unboxed if parser.cur().kind == HaskellLexKind::Pipe => {
                HaskellNodeKind::UnboxedSum
            }
            HsTupleForm::Unboxed => HaskellNodeKind::UnboxedTuple,
            HsTupleForm::Boxed => HaskellNodeKind::Tuple,
        };
        let tuple = parser.alloc(kind, HaskellField::None, lparen_start, parser.prev_end())?;
        parser.attach(tuple, first, HaskellField::Element)?;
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
        HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
        HsTupleForm::Boxed => HaskellLexKind::RParen,
    };
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        arena::expand_end(parser.draft, tuple, close.end)?;
        parser.result = HsOptionalIdx::At(tuple);
        return Ok(());
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Comma | HaskellLexKind::Pipe
    ) {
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
    parser.attach(tuple, elem, HaskellField::Element)
}

/// Finish `[T]` or promoted type-level list `'[T1, T2]`.
pub(crate) fn finish_list_type(
    parser: &mut HsParserState<'_>,
    lbrack_start: SourceOffset,
) -> Result<(), ParseError> {
    let first = parser.take_result()?;
    let list = parser.alloc(
        HaskellNodeKind::List,
        HaskellField::None,
        lbrack_start,
        parser.prev_end(),
    )?;
    parser.attach(list, first, HaskellField::Element)?;
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.push_type(HsTypeFrame::TypeListLoop { list });
        return Ok(());
    }
    let close = parser.expect(HaskellLexKind::RBracket)?;
    arena::expand_span(parser.draft, list, lbrack_start, close.end)?;
    parser.result = HsOptionalIdx::At(list);
    Ok(())
}

/// Loop remaining elements of a promoted type-level list `'[a, b, c]` until `]`.
pub(crate) fn type_list_loop(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::RBracket {
        let close = parser.bump();
        arena::expand_end(parser.draft, list, close.end)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
        if parser.cur().kind == HaskellLexKind::RBracket {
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
    kind: HaskellNodeKind,
    prefix_start: SourceOffset,
) -> Result<(), ParseError> {
    let inner = parser.take_result()?;
    let span = arena::draft_span(parser.draft, inner)?;
    let node = parser.alloc(kind, HaskellField::None, prefix_start, span.end)?;
    parser.attach(node, inner, HaskellField::Type)?;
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
    let node = parser.alloc(
        HaskellNodeKind::Promoted,
        HaskellField::None,
        tick_start,
        span.end,
    )?;
    parser.attach(node, inner, HaskellField::Type)?;
    parser.result = HsOptionalIdx::At(node);
    Ok(())
}
