//! Atomic Haskell types: identifiers, literals, parens, tuples, unboxed sums, lists, strict/lazy/promoted modifiers, and TH type splices.

use crate::arena::{HsOptionalIdx, draft_span, expand_end, expand_span};
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::HaskellNodeKind;
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsTyAtomsStep`.
pub(crate) trait HsTyAtomsStep {
    /// Parse one atomic Haskell type.
    fn start_type_atom(&mut self) -> Result<(), ParseError>;
    /// Synchronously parse a leaf type atom (variable, constructor, wildcard, star, literal, quasiquote, quote).
    fn try_parse_leaf_type_atom(
        &mut self,
        kind: HaskellLexKind,
    ) -> Result<HsOptionalIdx, ParseError>;
    /// Parse `[T]`, `[]`, or promoted type-level list `'[T1, T2]`.
    fn start_list_type(&mut self) -> Result<(), ParseError>;
    /// Parse type-level Template Haskell splice `$t` or `$(expr)` iteratively (`NP-05`).
    fn parse_splice_type(&mut self) -> Result<(), ParseError>;
    /// Handle `(...)` and `(# ... #)` in type position (`()`, `(,)`, `(->)`, `((+))`, `(a)`, `(a, b)`, `(# a | b #)`).
    fn start_paren_type(&mut self) -> Result<(), ParseError>;
    /// Finish `Parens`, `Tuple`, `UnboxedTuple`, or `UnboxedSum` type after first inner type.
    fn type_paren_after_first(
        &mut self,
        lparen_start: u32,
        form: HsTupleForm,
    ) -> Result<(), ParseError>;
    /// Loop remaining comma/pipe-separated elements of a tuple/unboxed-sum type.
    fn type_tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError>;
    /// Append parsed element to tuple/sum type.
    fn type_tuple_append(&mut self, tuple: u32) -> Result<(), ParseError>;
    /// Finish `[T]` or promoted type-level list `'[T1, T2]`.
    fn finish_list_type(&mut self, lbrack_start: u32) -> Result<(), ParseError>;
    /// Loop remaining elements of a promoted type-level list `'[a, b, c]` until `]`.
    fn type_list_loop(&mut self, list: u32) -> Result<(), ParseError>;
    /// Finish `StrictField` (`!T`) or `LazyField` (`~T`).
    fn finish_field_mod_type(
        &mut self,
        kind: HaskellNodeKind,
        prefix_start: u32,
    ) -> Result<(), ParseError>;
    /// Finish `Promoted` (`'T`).
    fn finish_promoted_type(&mut self, tick_start: u32) -> Result<(), ParseError>;
}

