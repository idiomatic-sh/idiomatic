//! Delimited expression parsers: records `{ ... }`, parens/tuples/sections `(...)`, unboxed `(# ... #)`, and lists/sequences/comprehensions `[...]`.

use crate::arena;
use crate::fields::Field;
use crate::frames::{HsExprBlockFrame, HsExprFrame, HsParenContext, HsTupleForm};
use crate::lex_tokens::LexKind;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{LexFlag, NodeKind};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::SourceOffset;

/// Loop record field assignments `f = e`, `NamedFieldPuns` `f`, and `RecordWildCards` `..` inside `{ ... }`.
pub(crate) fn record_fields_loop(
    parser: &mut HsParserState<'_>,
    rec: HsDraftNodeId,
    lbrace_start: SourceOffset,
) -> Result<(), ParseError> {
    if parser.cur().kind == LexKind::Comma {
        parser.advance();
    }
    if parser.cur().kind == LexKind::RBrace {
        let close = parser.bump();
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    if parser.cur().kind == LexKind::DotDot {
        let dd = parser.bump();
        let all = parser.alloc(NodeKind::AllNames, Field::None, dd.start, dd.end)?;
        parser.attach(rec, all, Field::None)?;
        if parser.cur().kind == LexKind::Comma {
            parser.advance();
        }
        let close = parser.expect(LexKind::RBrace)?;
        arena::expand_end(parser.draft, rec, close.end)?;
        parser.result = HsOptionalIdx::At(rec);
        return Ok(());
    }
    let field_start = parser.cur().start;
    let name_node = if parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        state_atoms::parse_qualified_ident(parser, Field::None)?
    } else {
        let id_tok = parser.expect(LexKind::VarId)?;
        parser.alloc(NodeKind::Variable, Field::None, id_tok.start, id_tok.end)?
    };
    let mut field_end = arena::draft_span(parser.draft, name_node)?.end;
    while parser.cur().kind == LexKind::Dot
        && parser.cur().no_space_before() == LexFlag::Yes
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
    {
        parser.advance();
        let sub = parser.bump();
        field_end = sub.end;
    }
    let update = parser.alloc(
        NodeKind::FieldUpdate,
        Field::RecordSlot,
        field_start,
        field_end,
    )?;
    parser.attach(update, name_node, Field::None)?;
    parser.attach(rec, update, Field::RecordSlot)?;
    if parser.cur().kind == LexKind::Equals {
        parser.advance();
        parser.push_expr(HsExprFrame::RecordFieldsLoop { rec, lbrace_start });
        parser.push_expr(HsExprFrame::RecordFieldAfterExpr { update });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    parser.push_expr(HsExprFrame::RecordFieldsLoop { rec, lbrace_start });
    Ok(())
}

/// Attach expression RHS to `NodeKind::FieldUpdate`.
pub(crate) fn record_field_after_expr(
    parser: &mut HsParserState<'_>,
    update: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(update, expr, Field::Expression)
}

/// Start `(...)` or `(# ... #)` expression: unit, prefix-id, projection selector, right section, tuple section, parens, tuple, or left section.
pub(crate) fn start_paren_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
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
        return start_comma_paren_expr(parser, open.start, open.end, form, close_kind);
    }

    if form == HsTupleForm::Unboxed && parser.cur().kind == LexKind::Pipe {
        return start_unboxed_sum_expr(parser, open.start, open.end);
    }

    if form == HsTupleForm::Boxed
        && parser.cur().kind == LexKind::Dot
        && parser.peek(HsTokPos(1_usize)).kind == LexKind::VarId
        && parser.peek(HsTokPos(1_usize)).no_space_before() == LexFlag::Yes
        && try_parse_projection_selector(parser, open.start, open.end)? == LexFlag::Yes
    {
        return Ok(());
    }

    if form == HsTupleForm::Boxed
        && state_atoms::is_infix_op_here(parser) == LexFlag::Yes
        && try_parse_prefix_or_right_section(parser, open.start)? == LexFlag::Yes
    {
        return Ok(());
    }

    let paren_ctx = match form {
        HsTupleForm::Unboxed => HsParenContext::Plain,
        HsTupleForm::Boxed => HsParenContext::AllowSection,
    };
    parser.push_expr(HsExprFrame::ParenAfterFirst {
        lparen_start: open.start,
        form,
    });
    parser.push_expr(HsExprFrame::StartExpr { paren_ctx });
    Ok(())
}

