//! Delimited expression parsers: records `{ ... }`, parens/tuples/sections `(...)`, unboxed `(# ... #)`, and lists/sequences/comprehensions `[...]`.

use crate::arena::{HsOptionalIdx, draft_span, expand_end, expand_span};
use crate::fields::HaskellField;
use crate::frames::{HsExprBlockFrame, HsExprFrame, HsParenContext, HsTupleForm};
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::HaskellFlag;
use crate::syntax::HaskellNodeKind;
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsExprDelimsStep`.
pub(crate) trait HsExprDelimsStep {
    /// Loop record field assignments `f = e`, `NamedFieldPuns` `f`, and `RecordWildCards` `..` inside `{ ... }`.
    fn record_fields_loop(&mut self, rec: u32, lbrace_start: u32) -> Result<(), ParseError>;
    /// Attach expression RHS to `HaskellNodeKind::FieldUpdate`.
    fn record_field_after_expr(&mut self, update: u32) -> Result<(), ParseError>;
    /// Start `(...)` or `(# ... #)` expression: unit, prefix-id, projection selector, right section, tuple section, parens, tuple, or left section.
    fn start_paren_expr(&mut self) -> Result<(), ParseError>;
    /// Handle prefix tuple `(,)` or tuple section `(, y)`.
    fn start_comma_paren_expr(
        &mut self,
        open_start: u32,
        open_end: u32,
        form: HsTupleForm,
        close_kind: HaskellLexKind,
    ) -> Result<(), ParseError>;
    /// Handle unboxed sum starting with `|`: `(# | e #)`.
    fn start_unboxed_sum_expr(&mut self, open_start: u32, open_end: u32) -> Result<(), ParseError>;
    /// Try parsing `OverloadedRecordDot` projection selector `(.field)` or `(.a.b)`.
    fn try_parse_projection_selector(
        &mut self,
        open_start: u32,
        open_end: u32,
    ) -> Result<HaskellFlag, ParseError>;
    /// Try parsing prefix operator `(+)` or right section `(+ e)` (excluding unary `(- e)`).
    fn try_parse_prefix_or_right_section(
        &mut self,
        open_start: u32,
    ) -> Result<HaskellFlag, ParseError>;
    /// Finish `Parens`, `Tuple`, `UnboxedTuple`, `UnboxedSum`, or `LeftSection` after first expression in `(...)`.
    fn paren_after_first(&mut self, lparen_start: u32, form: HsTupleForm)
    -> Result<(), ParseError>;
    /// Loop remaining elements of `Tuple`, tuple section `(x,)`, `UnboxedTuple`, or `UnboxedSum`.
    fn tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError>;
    /// Append element to tuple expression.
    fn tuple_append_elem(&mut self, tuple: u32) -> Result<(), ParseError>;
    /// Finish `RightSection` `(+ e)`.
    fn finish_right_section(&mut self, lparen_start: u32, op_node: u32) -> Result<(), ParseError>;
    /// Start `[...]` expression: `[]`, `[e]`, `[e1, e2]`, `[e1..e2]`, `[e1, e2..e3]`, or `[e | quals]`.
    fn start_bracket_expr(&mut self) -> Result<(), ParseError>;
    /// Dispatch `[e1]` / `[e1 | quals]` / `[e1..e2]` / `[e1, ...]` after parsing `e1`.
    fn bracket_after_first(&mut self, lbrack_start: u32) -> Result<(), ParseError>;
    /// After `[e1, e2`, check if `..` follows (`ArithmeticSequence`) or continue `List`.
    fn bracket_after_second(&mut self, lbrack_start: u32, first: u32) -> Result<(), ParseError>;
    /// Loop remaining elements of `HaskellNodeKind::List` until `]`.
    fn list_loop(&mut self, list: u32) -> Result<(), ParseError>;
    /// Append element to `HaskellNodeKind::List`.
    fn list_append_elem(&mut self, list: u32) -> Result<(), ParseError>;
    /// Finish `ArithmeticSequence` after upper bound `to` expression.
    fn finish_arith_seq(&mut self, seq: u32) -> Result<(), ParseError>;
}