impl HsTyAtomsStep for HsParserState<'_> {
    fn start_type_atom(&mut self) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        let tok = self.cur();

        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::None)?;
            self.result = HsOptionalIdx::At(qual);
            return Ok(());
        }

        if let HsOptionalIdx::At(leaf) = self.try_parse_leaf_type_atom(tok.kind)? {
            self.result = HsOptionalIdx::At(leaf);
            return Ok(());
        }

        if tok.kind == HaskellLexKind::Bang {
            let bang = self.bump();
            self.push_type(HsTypeFrame::FinishFieldModType {
                kind: HaskellNodeKind::StrictField,
                prefix_start: bang.start_u32(),
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::Tilde {
            let tilde = self.bump();
            self.push_type(HsTypeFrame::FinishFieldModType {
                kind: HaskellNodeKind::LazyField,
                prefix_start: tilde.start_u32(),
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::Tick {
            let tick = self.bump();
            self.push_type(HsTypeFrame::FinishPromotedType {
                tick_start: tick.start_u32(),
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::LBracket {
            return self.start_list_type();
        }
        if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
            return self.start_paren_type();
        }
        if tok.kind == HaskellLexKind::Dollar {
            return self.parse_splice_type();
        }
        Err(self.error_here())
    }

    fn try_parse_leaf_type_atom(
        &mut self,
        kind: HaskellLexKind,
    ) -> Result<HsOptionalIdx, ParseError> {
        if kind == HaskellLexKind::VarId {
            let tok = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?));
        }
        if kind == HaskellLexKind::ConId {
            let tok = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?));
        }
        if kind == HaskellLexKind::Underscore {
            let tok = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Wildcard,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?));
        }
        if kind == HaskellLexKind::StarUnicode
            || (kind == HaskellLexKind::VarSym && self.tok_text(self.cur())? == "*")
        {
            let tok = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Star,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?));
        }
        if matches!(
            kind,
            HaskellLexKind::IntLit
                | HaskellLexKind::FloatLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StringLit
        ) {
            return Ok(HsOptionalIdx::At(self.parse_literal(HaskellField::None)?));
        }
        if kind == HaskellLexKind::Quasiquote {
            return Ok(HsOptionalIdx::At(
                self.parse_quasiquote(HaskellField::None)?,
            ));
        }
        if matches!(kind, HaskellLexKind::ThQuote | HaskellLexKind::ThTypedQuote) {
            let tok = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Quote,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?));
        }
        Ok(HsOptionalIdx::Absent)
    }

    fn start_list_type(&mut self) -> Result<(), ParseError> {
        let open = self.bump();
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            let node = self.alloc(
                HaskellNodeKind::PrefixList,
                HaskellField::None,
                open.start_u32(),
                close.end_u32(),
            )?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }
        self.push_type(HsTypeFrame::FinishListType {
            lbrack_start: open.start_u32(),
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn parse_splice_type(&mut self) -> Result<(), ParseError> {
        let dollar = self.bump();
        if self.cur().kind == HaskellLexKind::LParen {
            self.advance();
            let splice = self.alloc(
                HaskellNodeKind::Splice,
                HaskellField::None,
                dollar.start_u32(),
                dollar.end_u32(),
            )?;
            self.push_expr(HsExprFrame::FinishParenSplice { splice });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Expression)?;
            let (_, end) = draft_span(self.draft, qual)?;
            let splice = self.alloc(
                HaskellNodeKind::Splice,
                HaskellField::None,
                dollar.start_u32(),
                end,
            )?;
            self.attach(splice, qual, HaskellField::Expression)?;
            self.result = HsOptionalIdx::At(splice);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::VarId {
            let var_tok = self.bump();
            let var = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::Expression,
                var_tok.start_u32(),
                var_tok.end_u32(),
            )?;
            let splice = self.alloc(
                HaskellNodeKind::Splice,
                HaskellField::None,
                dollar.start_u32(),
                var_tok.end_u32(),
            )?;
            self.attach(splice, var, HaskellField::Expression)?;
            self.result = HsOptionalIdx::At(splice);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn start_paren_type(&mut self) -> Result<(), ParseError> {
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
            while self.cur().kind == HaskellLexKind::Comma {
                self.advance();
            }
            let close = self.expect(close_kind)?;
            let kind = match form {
                HsTupleForm::Unboxed => HaskellNodeKind::PrefixUnboxedTuple,
                HsTupleForm::Boxed => HaskellNodeKind::PrefixTuple,
            };
            let node = self.alloc(kind, HaskellField::None, open.start_u32(), close.end_u32())?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }

        if matches!(
            self.cur().kind,
            HaskellLexKind::Arrow
                | HaskellLexKind::FatArrow
                | HaskellLexKind::VarSym
                | HaskellLexKind::ConSym
                | HaskellLexKind::Tilde
                | HaskellLexKind::Minus
                | HaskellLexKind::Dot
                | HaskellLexKind::Dollar
                | HaskellLexKind::Bang
        ) && self.peek(1_usize).kind == close_kind
        {
            let op_tok = self.bump();
            let close = self.bump();
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::None,
                open.start_u32(),
                close.end_u32(),
            )?;
            let op_kind = if op_tok.kind == HaskellLexKind::ConSym {
                HaskellNodeKind::ConstructorOperator
            } else {
                HaskellNodeKind::Operator
            };
            let op_node = self.alloc(
                op_kind,
                HaskellField::None,
                op_tok.start_u32(),
                op_tok.end_u32(),
            )?;
            self.attach(pid, op_node, HaskellField::None)?;
            self.result = HsOptionalIdx::At(pid);
            return Ok(());
        }

        self.push_type(HsTypeFrame::TypeParenAfterFirst {
            lparen_start: open.start_u32(),
            form,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn type_paren_after_first(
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
                HsTupleForm::Boxed => (HaskellNodeKind::Parens, HaskellField::Type),
            };
            let node = self.alloc(kind, HaskellField::None, lparen_start, close.end_u32())?;
            self.attach(node, first, field)?;
            self.result = HsOptionalIdx::At(node);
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
            self.push_type(HsTypeFrame::TypeTupleLoop { tuple, form });
            return Ok(());
        }
        Err(self.error_here())
    }

    fn type_tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError> {
        let close_kind = match form {
            HsTupleForm::Unboxed => HaskellLexKind::RUnboxed,
            HsTupleForm::Boxed => HaskellLexKind::RParen,
        };
        if self.cur().kind == close_kind {
            let close = self.bump();
            expand_end(self.draft, tuple, close.end_u32())?;
            self.result = HsOptionalIdx::At(tuple);
            return Ok(());
        }
        if matches!(
            self.cur().kind,
            HaskellLexKind::Comma | HaskellLexKind::Pipe
        ) {
            self.advance();
            if self.cur().kind == close_kind {
                let close = self.bump();
                expand_end(self.draft, tuple, close.end_u32())?;
                self.result = HsOptionalIdx::At(tuple);
                return Ok(());
            }
            self.push_type(HsTypeFrame::TypeTupleLoop { tuple, form });
            self.push_type(HsTypeFrame::TypeTupleAppend { tuple });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn type_tuple_append(&mut self, tuple: u32) -> Result<(), ParseError> {
        let elem = self.take_result()?;
        self.attach(tuple, elem, HaskellField::Element)
    }

    fn finish_list_type(&mut self, lbrack_start: u32) -> Result<(), ParseError> {
        let first = self.take_result()?;
        let list = self.alloc(
            HaskellNodeKind::List,
            HaskellField::None,
            lbrack_start,
            self.prev_end(),
        )?;
        self.attach(list, first, HaskellField::Element)?;
        if self.cur().kind == HaskellLexKind::Comma {
            self.push_type(HsTypeFrame::TypeListLoop { list });
            return Ok(());
        }
        let close = self.expect(HaskellLexKind::RBracket)?;
        expand_span(self.draft, list, lbrack_start, close.end_u32())?;
        self.result = HsOptionalIdx::At(list);
        Ok(())
    }

    fn type_list_loop(&mut self, list: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            expand_end(self.draft, list, close.end_u32())?;
            self.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
            if self.cur().kind == HaskellLexKind::RBracket {
                let close = self.bump();
                expand_end(self.draft, list, close.end_u32())?;
                self.result = HsOptionalIdx::At(list);
                return Ok(());
            }
            self.push_type(HsTypeFrame::TypeListLoop { list });
            self.push_type(HsTypeFrame::TypeTupleAppend { tuple: list });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn finish_field_mod_type(
        &mut self,
        kind: HaskellNodeKind,
        prefix_start: u32,
    ) -> Result<(), ParseError> {
        let inner = self.take_result()?;
        let (_, end) = draft_span(self.draft, inner)?;
        let node = self.alloc(kind, HaskellField::None, prefix_start, end)?;
        self.attach(node, inner, HaskellField::Type)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn finish_promoted_type(&mut self, tick_start: u32) -> Result<(), ParseError> {
        let inner = self.take_result()?;
        let (_, end) = draft_span(self.draft, inner)?;
        let node = self.alloc(
            HaskellNodeKind::Promoted,
            HaskellField::None,
            tick_start,
            end,
        )?;
        self.attach(node, inner, HaskellField::Type)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }
}
