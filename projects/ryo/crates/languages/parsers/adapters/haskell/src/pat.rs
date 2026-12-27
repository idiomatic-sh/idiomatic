//! Strictly iterative Haskell pattern parser (zero recursion).

use crate::arena::{HsOptionalIdx, draft_node, draft_span, expand_end, expand_span};
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsPatFrame, HsTupleForm, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::HaskellFlag;
use crate::syntax::HaskellNodeKind;
use ryo_parser::{NO_NODE, ParseError};

/// Crate-private iterative step methods for `HsPatStep`.
pub(crate) trait HsPatStep {
    /// Dispatch one pattern-related `HsPatFrame`.
    fn step_pat(&mut self, frame: HsPatFrame) -> Result<(), ParseError>;
    /// Schedule a full non-view pattern chain (`Atom -> AppLoop -> Infix -> :: Type`).
    fn push_full_pat_chain(&mut self);
    /// Detect whether a `ViewPattern` arrow `->` appears at depth 0 inside a paren/tuple element
    /// before `,`, `)`, `]`, `}`, `::`, `=`, `<-`, `|`, `;`, or `\`.
    fn has_top_level_view_arrow(&self) -> HaskellFlag;
    /// Optional `:: Type` suffix after a full pattern.
    fn pat_maybe_suffix(&mut self) -> Result<(), ParseError>;
    /// Wrap pattern + type in `HaskellNodeKind::ExplicitType`.
    fn build_pat_explicit_type(&mut self, pat: u32) -> Result<(), ParseError>;
    /// Check for right-associative infix pattern operator (`x : xs`, `a :+: b`, ``a `Con` b``).
    fn pat_after_infix_lhs(&mut self) -> Result<(), ParseError>;
    /// Whether current token is an infix constructor/pattern operator (`:`, `:+:`, `` `Con` ``, `M.:+:`).
    fn is_pat_infix_op(&self) -> HaskellFlag;
    /// Build right-associative `HaskellNodeKind::Infix` pattern.
    fn build_pat_infix(&mut self, lhs: u32, op_node: u32) -> Result<(), ParseError>;
    /// Whether `self.pos` can start an atomic pattern (used for constructor application and function/lambda params).
    fn can_start_pat_atom(&self) -> HaskellFlag;
    /// Loop left-associative constructor application patterns (`Just x`, `Foo _ _ _`).
    fn pat_app_loop(&mut self) -> Result<(), ParseError>;
    /// Combine constructor head and argument pattern into `HaskellNodeKind::Apply`.
    fn build_pat_apply(&mut self, func: u32) -> Result<(), ParseError>;
    /// Parse one atomic Haskell pattern.
    fn start_pat_atom(&mut self) -> Result<(), ParseError>;
    /// Parse variable, constructor, wildcard, literal, quasiquote, list, or paren pattern atom.
    fn start_pat_primary_atom(&mut self, kind: HaskellLexKind) -> Result<(), ParseError>;
    /// Start `(...)` or `(# ... #)` pattern, including `()`, `(><)`, view patterns `(f -> p)`, `(p)`, and `(p1, p2)`.
    fn start_paren_pat(&mut self) -> Result<(), ParseError>;
    /// Handle `ViewPattern` two-phase build: first capture `expr` + expect `->` + parse `pat`, then assemble `ViewPattern`.
    fn build_view_pat(&mut self, expr: u32) -> Result<(), ParseError>;
    /// Finish `AsPattern` (`x@pat`).
    fn build_as_pat(&mut self, var_node: u32) -> Result<(), ParseError>;
    /// Finish `Strict` (`!pat`) or `Irrefutable` (`~pat`).
    fn build_prefix_pat(
        &mut self,
        kind: HaskellNodeKind,
        prefix_start: u32,
    ) -> Result<(), ParseError>;
    /// Finish `Parens` or `Tuple`/`UnboxedTuple`/`UnboxedSum` pattern after first element.
    fn pat_paren_after_first(
        &mut self,
        lparen_start: u32,
        form: HsTupleForm,
    ) -> Result<(), ParseError>;
    /// Loop remaining elements of a tuple or unboxed-sum pattern.
    fn pat_tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError>;
    /// Append element to tuple pattern.
    fn pat_tuple_append(&mut self, tuple: u32) -> Result<(), ParseError>;
    /// Loop remaining elements of `[p1, p2]` list pattern.
    fn pat_list_loop(&mut self, list: u32) -> Result<(), ParseError>;
    /// Append element to list pattern.
    fn pat_list_append(&mut self, list: u32) -> Result<(), ParseError>;
    /// Start parsing a record pattern `Con { a = pat, b, .. }`.
    fn start_pat_record(&mut self, con: u32) -> Result<(), ParseError>;
    /// Loop record field patterns `f = p`, `NamedFieldPuns` `f`, and `RecordWildCards` `..`.
    fn pat_record_loop(&mut self, rec: u32) -> Result<(), ParseError>;
    /// Attach field pattern RHS to `HaskellNodeKind::FieldPattern`.
    fn pat_record_field_done(&mut self, field_pat: u32) -> Result<(), ParseError>;
}