/// Handle prefix tuple `(,)` or tuple section `(, y)`.
pub(super) fn start_comma_paren_expr(
    parser: &mut HsParserState<'_>,
    open_start: SourceOffset,
    open_end: SourceOffset,
    form: HsTupleForm,
    close_kind: LexKind,
) -> Result<(), ParseError> {
    let mut scan = parser.pos;
    while parser.tok_at(scan).kind == LexKind::Comma {
        scan = scan.add_one();
    }
    if parser.tok_at(scan).kind == close_kind {
        while parser.cur().kind == LexKind::Comma {
            parser.advance();
        }
        let close = parser.bump();
        let kind = match form {
            HsTupleForm::Unboxed => NodeKind::PrefixUnboxedTuple,
            HsTupleForm::Boxed => NodeKind::PrefixTuple,
        };
        let node = parser.alloc(kind, Field::None, open_start, close.end)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }
    let kind = match form {
        HsTupleForm::Unboxed => NodeKind::UnboxedTuple,
        HsTupleForm::Boxed => NodeKind::Tuple,
    };
    let tuple = parser.alloc(kind, Field::None, open_start, open_end)?;
    parser.push_expr(HsExprFrame::TupleLoop { tuple, form });
    Ok(())
}

/// Handle unboxed sum starting with `|`: `(# | e #)`.
pub(super) fn start_unboxed_sum_expr(
    parser: &mut HsParserState<'_>,
    open_start: SourceOffset,
    open_end: SourceOffset,
) -> Result<(), ParseError> {
    let sum = parser.alloc(NodeKind::UnboxedSum, Field::None, open_start, open_end)?;
    while parser.cur().kind == LexKind::Pipe {
        parser.advance();
    }
    if parser.cur().kind == LexKind::RUnboxed {
        let close = parser.bump();
        arena::expand_span(parser.draft, sum, open_start, close.end)?;
        parser.result = HsOptionalIdx::At(sum);
        return Ok(());
    }
    parser.push_expr(HsExprFrame::TupleLoop {
        tuple: sum,
        form: HsTupleForm::Unboxed,
    });
    parser.push_expr(HsExprFrame::TupleAppendElem { tuple: sum });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Try parsing `OverloadedRecordDot` projection selector `(.field)` or `(.a.b)`.
pub(super) fn try_parse_projection_selector(
    parser: &mut HsParserState<'_>,
    open_start: SourceOffset,
    open_end: SourceOffset,
) -> Result<LexFlag, ParseError> {
    let mut scan = parser.pos;
    while parser.tok_at(scan).kind == LexKind::Dot
        && parser.tok_at(scan.add_one()).kind == LexKind::VarId
        && parser.tok_at(scan.add_one()).no_space_before() == LexFlag::Yes
    {
        scan = scan.add_two();
    }
    if parser.tok_at(scan).kind != LexKind::RParen {
        return Ok(LexFlag::No);
    }
    let sel = parser.alloc(
        NodeKind::ProjectionSelector,
        Field::None,
        open_start,
        open_end,
    )?;
    while parser.cur().kind == LexKind::Dot {
        parser.advance();
        let fld = parser.bump();
        let fn_node = parser.alloc(NodeKind::FieldName, Field::RecordSlot, fld.start, fld.end)?;
        parser.attach(sel, fn_node, Field::RecordSlot)?;
    }
    let close = parser.bump();
    arena::expand_span(parser.draft, sel, open_start, close.end)?;
    parser.result = HsOptionalIdx::At(sel);
    Ok(LexFlag::Yes)
}

/// Try parsing prefix operator `(+)` or right section `(+ e)` (excluding unary `(- e)`).
pub(super) fn try_parse_prefix_or_right_section(
    parser: &mut HsParserState<'_>,
    open_start: SourceOffset,
) -> Result<LexFlag, ParseError> {
    let after_op = state_atoms::infix_op_end_idx(parser);
    let next_tok = parser.tok_at(after_op);
    if next_tok.kind == LexKind::RParen {
        let op_node = state_atoms::parse_infix_op(parser, Field::None)?;
        let close = parser.expect(LexKind::RParen)?;
        let pid = parser.alloc(NodeKind::PrefixId, Field::None, open_start, close.end)?;
        parser.attach(pid, op_node, Field::None)?;
        parser.result = HsOptionalIdx::At(pid);
        return Ok(LexFlag::Yes);
    }
    if parser.cur().kind != LexKind::Minus && next_tok.kind != LexKind::Comma {
        let op_node = state_atoms::parse_infix_op(parser, Field::Operator)?;
        parser.push_expr(HsExprFrame::FinishRightSection {
            lparen_start: open_start,
            op_node,
        });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(LexFlag::Yes);
    }
    Ok(LexFlag::No)
}

/// Finish `Parens`, `Tuple`, `UnboxedTuple`, `UnboxedSum`, or `LeftSection` after first expression in `(...)`.
pub(crate) fn paren_after_first(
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
            HsTupleForm::Boxed => (NodeKind::Parens, Field::Expression),
        };
        let node = parser.alloc(kind, Field::None, lparen_start, close.end)?;
        parser.attach(node, first, field)?;
        parser.result = HsOptionalIdx::At(node);
        return Ok(());
    }

    if form == HsTupleForm::Boxed && state_atoms::is_infix_op_here(parser) == LexFlag::Yes {
        let op_node = state_atoms::parse_infix_op(parser, Field::Operator)?;
        let close = parser.expect(LexKind::RParen)?;
        let sec = parser.alloc(NodeKind::LeftSection, Field::None, lparen_start, close.end)?;
        parser.attach(sec, first, Field::LeftOperand)?;
        parser.attach(sec, op_node, Field::Operator)?;
        parser.result = HsOptionalIdx::At(sec);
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
        parser.push_expr(HsExprFrame::TupleLoop { tuple, form });
        return Ok(());
    }

    Err(parser.error_here())
}

