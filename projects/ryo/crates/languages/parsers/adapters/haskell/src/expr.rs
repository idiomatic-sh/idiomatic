//! Strictly iterative Haskell expression parser: infix, application, atoms, postfix projections, and splices.

use crate::arena::{HsOptionalIdx, draft_node, draft_span, expand_end};
use crate::expr_blocks::HsExprBlockStep as _;
use crate::expr_delims::HsExprDelimsStep as _;
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::HaskellFlag;
use crate::syntax::HaskellNodeKind;
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsExprStep`.
pub(crate) trait HsExprStep {
    /// Dispatch one expression-related `HsExprFrame`.
    fn step_expr(&mut self, frame: HsExprFrame) -> Result<(), ParseError>;
    /// Start parsing a full expression (`infix [:: Type]`), collapsing frame pushes on simple leaf atoms.
    fn start_expr(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError>;
    /// Check for optional `:: Type` type annotation after an infix expression.
    fn expr_maybe_type_sig(&mut self) -> Result<(), ParseError>;
    /// Wrap `expr` and its type into `HaskellNodeKind::ExplicitType`.
    fn build_explicit_type(&mut self, expr: u32) -> Result<(), ParseError>;
    /// Start an infix expression chain: parse left operand (negation/app/block), then check for infix operator.
    fn start_infix_expr(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError>;
    /// Check whether an infix operator follows the left operand; if so, build right-associative `HaskellNodeKind::Infix`.
    fn expr_after_infix_lhs(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError>;
    /// Combine left operand, operator, and right operand into `HaskellNodeKind::Infix`.
    fn build_infix(&mut self, lhs: u32, op_node: u32) -> Result<(), ParseError>;
    /// Parse unary negation `- e`, block-intro expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`), or application.
    fn start_neg_or_app(&mut self) -> Result<(), ParseError>;
    /// Wrap `self.result` in `HaskellNodeKind::Negation` (`HaskellField::Number` for numeric literal, else `HaskellField::Expression`).
    fn build_negation(&mut self, minus_start: u32) -> Result<(), ParseError>;
    /// Whether `self.pos` starts a keyword/block expression (`\`, `if`, `case`, `let`, `do`, `mdo`, `M.do`).
    fn is_block_expr_start(&self) -> HaskellFlag;
    /// Start left-associative function application: parse atom+postfix, then loop arguments.
    fn start_app_expr(&mut self) -> Result<(), ParseError>;
    /// Whether `self.pos` can start an argument in a function application (`f arg`).
    fn can_start_app_arg(&self) -> HaskellFlag;
    /// Loop left-associative `Apply` arguments (`f a b c`).
    fn app_loop(&mut self) -> Result<(), ParseError>;
    /// Combine callee and argument into left-associative `HaskellNodeKind::Apply`.
    fn build_apply(&mut self, func: u32) -> Result<(), ParseError>;
    /// Combine callee and `@Type` into `Apply(func, TypeApplication(ty))`.
    fn build_type_app(&mut self, func: u32, at_start: u32) -> Result<(), ParseError>;
    /// Whether a postfix `.field` projection or `{ f = e }` record update immediately follows.
    fn has_postfix_here(&self) -> HaskellFlag;
    /// Synchronously parse a simple leaf or qualified atomic expression without pushing any continuation frames.
    fn try_parse_leaf_atom(&mut self) -> Result<HsOptionalIdx, ParseError>;
    /// Parse one atomic expression and push `PostfixLoop` for `.field` projections and `{ f = e }` record updates.
    fn start_atom_expr(&mut self) -> Result<(), ParseError>;
    /// Parse Template Haskell quoted name (`'f`, `'Con`, `''Type`, `'(+)`, `'[]`).
    fn parse_th_quoted_name(&mut self) -> Result<(), ParseError>;
    /// Parse Template Haskell splice (`$x`, `$(expr)`, `$$x`, `$$(expr)`).
    fn parse_dollar_splice(&mut self) -> Result<(), ParseError>;
    /// Finish `$(expr)` Template Haskell splice.
    fn finish_paren_splice(&mut self, splice: u32) -> Result<(), ParseError>;
    /// Postfix loop for `OverloadedRecordDot` (`e.f.g`) and record construction/update (`C { a = 1 }`).
    fn postfix_loop(&mut self) -> Result<(), ParseError>;
}