impl HsPatStep for HsParserState<'_> {
    fn step_pat(&mut self, frame: HsPatFrame) -> Result<(), ParseError> {
        match frame {
            HsPatFrame::StartPatFull => {
                self.push_full_pat_chain();
                Ok(())
            }
            HsPatFrame::StartPatViewAllowed => {
                if self.has_top_level_view_arrow() == HaskellFlag::Yes {
                    self.push_pat(HsPatFrame::PatMaybeSuffix);
                    self.push_pat(HsPatFrame::BuildViewPat { expr: NO_NODE });
                    self.push_expr(HsExprFrame::StartExpr {
                        paren_ctx: HsParenContext::Plain,
                    });
                    return Ok(());
                }
                self.push_full_pat_chain();
                Ok(())
            }
            HsPatFrame::StartPatAtom => self.start_pat_atom(),
            HsPatFrame::PatMaybeSuffix => self.pat_maybe_suffix(),
            HsPatFrame::BuildPatExplicitType { pat } => self.build_pat_explicit_type(pat),
            HsPatFrame::PatAfterInfixLhs => self.pat_after_infix_lhs(),
            HsPatFrame::BuildPatInfix { lhs, op_node } => self.build_pat_infix(lhs, op_node),
            HsPatFrame::PatAppLoop => self.pat_app_loop(),
            HsPatFrame::BuildPatApply { func } => self.build_pat_apply(func),
            HsPatFrame::BuildAsPat { var_node } => self.build_as_pat(var_node),
            HsPatFrame::BuildPrefixPat { kind, prefix_start } => {
                self.build_prefix_pat(kind, prefix_start)
            }
            HsPatFrame::BuildViewPat { expr } => self.build_view_pat(expr),
            HsPatFrame::PatParenAfterFirst { lparen_start, form } => {
                self.pat_paren_after_first(lparen_start, form)
            }
            HsPatFrame::PatTupleLoop { tuple, form } => self.pat_tuple_loop(tuple, form),
            HsPatFrame::PatTupleAppend { tuple } => self.pat_tuple_append(tuple),
            HsPatFrame::PatListLoop { list } => self.pat_list_loop(list),
            HsPatFrame::PatListAppend { list } => self.pat_list_append(list),
            HsPatFrame::PatRecordLoop { rec } => self.pat_record_loop(rec),
            HsPatFrame::PatRecordFieldDone { field_pat } => self.pat_record_field_done(field_pat),
        }
    }

    fn push_full_pat_chain(&mut self) {
        self.push_pat(HsPatFrame::PatMaybeSuffix);
        self.push_pat(HsPatFrame::PatAfterInfixLhs);
        self.push_pat(HsPatFrame::PatAppLoop);
        self.push_pat(HsPatFrame::StartPatAtom);
    }

    fn has_top_level_view_arrow(&self) -> HaskellFlag {
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if matches!(
                tok.kind,
                HaskellLexKind::LParen
                    | HaskellLexKind::LBracket
                    | HaskellLexKind::LBrace
                    | HaskellLexKind::LUnboxed
            ) {
                idx = self.skip_delim_at(idx);
                continue;
            }
            if tok.kind == HaskellLexKind::Arrow {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Comma
                    | HaskellLexKind::RParen
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::RUnboxed
                    | HaskellLexKind::DoubleColon
                    | HaskellLexKind::Equals
                    | HaskellLexKind::LeftArrow
                    | HaskellLexKind::Pipe
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::Eof
                    | HaskellLexKind::Backslash
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn pat_maybe_suffix(&mut self) -> Result<(), ParseError> {
        let pat = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            self.advance();
            self.push_pat(HsPatFrame::BuildPatExplicitType { pat });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        self.result = HsOptionalIdx::At(pat);
        Ok(())
    }

    fn build_pat_explicit_type(&mut self, pat: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        let (start, _) = draft_span(self.draft, pat)?;
        let (_, end) = draft_span(self.draft, ty)?;
        let node = self.alloc(
            HaskellNodeKind::ExplicitType,
            HaskellField::None,
            start,
            end,
        )?;
        self.attach(node, pat, HaskellField::Pattern)?;
        self.attach(node, ty, HaskellField::Type)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn pat_after_infix_lhs(&mut self) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::Yes {
            self.result = HsOptionalIdx::At(lhs);
            return Ok(());
        }
        if self.is_pat_infix_op() == HaskellFlag::Yes {
            let op_node = self.parse_infix_op(HaskellField::Operator)?;
            self.push_pat(HsPatFrame::BuildPatInfix { lhs, op_node });
            self.push_pat(HsPatFrame::PatAfterInfixLhs);
            self.push_pat(HsPatFrame::PatAppLoop);
            self.push_pat(HsPatFrame::StartPatAtom);
            return Ok(());
        }
        self.result = HsOptionalIdx::At(lhs);
        Ok(())
    }

    fn is_pat_infix_op(&self) -> HaskellFlag {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::ConSym {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Backtick {
            let next = self.peek(1_usize);
            if next.kind == HaskellLexKind::ConId {
                let qual_cnt = self.count_qual_prefix_at(self.pos.saturating_add(1_usize));
                if qual_cnt == 0_usize {
                    return HaskellFlag::Yes;
                }
                let final_tok = self.tok_at(
                    self.pos
                        .saturating_add(1_usize)
                        .saturating_add(qual_cnt.saturating_mul(2_usize)),
                );
                if final_tok.kind == HaskellLexKind::ConId {
                    return HaskellFlag::Yes;
                }
            }
            return HaskellFlag::No;
        }
        let qual_cnt = self.count_qual_prefix_at(self.pos);
        if qual_cnt > 0_usize {
            let final_tok = self.tok_at(self.pos.saturating_add(qual_cnt.saturating_mul(2_usize)));
            if final_tok.kind == HaskellLexKind::ConSym {
                return HaskellFlag::Yes;
            }
        }
        HaskellFlag::No
    }

    fn build_pat_infix(&mut self, lhs: u32, op_node: u32) -> Result<(), ParseError> {
        let rhs = self.take_result()?;
        let (start, _) = draft_span(self.draft, lhs)?;
        let (_, end) = draft_span(self.draft, rhs)?;
        let node = self.alloc(HaskellNodeKind::Infix, HaskellField::None, start, end)?;
        self.attach(node, lhs, HaskellField::LeftOperand)?;
        self.attach(node, op_node, HaskellField::Operator)?;
        self.attach(node, rhs, HaskellField::RightOperand)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn can_start_pat_atom(&self) -> HaskellFlag {
        if self.at_layout_boundary() == HaskellFlag::Yes {
            return HaskellFlag::No;
        }
        let tok = self.cur();
        if matches!(
            tok.kind,
            HaskellLexKind::VarId
                | HaskellLexKind::ConId
                | HaskellLexKind::Underscore
                | HaskellLexKind::IntLit
                | HaskellLexKind::FloatLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StringLit
                | HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LUnboxed
                | HaskellLexKind::Bang
                | HaskellLexKind::Tilde
                | HaskellLexKind::Quasiquote
        ) {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Minus
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::IntLit | HaskellLexKind::FloatLit
            )
        {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::At
            && tok.no_space_before() == HaskellFlag::No
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    fn pat_app_loop(&mut self) -> Result<(), ParseError> {
        let func = self.take_result()?;
        let func_node = *draft_node(self.draft, func)?;
        let is_con_head = matches!(
            func_node.kind(),
            HaskellNodeKind::Constructor | HaskellNodeKind::Qualified | HaskellNodeKind::Apply
        );
        if !is_con_head || self.can_start_pat_atom() == HaskellFlag::No {
            self.result = HsOptionalIdx::At(func);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::At {
            let at_tok = self.bump();
            self.push_pat(HsPatFrame::PatAppLoop);
            self.push_expr(HsExprFrame::BuildTypeApp {
                func,
                at_start: at_tok.start_u32(),
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }
        self.push_pat(HsPatFrame::PatAppLoop);
        self.push_pat(HsPatFrame::BuildPatApply { func });
        self.push_pat(HsPatFrame::StartPatAtom);
        Ok(())
    }

    fn build_pat_apply(&mut self, func: u32) -> Result<(), ParseError> {
        let arg = self.take_result()?;
        let (start, _) = draft_span(self.draft, func)?;
        let (_, end) = draft_span(self.draft, arg)?;
        let app = self.alloc(HaskellNodeKind::Apply, HaskellField::None, start, end)?;
        self.attach(app, func, HaskellField::Function)?;
        self.attach(app, arg, HaskellField::Argument)?;
        self.result = HsOptionalIdx::At(app);
        Ok(())
    }

    fn start_pat_atom(&mut self) -> Result<(), ParseError> {
        let tok = self.cur();

        if tok.kind == HaskellLexKind::Bang {
            let bang = self.bump();
            self.push_pat(HsPatFrame::BuildPrefixPat {
                kind: HaskellNodeKind::Strict,
                prefix_start: bang.start_u32(),
            });
            self.push_pat(HsPatFrame::StartPatAtom);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::Tilde {
            let tilde = self.bump();
            self.push_pat(HsPatFrame::BuildPrefixPat {
                kind: HaskellNodeKind::Irrefutable,
                prefix_start: tilde.start_u32(),
            });
            self.push_pat(HsPatFrame::StartPatAtom);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::Minus
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::IntLit | HaskellLexKind::FloatLit
            )
        {
            let minus = self.bump();
            let lit = self.parse_literal(HaskellField::Number)?;
            let (_, end) = draft_span(self.draft, lit)?;
            let neg = self.alloc(
                HaskellNodeKind::Negation,
                HaskellField::None,
                minus.start_u32(),
                end,
            )?;
            self.attach(neg, lit, HaskellField::Number)?;
            self.result = HsOptionalIdx::At(neg);
            return Ok(());
        }
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::None)?;
            if self.cur().kind == HaskellLexKind::LBrace {
                return self.start_pat_record(qual);
            }
            self.result = HsOptionalIdx::At(qual);
            return Ok(());
        }

        self.start_pat_primary_atom(tok.kind)
    }

    fn start_pat_primary_atom(&mut self, kind: HaskellLexKind) -> Result<(), ParseError> {
        if kind == HaskellLexKind::VarId {
            let var_tok = self.bump();
            let var_node = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                var_tok.start_u32(),
                var_tok.end_u32(),
            )?;
            if self.cur().kind == HaskellLexKind::At
                && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
            {
                self.advance();
                self.push_pat(HsPatFrame::BuildAsPat { var_node });
                self.push_pat(HsPatFrame::StartPatAtom);
                return Ok(());
            }
            self.result = HsOptionalIdx::At(var_node);
            return Ok(());
        }
        if kind == HaskellLexKind::ConId {
            let con_tok = self.bump();
            let con = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::None,
                con_tok.start_u32(),
                con_tok.end_u32(),
            )?;
            if self.cur().kind == HaskellLexKind::LBrace {
                return self.start_pat_record(con);
            }
            self.result = HsOptionalIdx::At(con);
            return Ok(());
        }
        if kind == HaskellLexKind::Underscore {
            let wc = self.bump();
            let node = self.alloc(
                HaskellNodeKind::Wildcard,
                HaskellField::None,
                wc.start_u32(),
                wc.end_u32(),
            )?;
            self.result = HsOptionalIdx::At(node);
            return Ok(());
        }
        if matches!(
            kind,
            HaskellLexKind::IntLit
                | HaskellLexKind::FloatLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StringLit
        ) {
            let lit = self.parse_literal(HaskellField::None)?;
            self.result = HsOptionalIdx::At(lit);
            return Ok(());
        }
        if kind == HaskellLexKind::Quasiquote {
            let qq = self.parse_quasiquote(HaskellField::None)?;
            self.result = HsOptionalIdx::At(qq);
            return Ok(());
        }
        if kind == HaskellLexKind::LBracket {
            let open = self.bump();
            let list = self.alloc(
                HaskellNodeKind::List,
                HaskellField::None,
                open.start_u32(),
                open.end_u32(),
            )?;
            if self.cur().kind == HaskellLexKind::RBracket {
                let close = self.bump();
                expand_span(self.draft, list, open.start_u32(), close.end_u32())?;
                self.result = HsOptionalIdx::At(list);
                return Ok(());
            }
            self.push_pat(HsPatFrame::PatListLoop { list });
            self.push_pat(HsPatFrame::PatListAppend { list });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }
        if matches!(kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
            return self.start_paren_pat();
        }
        Err(self.error_here())
    }

    fn start_paren_pat(&mut self) -> Result<(), ParseError> {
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

        if form == HsTupleForm::Boxed && self.is_infix_op_here() == HaskellFlag::Yes {
            let after_op = self.infix_op_end_idx();
            if self.tok_at(after_op).kind == HaskellLexKind::RParen {
                let op_node = self.parse_infix_op(HaskellField::None)?;
                let close = self.expect(HaskellLexKind::RParen)?;
                let pid = self.alloc(
                    HaskellNodeKind::PrefixId,
                    HaskellField::None,
                    open.start_u32(),
                    close.end_u32(),
                )?;
                self.attach(pid, op_node, HaskellField::None)?;
                self.result = HsOptionalIdx::At(pid);
                return Ok(());
            }
        }

        if form == HsTupleForm::Unboxed && self.cur().kind == HaskellLexKind::Pipe {
            let sum = self.alloc(
                HaskellNodeKind::UnboxedSum,
                HaskellField::None,
                open.start_u32(),
                open.end_u32(),
            )?;
            while self.cur().kind == HaskellLexKind::Pipe {
                self.advance();
            }
            self.push_pat(HsPatFrame::PatTupleLoop {
                tuple: sum,
                form: HsTupleForm::Unboxed,
            });
            self.push_pat(HsPatFrame::PatTupleAppend { tuple: sum });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }

        self.push_pat(HsPatFrame::PatParenAfterFirst {
            lparen_start: open.start_u32(),
            form,
        });
        self.push_pat(HsPatFrame::StartPatViewAllowed);
        Ok(())
    }

    fn build_view_pat(&mut self, expr: u32) -> Result<(), ParseError> {
        if expr == NO_NODE {
            let view_expr = self.take_result()?;
            self.expect_token(HaskellLexKind::Arrow)?;
            self.push_pat(HsPatFrame::BuildViewPat { expr: view_expr });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }
        let rhs_pat = self.take_result()?;
        let (start, _) = draft_span(self.draft, expr)?;
        let (_, end) = draft_span(self.draft, rhs_pat)?;
        let vp = self.alloc(HaskellNodeKind::ViewPattern, HaskellField::None, start, end)?;
        self.attach(vp, expr, HaskellField::Expression)?;
        self.attach(vp, rhs_pat, HaskellField::Pattern)?;
        self.result = HsOptionalIdx::At(vp);
        Ok(())
    }

    fn build_as_pat(&mut self, var_node: u32) -> Result<(), ParseError> {
        let inner = self.take_result()?;
        let (start, _) = draft_span(self.draft, var_node)?;
        let (_, end) = draft_span(self.draft, inner)?;
        let node = self.alloc(HaskellNodeKind::AsPattern, HaskellField::None, start, end)?;
        self.attach(node, var_node, HaskellField::Bind)?;
        self.attach(node, inner, HaskellField::Pattern)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn build_prefix_pat(
        &mut self,
        kind: HaskellNodeKind,
        prefix_start: u32,
    ) -> Result<(), ParseError> {
        let inner = self.take_result()?;
        let (_, end) = draft_span(self.draft, inner)?;
        let node = self.alloc(kind, HaskellField::None, prefix_start, end)?;
        self.attach(node, inner, HaskellField::Pattern)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn pat_paren_after_first(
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
                HsTupleForm::Boxed => (HaskellNodeKind::Parens, HaskellField::Pattern),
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
            self.push_pat(HsPatFrame::PatTupleLoop { tuple, form });
            return Ok(());
        }
        Err(self.error_here())
    }

    fn pat_tuple_loop(&mut self, tuple: u32, form: HsTupleForm) -> Result<(), ParseError> {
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
            self.push_pat(HsPatFrame::PatTupleLoop { tuple, form });
            self.push_pat(HsPatFrame::PatTupleAppend { tuple });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn pat_tuple_append(&mut self, tuple: u32) -> Result<(), ParseError> {
        let elem = self.take_result()?;
        self.attach(tuple, elem, HaskellField::Element)
    }

    fn pat_list_loop(&mut self, list: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            expand_end(self.draft, list, close.end_u32())?;
            self.result = HsOptionalIdx::At(list);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
            self.push_pat(HsPatFrame::PatListLoop { list });
            self.push_pat(HsPatFrame::PatListAppend { list });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn pat_list_append(&mut self, list: u32) -> Result<(), ParseError> {
        let elem = self.take_result()?;
        self.attach(list, elem, HaskellField::Element)
    }

    fn start_pat_record(&mut self, con: u32) -> Result<(), ParseError> {
        let (start, _) = draft_span(self.draft, con)?;
        let open = self.expect(HaskellLexKind::LBrace)?;
        let rec = self.alloc(
            HaskellNodeKind::Record,
            HaskellField::None,
            start,
            open.end_u32(),
        )?;
        self.attach(rec, con, HaskellField::Constructor)?;
        self.push_pat(HsPatFrame::PatRecordLoop { rec });
        Ok(())
    }

    fn pat_record_loop(&mut self, rec: u32) -> Result<(), ParseError> {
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
        let (_, field_end) = draft_span(self.draft, name_node)?;
        let fpat = self.alloc(
            HaskellNodeKind::FieldPattern,
            HaskellField::RecordSlot,
            field_start,
            field_end,
        )?;
        self.attach(fpat, name_node, HaskellField::None)?;
        self.attach(rec, fpat, HaskellField::RecordSlot)?;
        if self.cur().kind == HaskellLexKind::Equals {
            self.advance();
            self.push_pat(HsPatFrame::PatRecordLoop { rec });
            self.push_pat(HsPatFrame::PatRecordFieldDone { field_pat: fpat });
            self.push_pat(HsPatFrame::StartPatViewAllowed);
            return Ok(());
        }
        self.push_pat(HsPatFrame::PatRecordLoop { rec });
        Ok(())
    }

    fn pat_record_field_done(&mut self, field_pat: u32) -> Result<(), ParseError> {
        let pat = self.take_result()?;
        self.attach(field_pat, pat, HaskellField::Pattern)
    }
}