/// Loop remaining elements of `Tuple`, tuple section `(x,)`, `UnboxedTuple`, or `UnboxedSum`.
pub(crate) fn tuple_loop(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
    form: HsTupleForm,
) -> Result<(), ParseError> {
    let close_kind = match form {
        HsTupleForm::Unboxed => LexKind::RUnboxed,
        HsTupleForm::Boxed => LexKind::RParen,
    };
    while form == HsTupleForm::Unboxed && parser.cur().kind == LexKind::Pipe {
        parser.advance();
    }
    if parser.cur().kind == close_kind {
        let close = parser.bump();
        arena::expand_end(parser.draft, tuple, close.end)?;
        parser.result = HsOptionalIdx::At(tuple);
        return Ok(());
    }
    if parser.cur().kind == LexKind::Comma {
        parser.advance();
        if parser.cur().kind == close_kind {
            let close = parser.bump();
            arena::expand_end(parser.draft, tuple, close.end)?;
            parser.result = HsOptionalIdx::At(tuple);
            return Ok(());
        }
        if parser.cur().kind == LexKind::Comma {
            parser.push_expr(HsExprFrame::TupleLoop { tuple, form });
            return Ok(());
        }
        parser.push_expr(HsExprFrame::TupleLoop { tuple, form });
        parser.push_expr(HsExprFrame::TupleAppendElem { tuple });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    Err(parser.error_here())
}

/// Append element to tuple expression.
pub(crate) fn tuple_append_elem(
    parser: &mut HsParserState<'_>,
    tuple: HsDraftNodeId,
) -> Result<(), ParseError> {
    let elem = parser.take_result()?;
    parser.attach(tuple, elem, Field::Element)
}

/// Finish `RightSection` `(+ e)`.
pub(crate) fn finish_right_section(
    parser: &mut HsParserState<'_>,
    lparen_start: SourceOffset,
    op_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let rhs = parser.take_result()?;
    let close = parser.expect(LexKind::RParen)?;
    let sec = parser.alloc(NodeKind::RightSection, Field::None, lparen_start, close.end)?;
    parser.attach(sec, op_node, Field::Operator)?;
    parser.attach(sec, rhs, Field::RightOperand)?;
    parser.result = HsOptionalIdx::At(sec);
    Ok(())
}

/// Start `[...]` expression: `[]`, `[e]`, `[e1, e2]`, `[e1..e2]`, `[e1, e2..e3]`, or `[e | quals]`.
pub(crate) fn start_bracket_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let open = parser.bump();
    if parser.cur().kind == LexKind::RBracket {
        let close = parser.bump();
        let list = parser.alloc(NodeKind::List, Field::None, open.start, close.end)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    parser.push_expr(HsExprFrame::BracketAfterFirst {
        lbrack_start: open.start,
    });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Dispatch `[e1]` / `[e1 | quals]` / `[e1..e2]` / `[e1, ...]` after parsing `e1`.
pub(crate) fn bracket_after_first(
    parser: &mut HsParserState<'_>,
    lbrack_start: SourceOffset,
) -> Result<(), ParseError> {
    let first = parser.take_result()?;
    let kind = parser.cur().kind;
    if kind == LexKind::RBracket {
        let close = parser.bump();
        let list = parser.alloc(NodeKind::List, Field::None, lbrack_start, close.end)?;
        parser.attach(list, first, Field::Element)?;
        parser.result = HsOptionalIdx::At(list);
        return Ok(());
    }
    if kind == LexKind::Pipe {
        let pipe = parser.bump();
        let comp = parser.alloc(
            NodeKind::ListComprehension,
            Field::None,
            lbrack_start,
            pipe.end,
        )?;
        parser.attach(comp, first, Field::Expression)?;
        let quals = parser.alloc(NodeKind::Qualifiers, Field::Qualifiers, pipe.end, pipe.end)?;
        parser.attach(comp, quals, Field::Qualifiers)?;
        parser.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
        return Ok(());
    }
    if kind == LexKind::DotDot {
        let dd = parser.bump();
        let seq = parser.alloc(
            NodeKind::ArithmeticSequence,
            Field::None,
            lbrack_start,
            dd.end,
        )?;
        parser.attach(seq, first, Field::From)?;
        if parser.cur().kind == LexKind::RBracket {
            let close = parser.bump();
            arena::expand_span(parser.draft, seq, lbrack_start, close.end)?;
            parser.result = HsOptionalIdx::At(seq);
            return Ok(());
        }
        parser.push_expr(HsExprFrame::FinishArithSeq { seq });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if kind == LexKind::Comma {
        parser.advance();
        parser.push_expr(HsExprFrame::BracketAfterSecond {
            lbrack_start,
            first,
        });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    Err(parser.error_here())
}

/// After `[e1, e2`, check if `..` follows (`ArithmeticSequence`) or continue `List`.
pub(crate) fn bracket_after_second(
    parser: &mut HsParserState<'_>,
    lbrack_start: SourceOffset,
    first: HsDraftNodeId,
) -> Result<(), ParseError> {
    let second = parser.take_result()?;
    if parser.cur().kind == LexKind::DotDot {
        let dd = parser.bump();
        let seq = parser.alloc(
            NodeKind::ArithmeticSequence,
            Field::None,
            lbrack_start,
            dd.end,
        )?;
        parser.attach(seq, first, Field::From)?;
        parser.attach(seq, second, Field::Step)?;
        if parser.cur().kind == LexKind::RBracket {
            let close = parser.bump();
            arena::expand_span(parser.draft, seq, lbrack_start, close.end)?;
            parser.result = HsOptionalIdx::At(seq);
            return Ok(());
        }
        parser.push_expr(HsExprFrame::FinishArithSeq { seq });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    let list = parser.alloc(NodeKind::List, Field::None, lbrack_start, parser.prev_end())?;
    parser.attach(list, first, Field::Element)?;
    parser.attach(list, second, Field::Element)?;
    parser.push_expr(HsExprFrame::ListLoop { list });
    Ok(())
}

/// Loop remaining elements of `NodeKind::List` until `]`.
pub(crate) fn list_loop(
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
        parser.push_expr(HsExprFrame::ListLoop { list });
        parser.push_expr(HsExprFrame::ListAppendElem { list });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    Err(parser.error_here())
}

/// Append element to `NodeKind::List`.
pub(crate) fn list_append_elem(
    parser: &mut HsParserState<'_>,
    list: HsDraftNodeId,
) -> Result<(), ParseError> {
    let elem = parser.take_result()?;
    parser.attach(list, elem, Field::Element)
}

/// Finish `ArithmeticSequence` after upper bound `to` expression.
pub(crate) fn finish_arith_seq(
    parser: &mut HsParserState<'_>,
    seq: HsDraftNodeId,
) -> Result<(), ParseError> {
    let to_expr = parser.take_result()?;
    let close = parser.expect(LexKind::RBracket)?;
    parser.attach(seq, to_expr, Field::To)?;
    arena::expand_end(parser.draft, seq, close.end)?;
    parser.result = HsOptionalIdx::At(seq);
    Ok(())
}