impl HsExprDelimsStep for HsParserState<'_> {
    fn record_fields_loop(&mut self, rec: u32, lbrace_start: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::RBrace {
            let close = self.bump();
            expand_end(self.draft, rec, close.end_u32())?;
            self.result = HsOptionalIdx::At(rec);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::DotDot {
            let dd = self.bump();
            let all = self.alloc(
                HaskellNodeKind::AllNames,
                HaskellField::None,
                dd.start_u32(),
                dd.end_u32(),
            )?;
            self.attach(rec, all, HaskellField::None)?;
            if self.cur().kind == HaskellLexKind::Comma {
                self.advance();
            }
            let close = self.expect(HaskellLexKind::RBrace)?;
            expand_end(self.draft, rec, close.end_u32())?;
            self.result = HsOptionalIdx::At(rec);
            return Ok(());
        }
        let field_start = self.cur().start_u32();
        let name_node = if self.count_qual_prefix_at(self.pos) > 0_usize {
            self.parse_qualified_ident(HaskellField::None)?
        } else {
            let id_tok = self.expect(HaskellLexKind::VarId)?;
            self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                id_tok.start_u32(),
                id_tok.end_u32(),
            )?
        };
        let mut field_end = draft_span(self.draft, name_node)?.1;
        while self.cur().kind == HaskellLexKind::Dot
            && self.cur().no_space_before() == HaskellFlag::Yes
            && self.peek(1_usize).kind == HaskellLexKind::VarId
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            self.advance();
            let sub = self.bump();
            field_end = sub.end_u32();
        }
        let update = self.alloc(
            HaskellNodeKind::FieldUpdate,
            HaskellField::RecordSlot,
            field_start,
            field_end,
        )?;
        self.attach(update, name_node, HaskellField::None)?;
        self.attach(rec, update, HaskellField::RecordSlot)?;
        if self.cur().kind == HaskellLexKind::Equals {
            self.advance();
            self.push_expr(HsExprFrame::RecordFieldsLoop { rec, lbrace_start });
            self.push_expr(HsExprFrame::RecordFieldAfterExpr { update });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        self.push_expr(HsExprFrame::RecordFieldsLoop { rec, lbrace_start });
        Ok(())
    }

    fn record_field_after_expr(&mut self, update: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(update, expr, HaskellField::Expression)
    }

    fn start_paren_expr(&mut self) -> Result<(), ParseError> {
        let open = self.bump();
        let form = if open.kind == HaskellLexKind::LUnboxed {
            HsTupleForm::Unboxed
        } else {
            HsTupleForm::Boxed
        };
        let close_kind = match form {
            HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
            HsTupleForm::Boxed => HaskellLexKind::RParen,
        };

        if self.cur().kind == close_kind {
            let close = self.bump();
            let kind = match form {
                HsTupleForm::Unboxed => HaskellNodeKind::UnboxedUnit,
                HsTupleForm::Boxed => HaskellNodeKind::Unit,
            };
            let node = self.alloc(kind, HaskellField::None, open.start_u32(), close.end_u32())?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::Comma {
            return self.start_comma_paren_expr(open.start_u32(), open.end_u32(), form, close_kind);
        }

        if form == HsTupleForm::Unboxed && self.cur().kind == HaskellLexKind::Pipe {
            return self.start_unboxed_sum_expr(open.start_u32(), open.end_u32());
        }

        if form == HsTupleForm::Boxed
            && self.cur().kind == HaskellLexKind::Dot
            && self.peek(1_usize).kind == HaskellLexKind::VarId
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
            && self.try_parse_projection_selector(open.start_u32(), open.end_u32())?
                == HaskellFlag::Yes
        {
            return Ok(());
        }

        if form == HsTupleForm::Boxed
            && self.is_infix_op_here() == HaskellFlag::Yes
            && self.try_parse_prefix_or_right_section(open.start_u32())? == HaskellFlag::Yes
        {
            return Ok(());
        }

        let paren_ctx = match form {
            HsTupleForm::Unboxed => HsParenContext::Plain,
            HsTupleForm::Boxed => HsParenContext::AllowSection,
        };
        self.push_expr(HsExprFrame::ParenAfterFirst {
            lparen_start: open.start_u32(),
            form,
        });
        self.push_expr(HsExprFrame::StartExpr { paren_ctx });
        Ok(())
    }

    fn start_comma_paren_expr(
        &mut self,
        open_start: u32,
        open_end: u32,
        form: HsTupleForm,
        close_kind: HaskellLexKind,
    ) -> Result<(), ParseError> {
        let mut scan = self.pos;
        while self.tok_at(scan).kind == HaskellLexKind::Comma {
            scan = scan.saturating_add(1_usize);
        }
        if self.tok_at(scan).kind == close_kind {
            while self.cur().kind == HaskellLexKind::Comma {
                self.advance();
            }
            let close = self.bump();
            let kind = match form {
                HsTupleForm::Unboxed => HaskellNodeKind::PrefixUnboxedTuple,
                HsTupleForm::Boxed => HaskellNodeKind::PrefixTuple,
            };
            let node = self.alloc(kind, HaskellField::None, open_start, close.end_u32())?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }
        let kind = match form {
            HsTupleForm::Unboxed => HaskellNodeKind::UnboxedTuple,
            HsTupleForm::Boxed => HaskellNodeKind::Tuple,
        };
        let tuple = self.alloc(kind, HaskellField::None, open_start, open_end)?;
        self.push_expr(HsExprFrame::TupleLoop { tuple, form });
        Ok(())
    }

    fn start_unboxed_sum_expr(&mut self, open_start: u32, open_end: u32) -> Result<(), ParseError> {
        let sum = self.alloc(
            HaskellNodeKind::UnboxedSum,
            HaskellField::None,
            open_start,
            open_end,
        )?;
        while self.cur().kind == HaskellLexKind::Pipe {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::RUnboxed {
            let close = self.bump();
            expand_span(self.draft, sum, open_start, close.end_u32())?;
            self.result = HsOptionalIdx::At(sum);
            return Ok(());
        }
        self.push_expr(HsExprFrame::TupleLoop {
            tuple: sum,
            form: HsTupleForm::Unboxed,
        });
        self.push_expr(HsExprFrame::TupleAppendElem { tuple: sum });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn try_parse_projection_selector(
        &mut self,
        open_start: u32,
        open_end: u32,
    ) -> Result<HaskellFlag, ParseError> {
        let mut scan = self.pos;
        while self.tok_at(scan).kind == HaskellLexKind::Dot
            && self.tok_at(scan.saturating_add(1_usize)).kind == HaskellLexKind::VarId
            && self.tok_at(scan.saturating_add(1_usize)).no_space_before() == HaskellFlag::Yes
        {
            scan = scan.saturating_add(2_usize);
        }
        if self.tok_at(scan).kind != HaskellLexKind::RParen {
            return Ok(HaskellFlag::No);
        }
        let sel = self.alloc(
            HaskellNodeKind::ProjectionSelector,
            HaskellField::None,
            open_start,
            open_end,
        )?;
        while self.cur().kind == HaskellLexKind::Dot {
            self.advance();
            let fld = self.bump();
            let fn_node = self.alloc(
                HaskellNodeKind::FieldName,
                HaskellField::RecordSlot,
                fld.start_u32(),
                fld.end_u32(),
            )?;
            self.attach(sel, fn_node, HaskellField::RecordSlot)?;
        }
        let close = self.bump();
        expand_span(self.draft, sel, open_start, close.end_u32())?;
        self.result = HsOptionalIdx::At(sel);
        Ok(HaskellFlag::Yes)
    }

    fn try_parse_prefix_or_right_section(
        &mut self,
        open_start: u32,
    ) -> Result<HaskellFlag, ParseError> {
        let after_op = self.infix_op_end_idx();
        let next_tok = self.tok_at(after_op);
        if next_tok.kind == HaskellLexKind::RParen {
            let op_node = self.parse_infix_op(HaskellField::None)?;
            let close = self.expect(HaskellLexKind::RParen)?;
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::None,
                open_start,
                close.end_u32(),
            )?;
            self.attach(pid, op_node, HaskellField::None)?;
            self.result = HsOptionalIdx::At(pid);
            return Ok(HaskellFlag::Yes);
        }
        if self.cur().kind != HaskellLexKind::Minus && next_tok.kind != HaskellLexKind::Comma {
            let op_node = self.parse_infix_op(HaskellField::Operator)?;
            self.push_expr(HsExprFrame::FinishRightSection {
                lparen_start: open_start,
                op_node,
            });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(HaskellFlag::Yes);
        }
        Ok(HaskellFlag::No)
    }

    fn paren_after_first(
        &mut self,
        lparen_start: u32,
        form: HsTupleForm,
    ) -> Result<(), ParseError> {
        let first = self.take_result()?;
        let close_kind = match form {
            HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
            HsTupleForm::Boxed => HaskellLexKind::RParen,
        };

        if self.cur().kind == close_kind {
            let close = self.bump();
            let (kind, field) = match form {
                HsTupleForm::Unboxed => (HaskellNodeKind::UnboxedTuple, HaskellField::Element),
                HsTupleForm::Boxed => (HaskellNodeKind::Parens, HaskellField::Expression),
            };
            let node = self.alloc(kind, HaskellField::None, lparen_start, close.end_u32())?;
            self.attach(node, first, field)?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }

        if form == HsTupleForm::Boxed && self.is_infix_op_here() == HaskellFlag::Yes {
            let op_node = self.parse_infix_op(HaskellField::Operator)?;
            let close = self.expect(HaskellLexKind::RParen)?;
            let sec = self.alloc(
                HaskellNodeKind::LeftSection,
                HaskellField::None,
                lparen_start,
                close.end_u32(),
            )?;
            self.attach(sec, first, HaskellField::LeftOperand)?;
            self.attach(sec, op_node, HaskellField::Operator)?;
            self.result = HsOptionalIdx::At(sec);
            return Ok(());
        }

        if matches!(
            self.cur().kind,
            HaskellLexKind::Comma | HaskellLexKind::Pipe
        ) {
            let kind = match form {
                HsTupleForm::Unboxed if self.cur().kind == HaskellLexKind::Pipe => {
                    HaskellNodeKind::UnboxedSum
                }
                HsTupleForm::Unboxed => HaskellNodeKind::UnboxedTuple,
                HsTupleForm::Boxed => HaskellNodeKind::Tuple,
            };
            let tuple = self.alloc(kind, HaskellField::None, lparen_start, self.prev_end())?;
            self.attach(tuple, first, HaskellField::Element)?;
            self.push_expr(HsExprFrame::TupleLoop { tuple, form });
            return Ok(());
        }

        Err(self.error_here())
    }

    fn tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError> {
        let close_kind = match form {
            HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
            HsTupleForm::Boxed => HaskellLexKind::RParen,
        };
        while form == HsTupleForm::Unboxed && self.cur().kind == HaskellLexKind::Pipe {
            self.advance();
        }
        if self.cur().kind == close_kind {
            let close = self.bump();
            expand_end(self.draft, tuple, close.end_u32())?;
            self.result = HsOptionalIdx::At(tuple);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
            if self.cur().kind == close_kind {
                let close = self.bump();
                expand_end(self.draft, tuple, close.end_u32())?;
                self.result = HsOptionalIdx::At(tuple);
                return Ok(());
            }
            if self.cur().kind == HaskellLexKind::Comma {
                self.push_expr(HsExprFrame::TupleLoop { tuple, form });
                return Ok(());
            }
            self.push_expr(HsExprFrame::TupleLoop { tuple, form });
            self.push_expr(HsExprFrame::TupleAppendElem { tuple });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        Err(self.error_here())
    }

    fn tuple_append_elem(&mut self, tuple: u32) -> Result<(), ParseError> {
        let elem = self.take_result()?;
        self.attach(tuple, elem, HaskellField::Element)
    }

    fn finish_right_section(&mut self, lparen_start: u32, op_node: u32) -> Result<(), ParseError> {
        let rhs = self.take_result()?;
        let close = self.expect(HaskellLexKind::RParen)?;
        let sec = self.alloc(
            HaskellNodeKind::RightSection,
            HaskellField::None,
            lparen_start,
            close.end_u32(),
        )?;
        self.attach(sec, op_node, HaskellField::Operator)?;
        self.attach(sec, rhs, HaskellField::RightOperand)?;
        self.result = HsOptionalIdx::At(sec);
        Ok(())
    }

    fn start_bracket_expr(&mut self) -> Result<(), ParseError> {
        let open = self.bump();
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            let list = self.alloc(
                HaskellNodeKind::List,
                HaskellField::None,
                open.start_u32(),
                close.end_u32(),
            )?;
            self.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        self.push_expr(HsExprFrame::BracketAfterFirst {
            lbrack_start: open.start_u32(),
        });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn bracket_after_first(&mut self, lbrack_start: u32) -> Result<(), ParseError> {
        let first = self.take_result()?;
        let kind = self.cur().kind;
        if kind == HaskellLexKind::RBracket {
            let close = self.bump();
            let list = self.alloc(
                HaskellNodeKind::List,
                HaskellField::None,
                lbrack_start,
                close.end_u32(),
            )?;
            self.attach(list, first, HaskellField::Element)?;
            self.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        if kind == HaskellLexKind::Pipe {
            let pipe = self.bump();
            let comp = self.alloc(
                HaskellNodeKind::ListComprehension,
                HaskellField::None,
                lbrack_start,
                pipe.end_u32(),
            )?;
            self.attach(comp, first, HaskellField::Expression)?;
            let quals = self.alloc(
                HaskellNodeKind::Qualifiers,
                HaskellField::Qualifiers,
                pipe.end_u32(),
                pipe.end_u32(),
            )?;
            self.attach(comp, quals, HaskellField::Qualifiers)?;
            self.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
            return Ok(());
        }
        if kind == HaskellLexKind::DotDot {
            let dd = self.bump();
            let seq = self.alloc(
                HaskellNodeKind::ArithmeticSequence,
                HaskellField::None,
                lbrack_start,
                dd.end_u32(),
            )?;
            self.attach(seq, first, HaskellField::From)?;
            if self.cur().kind == HaskellLexKind::RBracket {
                let close = self.bump();
                expand_span(self.draft, seq, lbrack_start, close.end_u32())?;
                self.result = HsOptionalIdx::At(seq);
                return Ok(());
            }
            self.push_expr(HsExprFrame::FinishArithSeq { seq });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        if kind == HaskellLexKind::Comma {
            self.advance();
            self.push_expr(HsExprFrame::BracketAfterSecond {
                lbrack_start,
                first,
            });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        Err(self.error_here())
    }

    fn bracket_after_second(&mut self, lbrack_start: u32, first: u32) -> Result<(), ParseError> {
        let second = self.take_result()?;
        if self.cur().kind == HaskellLexKind::DotDot {
            let dd = self.bump();
            let seq = self.alloc(
                HaskellNodeKind::ArithmeticSequence,
                HaskellField::None,
                lbrack_start,
                dd.end_u32(),
            )?;
            self.attach(seq, first, HaskellField::From)?;
            self.attach(seq, second, HaskellField::Step)?;
            if self.cur().kind == HaskellLexKind::RBracket {
                let close = self.bump();
                expand_span(self.draft, seq, lbrack_start, close.end_u32())?;
                self.result = HsOptionalIdx::At(seq);
                return Ok(());
            }
            self.push_expr(HsExprFrame::FinishArithSeq { seq });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        let list = self.alloc(
            HaskellNodeKind::List,
            HaskellField::None,
            lbrack_start,
            self.prev_end(),
        )?;
        self.attach(list, first, HaskellField::Element)?;
        self.attach(list, second, HaskellField::Element)?;
        self.push_expr(HsExprFrame::ListLoop { list });
        Ok(())
    }

    fn list_loop(&mut self, list: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            expand_end(self.draft, list, close.end_u32())?;
            self.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
            self.push_expr(HsExprFrame::ListLoop { list });
            self.push_expr(HsExprFrame::ListAppendElem { list });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        Err(self.error_here())
    }

    fn list_append_elem(&mut self, list: u32) -> Result<(), ParseError> {
        let elem = self.take_result()?;
        self.attach(list, elem, HaskellField::Element)
    }

    fn finish_arith_seq(&mut self, seq: u32) -> Result<(), ParseError> {
        let to_expr = self.take_result()?;
        let close = self.expect(HaskellLexKind::RBracket)?;
        self.attach(seq, to_expr, HaskellField::To)?;
        expand_end(self.draft, seq, close.end_u32())?;
        self.result = HsOptionalIdx::At(seq);
        Ok(())
    }
}
