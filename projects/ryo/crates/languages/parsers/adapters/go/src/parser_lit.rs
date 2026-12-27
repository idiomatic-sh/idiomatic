//! Iterative Go 1.24 composite-literal, `LiteralValue`, and `KeyedElement` parsing steps.

use crate::parser_frames::{GoExprFrame, GoParseFrame, GoPostfixFrame};
use crate::parser_state::GoParserState;
use crate::syntax::{GoField, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NO_NODE, ParseError};

/// Dispatch composite-literal and `LiteralValue` variants of [`GoPostfixFrame`].
pub(crate) fn step_literal(
    parser: &mut GoParserState<'_, '_>,
    frame: GoPostfixFrame,
) -> Result<(), ParseError> {
    match frame {
        GoPostfixFrame::FinishCompositeLit { ty } => parser.step_finish_composite_lit(ty),
        GoPostfixFrame::ParseLiteralValue => parser.start_literal_value(),
        GoPostfixFrame::LitValNext {
            lit,
            last_child,
            saved_xnest,
        } => {
            parser.step_lit_val_next(lit, last_child, saved_xnest);
            Ok(())
        }
        GoPostfixFrame::LitValAfterFirst {
            lit,
            last_child,
            saved_xnest,
        } => parser.step_lit_val_after_first(lit, last_child, saved_xnest),
        GoPostfixFrame::LitValAfterKeyedVal {
            lit,
            last_child,
            keyed,
            key_elem,
            saved_xnest,
        } => parser.step_lit_val_after_keyed_val(lit, last_child, keyed, key_elem, saved_xnest),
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
            Err(parser.err_here("unexpected non-literal postfix frame"))
        }
    }
}

/// Internal composite-literal parsing step operations implemented directly on [`GoParserState`].
trait GoLiteralStep {
    /// Attach `LiteralValue` body onto `CompositeLiteral`.
    fn step_finish_composite_lit(&mut self, ty: u32) -> Result<(), ParseError>;
    /// Start parsing `{ [elem, ...] }` `LiteralValue`.
    fn start_literal_value(&mut self) -> Result<(), ParseError>;
    /// Parse next element inside `LiteralValue`.
    fn step_lit_val_next(&mut self, lit: u32, last_child: u32, saved_xnest: i32);
    /// Wrap parsed item in `LiteralElement`, handle optional `: value`, and continue `LiteralValue`.
    fn step_lit_val_after_first(
        &mut self,
        lit: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Finish `KeyedElement` after parsing value item.
    fn step_lit_val_after_keyed_val(
        &mut self,
        lit: u32,
        last_child: u32,
        keyed: u32,
        key_elem: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
}

impl GoLiteralStep for GoParserState<'_, '_> {
    fn step_finish_composite_lit(&mut self, ty: u32) -> Result<(), ParseError> {
        let body = self.pop_val()?;
        let start = self.draft_start_or(ty, 0_u32);
        let end = self.draft_end_or(body, start);
        let lit = self.alloc_node(GoNodeKind::CompositeLiteral, start, end);
        let after_ty = self.append_child(lit, NO_NODE, ty, GoField::Type);
        self.append_final_child(lit, after_ty, body, GoField::Body);
        self.values.push(lit);
        self.frames.push(GoParseFrame::Expr(GoExprFrame::Postfix));
        Ok(())
    }

    fn start_literal_value(&mut self) -> Result<(), ParseError> {
        let lb = self.expect(GoLexKind::Lbrace)?;
        let lit = self.alloc_node(
            GoNodeKind::LiteralValue,
            u32::from(lb.start),
            u32::from(lb.end),
        );
        let saved_xnest = self.xnest;
        self.xnest = self.xnest.saturating_add(1_i32);
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
                lit,
                last_child: NO_NODE,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_lit_val_next(&mut self, lit: u32, last_child: u32, saved_xnest: i32) {
        if self.cur().kind == GoLexKind::Rbrace {
            let rb = self.bump();
            self.xnest = saved_xnest;
            self.set_end(lit, u32::from(rb.end));
            self.values.push(lit);
            return;
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::LitValAfterFirst {
                lit,
                last_child,
                saved_xnest,
            }));
        if self.cur().kind == GoLexKind::Lbrace {
            self.frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
        } else {
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
        }
    }

    fn step_lit_val_after_first(
        &mut self,
        lit: u32,
        last_child: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let item = self.pop_val()?;
        let (item_start, item_end) = self.draft_span(item);
        let elem = self.alloc_node(GoNodeKind::LiteralElement, item_start, item_end);
        self.append_final_child(elem, NO_NODE, item, GoField::None);
        if self.cur().kind == GoLexKind::Colon {
            self.pos = self.pos.saturating_add(1_usize);
            let keyed = self.alloc_node(GoNodeKind::KeyedElement, item_start, item_end);
            self.append_final_child(keyed, NO_NODE, elem, GoField::Key);
            self.frames
                .push(GoParseFrame::Postfix(GoPostfixFrame::LitValAfterKeyedVal {
                    lit,
                    last_child,
                    keyed,
                    key_elem: elem,
                    saved_xnest,
                }));
            if self.cur().kind == GoLexKind::Lbrace {
                self.frames
                    .push(GoParseFrame::Postfix(GoPostfixFrame::ParseLiteralValue));
            } else {
                self.frames
                    .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            }
            return Ok(());
        }
        let next_last = self.append_child(lit, last_child, elem, GoField::None);
        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
        } else if self.cur().kind != GoLexKind::Rbrace {
            return Err(self.err_here("expected comma or closing brace in literal value"));
        } else {
            // Closing `}` follows directly.
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
                lit,
                last_child: next_last,
                saved_xnest,
            }));
        Ok(())
    }

    fn step_lit_val_after_keyed_val(
        &mut self,
        lit: u32,
        last_child: u32,
        keyed: u32,
        key_elem: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let val_item = self.pop_val()?;
        let (val_start, val_end) = self.draft_span(val_item);
        let val_elem = self.alloc_node(GoNodeKind::LiteralElement, val_start, val_end);
        self.append_final_child(val_elem, NO_NODE, val_item, GoField::None);
        self.append_final_child(keyed, key_elem, val_elem, GoField::Value);
        let next_last = self.append_child(lit, last_child, keyed, GoField::None);
        if self.cur().kind == GoLexKind::Comma {
            self.pos = self.pos.saturating_add(1_usize);
        } else if self.cur().kind != GoLexKind::Rbrace {
            return Err(
                self.err_here("expected comma or closing brace after keyed literal element")
            );
        } else {
            // Closing `}` follows directly.
        }
        self.frames
            .push(GoParseFrame::Postfix(GoPostfixFrame::LitValNext {
                lit,
                last_child: next_last,
                saved_xnest,
            }));
        Ok(())
    }
}
