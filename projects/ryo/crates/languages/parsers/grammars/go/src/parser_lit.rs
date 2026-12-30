//! Iterative Go 1.24 composite-literal, `LiteralValue`, and `KeyedElement` parsing steps.

use crate::constants::{GO_ERR_KEYED_LIT_CLOSE, GO_ERR_LIT_VAL_CLOSE, GO_ERR_NON_LIT_FRAME};
use crate::parser_frames::GoParseFrame;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{GoExprFrame, GoPostfixFrame};
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg};
use crate::syntax::{GoField, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{ParseError, SourceOffset};

/// Dispatch composite-literal and `LiteralValue` variants of [`GoPostfixFrame`].
pub(crate) fn step_literal(
    parser: &mut GoParserState<'_, '_>,
    frame: GoPostfixFrame,
) -> Result<(), ParseError> {
    match frame {
        GoPostfixFrame::FinishCompositeLit { ty } => step_finish_composite_lit(parser, ty),
        GoPostfixFrame::ParseLiteralValue => start_literal_value(parser),
        GoPostfixFrame::LitValNext {
            lit,
            last_child,
            saved_xnest,
        } => {
            step_lit_val_next(parser, lit, last_child, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::LitValAfterFirst {
            lit,
            last_child,
            saved_xnest,
        } => step_lit_val_after_first(parser, lit, last_child, saved_xnest),
        GoPostfixFrame::LitValAfterKeyedVal {
            lit,
            last_child,
            keyed,
            key_elem,
            saved_xnest,
        } => step_lit_val_after_keyed_val(parser, lit, last_child, keyed, key_elem, saved_xnest),
        GoPostfixFrame::CallAfterTypeArgs { .. }
        | GoPostfixFrame::CallArgNext { .. }
        | GoPostfixFrame::CallArgAfter { .. }
        | GoPostfixFrame::FinishTypeConversion { .. }
        | GoPostfixFrame::FinishIndex { .. }
        | GoPostfixFrame::SliceAfterStart { .. }
        | GoPostfixFrame::SliceAfterEnd { .. }
        | GoPostfixFrame::SliceAfterCap { .. }
        | GoPostfixFrame::TypeInstNext { .. }
        | GoPostfixFrame::TypeInstAfter { .. }
        | GoPostfixFrame::GenericAfterArgs { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_NON_LIT_FRAME)))
        }
    }
}

/// Attach `LiteralValue` body onto `CompositeLiteral`.
pub(super) fn step_finish_composite_lit(
    parser: &mut GoParserState<'_, '_>,
    ty: GoDraftNodeId,
) -> Result<(), ParseError> {
    let body = parser.pop_val()?;
    let start = parser.draft_start_or(ty, SourceOffset::ZERO);
    let end = parser.draft_end_or(body, start);
    let lit = parser.alloc_node(GoNodeKind::CompositeLiteral, start, end);
    let after_ty = parser.append_child(lit, GoDraftNodeId::NONE, ty, GoField::Type);
    parser.append_final_child(lit, after_ty, body, GoField::Body);
    parser.values.push(lit);
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
    Ok(())
}

/// Start parsing `{ [elem, ...] }` `LiteralValue`.
pub(super) fn start_literal_value(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let lb = parser.expect(GoLexKind::Lbrace)?;
    let lit = parser.alloc_node(GoNodeKind::LiteralValue, lb.start, lb.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest(parser.xnest.0.saturating_add(1_i32));
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
            lit,
            last_child: GoDraftNodeId::NONE,
            saved_xnest,
        }));
    Ok(())
}

/// Parse next element inside `LiteralValue`.
pub(super) fn step_lit_val_next(
    parser: &mut GoParserState<'_, '_>,
    lit: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Rbrace {
        let rb = parser.bump();
        parser.xnest = saved_xnest;
        parser.set_end(lit, rb.end);
        parser.values.push(lit);
        return;
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::LitValAfterFirst {
            lit,
            last_child,
            saved_xnest,
        }));
    if parser.cur().kind == GoLexKind::Lbrace {
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
    } else {
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
    }
}

/// Wrap parsed item in `LiteralElement`, handle optional `: value`, and continue `LiteralValue`.
pub(super) fn step_lit_val_after_first(
    parser: &mut GoParserState<'_, '_>,
    lit: GoDraftNodeId,
    last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let item = parser.pop_val()?;
    let span = parser.draft_span(item);
    let elem = parser.alloc_node(GoNodeKind::LiteralElement, span.start, span.end);
    parser.append_final_child(elem, GoDraftNodeId::NONE, item, GoField::None);
    if parser.cur().kind == GoLexKind::Colon {
        parser.advance();
        let keyed = parser.alloc_node(GoNodeKind::KeyedElement, span.start, span.end);
        parser.append_final_child(keyed, GoDraftNodeId::NONE, elem, GoField::Key);
        parser
            .frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::LitValAfterKeyedVal {
                lit,
                last_child,
                keyed,
                key_elem: elem,
                saved_xnest,
            }));
        if parser.cur().kind == GoLexKind::Lbrace {
            parser
                .frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
        } else {
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
        }
        return Ok(());
    }
    let next_last = parser.append_child(lit, last_child, elem, GoField::None);
    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
    } else if parser.cur().kind != GoLexKind::Rbrace {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_LIT_VAL_CLOSE)));
    } else {
        // Closing `}` follows directly.
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
            lit,
            last_child: next_last,
            saved_xnest,
        }));
    Ok(())
}

/// Finish `KeyedElement` after parsing value item.
pub(super) fn step_lit_val_after_keyed_val(
    parser: &mut GoParserState<'_, '_>,
    lit: GoDraftNodeId,
    last_child: GoDraftNodeId,
    keyed: GoDraftNodeId,
    key_elem: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let val_item = parser.pop_val()?;
    let val_span = parser.draft_span(val_item);
    let val_elem = parser.alloc_node(GoNodeKind::LiteralElement, val_span.start, val_span.end);
    parser.append_final_child(val_elem, GoDraftNodeId::NONE, val_item, GoField::None);
    parser.append_final_child(keyed, key_elem, val_elem, GoField::Value);
    let next_last = parser.append_child(lit, last_child, keyed, GoField::None);
    if parser.cur().kind == GoLexKind::Comma {
        parser.advance();
    } else if parser.cur().kind != GoLexKind::Rbrace {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_KEYED_LIT_CLOSE)));
    } else {
        // Closing `}` follows directly.
    }
    parser
        .frames
        .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
            lit,
            last_child: next_last,
            saved_xnest,
        }));
    Ok(())
}