impl HsExprStep for HsParserState<'_> {
    fn step_expr(&mut self, frame: HsExprFrame) -> Result<(), ParseError> {
        match frame {
            HsExprFrame::StartExpr { paren_ctx } => self.start_expr(paren_ctx),
            HsExprFrame::ExprMaybeTypeSig => self.expr_maybe_type_sig(),
            HsExprFrame::BuildExplicitType { expr } => self.build_explicit_type(expr),
            HsExprFrame::StartInfixExpr { paren_ctx } => self.start_infix_expr(paren_ctx),
            HsExprFrame::ExprAfterInfixLhs { paren_ctx } => self.expr_after_infix_lhs(paren_ctx),
            HsExprFrame::BuildInfix { lhs, op_node } => self.build_infix(lhs, op_node),
            HsExprFrame::BuildNegation { minus_start } => self.build_negation(minus_start),
            HsExprFrame::AppLoop => self.app_loop(),
            HsExprFrame::BuildApply { func } => self.build_apply(func),
            HsExprFrame::BuildTypeApp { func, at_start } => self.build_type_app(func, at_start),
            HsExprFrame::PostfixLoop => self.postfix_loop(),
            HsExprFrame::RecordFieldsLoop { rec, lbrace_start } => {
                self.record_fields_loop(rec, lbrace_start)
            }
            HsExprFrame::RecordFieldAfterExpr { update } => self.record_field_after_expr(update),
            HsExprFrame::ParenAfterFirst { lparen_start, form } => {
                self.paren_after_first(lparen_start, form)
            }
            HsExprFrame::TupleLoop { tuple, form } => self.tuple_loop(tuple, form),
            HsExprFrame::TupleAppendElem { tuple } => self.tuple_append_elem(tuple),
            HsExprFrame::FinishRightSection {
                lparen_start,
                op_node,
            } => self.finish_right_section(lparen_start, op_node),
            HsExprFrame::BracketAfterFirst { lbrack_start } => {
                self.bracket_after_first(lbrack_start)
            }
            HsExprFrame::BracketAfterSecond {
                lbrack_start,
                first,
            } => self.bracket_after_second(lbrack_start, first),
            HsExprFrame::ListLoop { list } => self.list_loop(list),
            HsExprFrame::ListAppendElem { list } => self.list_append_elem(list),
            HsExprFrame::FinishArithSeq { seq } => self.finish_arith_seq(seq),
            HsExprFrame::FinishParenSplice { splice } => self.finish_paren_splice(splice),
        }
    }

    fn start_expr(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if let HsOptionalIdx::At(leaf) = self.try_parse_leaf_atom()? {
            if self.has_postfix_here() == HaskellFlag::No
                && self.can_start_app_arg() == HaskellFlag::No
                && (self.at_layout_boundary() == HaskellFlag::Yes
                    || (self.is_infix_op_here() == HaskellFlag::No
                        && self.cur().kind != HaskellLexKind::DoubleColon))
            {
                self.result = HsOptionalIdx::At(leaf);
                return Ok(());
            }
            self.result = HsOptionalIdx::At(leaf);
            self.push_expr(HsExprFrame::ExprMaybeTypeSig);
            self.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
            if self.has_postfix_here() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
                self.push_expr(HsExprFrame::PostfixLoop);
            } else if self.can_start_app_arg() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
            } else {
                // Infix operator or `::` follows immediately.
            }
            return Ok(());
        }
        self.push_expr(HsExprFrame::ExprMaybeTypeSig);
        self.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        self.start_neg_or_app()
    }

    fn expr_maybe_type_sig(&mut self) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            self.advance();
            self.push_expr(HsExprFrame::BuildExplicitType { expr });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        self.result = HsOptionalIdx::At(expr);
        Ok(())
    }

    fn build_explicit_type(&mut self, expr: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        let (start, _) = draft_span(self.draft, expr)?;
        let (_, end) = draft_span(self.draft, ty)?;
        let node = self.alloc(
            HaskellNodeKind::ExplicitType,
            HaskellField::None,
            start,
            end,
        )?;
        self.attach(node, expr, HaskellField::Expression)?;
        self.attach(node, ty, HaskellField::Type)?;
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn start_infix_expr(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if let HsOptionalIdx::At(leaf) = self.try_parse_leaf_atom()? {
            if self.has_postfix_here() == HaskellFlag::No
                && self.can_start_app_arg() == HaskellFlag::No
                && (self.at_layout_boundary() == HaskellFlag::Yes
                    || self.is_infix_op_here() == HaskellFlag::No)
            {
                self.result = HsOptionalIdx::At(leaf);
                return Ok(());
            }
            self.result = HsOptionalIdx::At(leaf);
            self.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
            if self.has_postfix_here() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
                self.push_expr(HsExprFrame::PostfixLoop);
            } else if self.can_start_app_arg() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
            } else {
                // Infix operator follows immediately.
            }
            return Ok(());
        }
        self.push_expr(HsExprFrame::ExprAfterInfixLhs { paren_ctx });
        self.start_neg_or_app()
    }

    fn expr_after_infix_lhs(&mut self, paren_ctx: HsParenContext) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::Yes {
            self.result = HsOptionalIdx::At(lhs);
            return Ok(());
        }
        if self.is_infix_op_here() == HaskellFlag::Yes {
            if paren_ctx == HsParenContext::AllowSection {
                let after_op = self.infix_op_end_idx();
                if self.tok_at(after_op).kind == HaskellLexKind::RParen {
                    self.result = HsOptionalIdx::At(lhs);
                    return Ok(());
                }
            }
            let op_node = self.parse_infix_op(HaskellField::Operator)?;
            self.push_expr(HsExprFrame::BuildInfix { lhs, op_node });
            self.push_expr(HsExprFrame::StartInfixExpr { paren_ctx });
            return Ok(());
        }
        self.result = HsOptionalIdx::At(lhs);
        Ok(())
    }

    fn build_infix(&mut self, lhs: u32, op_node: u32) -> Result<(), ParseError> {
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

    fn start_neg_or_app(&mut self) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::Minus {
            let minus = self.bump();
            self.push_expr(HsExprFrame::BuildNegation {
                minus_start: minus.start_u32(),
            });
            return self.start_app_expr();
        }
        if self.is_block_expr_start() == HaskellFlag::Yes {
            return self.start_block_expr();
        }
        self.start_app_expr()
    }

    fn build_negation(&mut self, minus_start: u32) -> Result<(), ParseError> {
        let inner = self.take_result()?;
        let inner_node = *draft_node(self.draft, inner)?;
        let field = if inner_node.kind() == HaskellNodeKind::Literal {
            HaskellField::Number
        } else {
            HaskellField::Expression
        };
        let neg = self.alloc(
            HaskellNodeKind::Negation,
            HaskellField::None,
            minus_start,
            u32::from(inner_node.end()),
        )?;
        self.attach(neg, inner, field)?;
        self.result = HsOptionalIdx::At(neg);
        Ok(())
    }

    fn is_block_expr_start(&self) -> HaskellFlag {
        let tok = self.cur();
        if matches!(
            tok.kind,
            HaskellLexKind::Backslash
                | HaskellLexKind::KwIf
                | HaskellLexKind::KwCase
                | HaskellLexKind::KwLet
                | HaskellLexKind::KwDo
                | HaskellLexKind::KwMdo
        ) {
            return HaskellFlag::Yes;
        }
        let qual_cnt = self.count_qual_prefix_at(self.pos);
        if qual_cnt > 0_usize {
            let final_tok = self.tok_at(self.pos.saturating_add(qual_cnt.saturating_mul(2_usize)));
            if matches!(final_tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
                return HaskellFlag::Yes;
            }
        }
        HaskellFlag::No
    }

    fn start_app_expr(&mut self) -> Result<(), ParseError> {
        if let HsOptionalIdx::At(leaf) = self.try_parse_leaf_atom()? {
            self.result = HsOptionalIdx::At(leaf);
            if self.has_postfix_here() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
                self.push_expr(HsExprFrame::PostfixLoop);
            } else if self.can_start_app_arg() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
            } else {
                // Simple atom with no postfix or application arguments.
            }
            return Ok(());
        }
        self.push_expr(HsExprFrame::AppLoop);
        self.start_atom_expr()
    }

    fn can_start_app_arg(&self) -> HaskellFlag {
        if self.at_layout_boundary() == HaskellFlag::Yes {
            return HaskellFlag::No;
        }
        let tok = self.cur();
        if self.is_block_expr_start() == HaskellFlag::Yes {
            return HaskellFlag::Yes;
        }
        if matches!(
            tok.kind,
            HaskellLexKind::VarId
                | HaskellLexKind::ConId
                | HaskellLexKind::IntLit
                | HaskellLexKind::FloatLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StringLit
                | HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LUnboxed
                | HaskellLexKind::Underscore
                | HaskellLexKind::ImplicitVar
                | HaskellLexKind::Label
                | HaskellLexKind::Quasiquote
                | HaskellLexKind::ThQuote
                | HaskellLexKind::ThTypedQuote
                | HaskellLexKind::Tick
                | HaskellLexKind::DoubleTick
        ) {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::At
            && tok.no_space_before() == HaskellFlag::No
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Dollar
            && tok.no_space_before() == HaskellFlag::No
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::LParen | HaskellLexKind::VarId
            )
        {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    fn app_loop(&mut self) -> Result<(), ParseError> {
        let func = self.take_result()?;
        if self.can_start_app_arg() == HaskellFlag::No {
            self.result = HsOptionalIdx::At(func);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::At {
            let at_tok = self.bump();
            self.push_expr(HsExprFrame::AppLoop);
            self.push_expr(HsExprFrame::BuildTypeApp {
                func,
                at_start: at_tok.start_u32(),
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }
        if self.is_block_expr_start() == HaskellFlag::Yes {
            self.push_expr(HsExprFrame::AppLoop);
            self.push_expr(HsExprFrame::BuildApply { func });
            return self.start_block_expr();
        }
        if let HsOptionalIdx::At(arg) = self.try_parse_leaf_atom()? {
            if self.has_postfix_here() == HaskellFlag::Yes {
                self.result = HsOptionalIdx::At(arg);
                self.push_expr(HsExprFrame::AppLoop);
                self.push_expr(HsExprFrame::BuildApply { func });
                self.push_expr(HsExprFrame::PostfixLoop);
                return Ok(());
            }
            let (start, _) = draft_span(self.draft, func)?;
            let (_, end) = draft_span(self.draft, arg)?;
            let app = self.alloc(HaskellNodeKind::Apply, HaskellField::None, start, end)?;
            self.attach(app, func, HaskellField::Function)?;
            self.attach(app, arg, HaskellField::Argument)?;
            self.result = HsOptionalIdx::At(app);
            if self.can_start_app_arg() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::AppLoop);
            }
            return Ok(());
        }
        self.push_expr(HsExprFrame::AppLoop);
        self.push_expr(HsExprFrame::BuildApply { func });
        self.start_atom_expr()
    }

    fn build_apply(&mut self, func: u32) -> Result<(), ParseError> {
        let arg = self.take_result()?;
        let (start, _) = draft_span(self.draft, func)?;
        let (_, end) = draft_span(self.draft, arg)?;
        let app = self.alloc(HaskellNodeKind::Apply, HaskellField::None, start, end)?;
        self.attach(app, func, HaskellField::Function)?;
        self.attach(app, arg, HaskellField::Argument)?;
        self.result = HsOptionalIdx::At(app);
        Ok(())
    }

    fn build_type_app(&mut self, func: u32, at_start: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        let (_, ty_end) = draft_span(self.draft, ty)?;
        let tapp = self.alloc(
            HaskellNodeKind::TypeApplication,
            HaskellField::Argument,
            at_start,
            ty_end,
        )?;
        self.attach(tapp, ty, HaskellField::Type)?;
        let (start, _) = draft_span(self.draft, func)?;
        let app = self.alloc(HaskellNodeKind::Apply, HaskellField::None, start, ty_end)?;
        self.attach(app, func, HaskellField::Function)?;
        self.attach(app, tapp, HaskellField::Argument)?;
        self.result = HsOptionalIdx::At(app);
        Ok(())
    }

    #[inline]
    fn has_postfix_here(&self) -> HaskellFlag {
        if self.at_layout_boundary() == HaskellFlag::Yes {
            return HaskellFlag::No;
        }
        let tok = self.cur();
        if tok.kind == HaskellLexKind::LBrace {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Dot
            && tok.no_space_before() == HaskellFlag::Yes
            && self.peek(1_usize).kind == HaskellLexKind::VarId
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    #[inline]
    fn try_parse_leaf_atom(&mut self) -> Result<HsOptionalIdx, ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::VarId {
            let var = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                var.start_u32(),
                var.end_u32(),
            )?));
        }
        if tok.kind == HaskellLexKind::ConId {
            let qual_cnt = self.count_qual_prefix_at(self.pos);
            if qual_cnt > 0_usize {
                let final_tok =
                    self.tok_at(self.pos.saturating_add(qual_cnt.saturating_mul(2_usize)));
                if matches!(final_tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
                    return Ok(HsOptionalIdx::Absent);
                }
                return Ok(HsOptionalIdx::At(
                    self.parse_qualified_ident(HaskellField::None)?,
                ));
            }
            let con = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::None,
                con.start_u32(),
                con.end_u32(),
            )?));
        }
        if matches!(
            tok.kind,
            HaskellLexKind::IntLit
                | HaskellLexKind::FloatLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StringLit
        ) {
            return Ok(HsOptionalIdx::At(self.parse_literal(HaskellField::None)?));
        }
        if tok.kind == HaskellLexKind::Underscore {
            let wc = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Wildcard,
                HaskellField::None,
                wc.start_u32(),
                wc.end_u32(),
            )?));
        }
        if tok.kind == HaskellLexKind::ImplicitVar {
            let iv = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::ImplicitVariable,
                HaskellField::None,
                iv.start_u32(),
                iv.end_u32(),
            )?));
        }
        if tok.kind == HaskellLexKind::Label {
            let lbl = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Label,
                HaskellField::None,
                lbl.start_u32(),
                lbl.end_u32(),
            )?));
        }
        if tok.kind == HaskellLexKind::Quasiquote {
            return Ok(HsOptionalIdx::At(
                self.parse_quasiquote(HaskellField::None)?,
            ));
        }
        if tok.kind == HaskellLexKind::ThQuote {
            let qt = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::Quote,
                HaskellField::None,
                qt.start_u32(),
                qt.end_u32(),
            )?));
        }
        if tok.kind == HaskellLexKind::ThTypedQuote {
            let qt = self.bump();
            return Ok(HsOptionalIdx::At(self.alloc(
                HaskellNodeKind::TypedQuote,
                HaskellField::None,
                qt.start_u32(),
                qt.end_u32(),
            )?));
        }
        Ok(HsOptionalIdx::Absent)
    }

    fn start_atom_expr(&mut self) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if let HsOptionalIdx::At(leaf) = self.try_parse_leaf_atom()? {
            self.result = HsOptionalIdx::At(leaf);
            if self.has_postfix_here() == HaskellFlag::Yes {
                self.push_expr(HsExprFrame::PostfixLoop);
            }
            return Ok(());
        }
        self.push_expr(HsExprFrame::PostfixLoop);
        let tok = self.cur();

        if matches!(tok.kind, HaskellLexKind::Tick | HaskellLexKind::DoubleTick) {
            return self.parse_th_quoted_name();
        }
        if tok.kind == HaskellLexKind::Dollar {
            return self.parse_dollar_splice();
        }
        if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LUnboxed) {
            return self.start_paren_expr();
        }
        if tok.kind == HaskellLexKind::LBracket {
            return self.start_bracket_expr();
        }
        Err(self.error_here())
    }

    fn parse_th_quoted_name(&mut self) -> Result<(), ParseError> {
        let tick = self.bump();
        let qname = self.alloc(
            HaskellNodeKind::ThQuotedName,
            HaskellField::None,
            tick.start_u32(),
            tick.end_u32(),
        )?;
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let id_node = self.parse_qualified_ident(HaskellField::None)?;
            self.attach(qname, id_node, HaskellField::None)?;
        } else if self.cur().kind == HaskellLexKind::LParen {
            self.jump_past_delim();
            self.expand_to_prev(qname, tick.start_u32())?;
        } else if self.cur().kind == HaskellLexKind::LBracket
            && self.peek(1_usize).kind == HaskellLexKind::RBracket
        {
            self.advance();
            let close = self.bump();
            expand_end(self.draft, qname, close.end_u32())?;
        } else if self.cur().kind != HaskellLexKind::Eof {
            let id_tok = self.bump();
            let kind = if id_tok.kind == HaskellLexKind::ConId {
                HaskellNodeKind::Constructor
            } else if id_tok.kind == HaskellLexKind::ConSym {
                HaskellNodeKind::ConstructorOperator
            } else if id_tok.kind == HaskellLexKind::VarSym {
                HaskellNodeKind::Operator
            } else {
                HaskellNodeKind::Variable
            };
            let child = self.alloc(
                kind,
                HaskellField::None,
                id_tok.start_u32(),
                id_tok.end_u32(),
            )?;
            self.attach(qname, child, HaskellField::None)?;
        } else {
            return Err(self.error_here());
        }
        self.result = HsOptionalIdx::At(qname);
        Ok(())
    }

    fn parse_dollar_splice(&mut self) -> Result<(), ParseError> {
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

    fn finish_paren_splice(&mut self, splice: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        let close = self.expect(HaskellLexKind::RParen)?;
        self.attach(splice, expr, HaskellField::Expression)?;
        expand_end(self.draft, splice, close.end_u32())?;
        self.result = HsOptionalIdx::At(splice);
        Ok(())
    }

    fn postfix_loop(&mut self) -> Result<(), ParseError> {
        let base = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::Yes {
            self.result = HsOptionalIdx::At(base);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Dot
            && self.cur().no_space_before() == HaskellFlag::Yes
            && self.peek(1_usize).kind == HaskellLexKind::VarId
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            self.advance();
            let fld = self.bump();
            let (start, _) = draft_span(self.draft, base)?;
            let proj = self.alloc(
                HaskellNodeKind::Projection,
                HaskellField::None,
                start,
                fld.end_u32(),
            )?;
            let fname = self.alloc(
                HaskellNodeKind::FieldName,
                HaskellField::RecordSlot,
                fld.start_u32(),
                fld.end_u32(),
            )?;
            self.attach(proj, base, HaskellField::Expression)?;
            self.attach(proj, fname, HaskellField::RecordSlot)?;
            self.result = HsOptionalIdx::At(proj);
            self.push_expr(HsExprFrame::PostfixLoop);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::LBrace {
            let open = self.bump();
            let base_node = *draft_node(self.draft, base)?;
            let rec = self.alloc(
                HaskellNodeKind::Record,
                HaskellField::None,
                u32::from(base_node.start()),
                open.end_u32(),
            )?;
            let base_field = if matches!(
                base_node.kind(),
                HaskellNodeKind::Constructor | HaskellNodeKind::Qualified
            ) {
                HaskellField::Constructor
            } else {
                HaskellField::Expression
            };
            self.attach(rec, base, base_field)?;
            self.push_expr(HsExprFrame::PostfixLoop);
            self.push_expr(HsExprFrame::RecordFieldsLoop {
                rec,
                lbrace_start: open.start_u32(),
            });
            return Ok(());
        }
        self.result = HsOptionalIdx::At(base);
        Ok(())
    }
}
