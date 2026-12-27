//! Strictly iterative Haskell type expression parser (zero recursion).

use crate::arena::{HsOptionalIdx, draft_span};
use crate::fields::HaskellField;
use crate::frames::HsTypeFrame;
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use crate::ty_atoms::HsTyAtomsStep as _;
use ryo_parser::{NO_NODE, ParseError};

/// Crate-private iterative step methods for `HsTyStep`.
pub(crate) trait HsTyStep {
    /// Dispatch one type-related `HsTypeFrame`.
    fn step_type(&mut self, frame: HsTypeFrame) -> Result<(), ParseError>;
    /// Begin parsing a full Haskell type (`forall`, implicit param, context, arrow, or application).
    fn start_type_full(&mut self) -> Result<(), ParseError>;
    /// Begin parsing a single constraint before `=>` (stops before `=>` and `->`).
    fn start_type_constraint(&mut self) -> Result<(), ParseError>;
    /// Parse `forall vars . type` or `forall vars -> type` header, then push body type parse.
    fn start_forall_type(&mut self) -> Result<(), ParseError>;
    /// Attach quantified body type to `HaskellNodeKind::Forall`.
    fn finish_forall_type(&mut self, forall: u32) -> Result<(), ParseError>;
    /// Handle `=>`, `->`, linear `%m ->`, `::`, and infix type operators after a type application.
    fn type_after_app(&mut self) -> Result<(), ParseError>;
    /// Handle infix type operators (`~`) and kind annotations (`::`) inside a constraint before `=>`.
    fn type_constraint_after_app(&mut self) -> Result<(), ParseError>;
    /// Build `Context`, `Function`, `LinearFunction`, `Infix`, `Annotated`, or `ImplicitParameter` type node.
    fn build_type_binary(
        &mut self,
        lhs: u32,
        op_node: u32,
        kind: HaskellNodeKind,
    ) -> Result<(), ParseError>;
    /// Check if current token starts a type application argument.
    fn can_start_type_atom(&self) -> Result<HaskellFlag, ParseError>;
    /// Loop left-associative type applications (`Maybe Int`, `Either a b`).
    fn type_app_loop(&mut self) -> Result<(), ParseError>;
    /// Combine type function and argument into `HaskellNodeKind::Apply`.
    fn build_type_apply(&mut self, func: u32) -> Result<(), ParseError>;
    /// Whether the current token is an infix type operator (`~`, `:+:`, `+`, `'Op`, `` `Op` ``, `M.+`).
    fn is_type_infix_op(&self) -> HaskellFlag;
    /// Parse an infix type operator (including promoted `'Op`).
    fn parse_type_infix_op(&mut self) -> Result<u32, ParseError>;
}

impl HsTyStep for HsParserState<'_> {
    fn step_type(&mut self, frame: HsTypeFrame) -> Result<(), ParseError> {
        match frame {
            HsTypeFrame::StartTypeFull => self.start_type_full(),
            HsTypeFrame::StartTypeConstraint => self.start_type_constraint(),
            HsTypeFrame::TypeConstraintAfterApp => self.type_constraint_after_app(),
            HsTypeFrame::StartTypeApp => {
                self.push_type(HsTypeFrame::TypeAppLoop);
                self.push_type(HsTypeFrame::StartTypeAtom);
                Ok(())
            }
            HsTypeFrame::StartTypeAtom => self.start_type_atom(),
            HsTypeFrame::FinishForallType { forall } => self.finish_forall_type(forall),
            HsTypeFrame::TypeAfterApp => self.type_after_app(),
            HsTypeFrame::BuildTypeBinary { lhs, op_node, kind } => {
                self.build_type_binary(lhs, op_node, kind)
            }
            HsTypeFrame::TypeAppLoop => self.type_app_loop(),
            HsTypeFrame::BuildTypeApply { func } => self.build_type_apply(func),
            HsTypeFrame::TypeParenAfterFirst { lparen_start, form } => {
                self.type_paren_after_first(lparen_start, form)
            }
            HsTypeFrame::TypeTupleLoop { tuple, form } => self.type_tuple_loop(tuple, form),
            HsTypeFrame::TypeTupleAppend { tuple } => self.type_tuple_append(tuple),
            HsTypeFrame::FinishListType { lbrack_start } => self.finish_list_type(lbrack_start),
            HsTypeFrame::TypeListLoop { list } => self.type_list_loop(list),
            HsTypeFrame::FinishFieldModType { kind, prefix_start } => {
                self.finish_field_mod_type(kind, prefix_start)
            }
            HsTypeFrame::FinishPromotedType { tick_start } => self.finish_promoted_type(tick_start),
        }
    }

    fn start_type_full(&mut self) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::KwForallUnicode
            || self.is_contextual("forall")? == HaskellFlag::Yes
        {
            return self.start_forall_type();
        }
        if self.cur().kind == HaskellLexKind::ImplicitVar
            && self.peek(1_usize).kind == HaskellLexKind::DoubleColon
        {
            let var = self.bump();
            self.advance();
            let iv = self.alloc(
                HaskellNodeKind::ImplicitVariable,
                HaskellField::Implicit,
                var.start_u32(),
                var.end_u32(),
            )?;
            let ip = self.alloc(
                HaskellNodeKind::ImplicitParameter,
                HaskellField::None,
                var.start_u32(),
                var.end_u32(),
            )?;
            self.attach(ip, iv, HaskellField::Implicit)?;
            self.push_type(HsTypeFrame::TypeAfterApp);
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs: ip,
                op_node: NO_NODE,
                kind: HaskellNodeKind::ImplicitParameter,
            });
            self.push_type(HsTypeFrame::StartTypeApp);
            return Ok(());
        }
        self.push_type(HsTypeFrame::TypeAfterApp);
        self.push_type(HsTypeFrame::StartTypeApp);
        Ok(())
    }

    fn start_type_constraint(&mut self) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::ImplicitVar
            && self.peek(1_usize).kind == HaskellLexKind::DoubleColon
        {
            let var = self.bump();
            self.advance();
            let iv = self.alloc(
                HaskellNodeKind::ImplicitVariable,
                HaskellField::Implicit,
                var.start_u32(),
                var.end_u32(),
            )?;
            let ip = self.alloc(
                HaskellNodeKind::ImplicitParameter,
                HaskellField::None,
                var.start_u32(),
                var.end_u32(),
            )?;
            self.attach(ip, iv, HaskellField::Implicit)?;
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs: ip,
                op_node: NO_NODE,
                kind: HaskellNodeKind::ImplicitParameter,
            });
            self.push_type(HsTypeFrame::StartTypeApp);
            return Ok(());
        }
        self.push_type(HsTypeFrame::TypeConstraintAfterApp);
        self.push_type(HsTypeFrame::StartTypeApp);
        Ok(())
    }

    fn start_forall_type(&mut self) -> Result<(), ParseError> {
        let kw = if self.cur().kind == HaskellLexKind::KwForallUnicode {
            self.bump()
        } else {
            self.bump_as_contextual(HaskellLexKind::KwForall)?
        };
        let forall_node = self.alloc(
            HaskellNodeKind::Forall,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        let vars_start = self.cur().start_u32();
        let qvars = self.alloc(
            HaskellNodeKind::QuantifiedVariables,
            HaskellField::Variables,
            vars_start,
            vars_start,
        )?;
        let mut has_vars = HaskellFlag::No;
        while !matches!(
            self.cur().kind,
            HaskellLexKind::Dot
                | HaskellLexKind::Arrow
                | HaskellLexKind::Eof
                | HaskellLexKind::RParen
                | HaskellLexKind::RBracket
        ) {
            if self.at_layout_boundary() == HaskellFlag::Yes {
                break;
            }
            let tok = self.cur();
            if tok.kind == HaskellLexKind::LParen {
                let open = self.cur();
                self.jump_past_delim();
                let binder = self.alloc(
                    HaskellNodeKind::TypeBinder,
                    HaskellField::None,
                    open.start_u32(),
                    self.prev_end(),
                )?;
                self.attach(qvars, binder, HaskellField::None)?;
                has_vars = HaskellFlag::Yes;
                continue;
            }
            if tok.kind == HaskellLexKind::LBrace {
                let open = self.cur();
                self.jump_past_delim();
                let binder = self.alloc(
                    HaskellNodeKind::Inferred,
                    HaskellField::None,
                    open.start_u32(),
                    self.prev_end(),
                )?;
                self.attach(qvars, binder, HaskellField::None)?;
                has_vars = HaskellFlag::Yes;
                continue;
            }
            if tok.kind == HaskellLexKind::At {
                let at_tok = self.bump();
                if self.cur().kind == HaskellLexKind::VarId {
                    let var_tok = self.bump();
                    let inv = self.alloc(
                        HaskellNodeKind::Invisible,
                        HaskellField::None,
                        at_tok.start_u32(),
                        var_tok.end_u32(),
                    )?;
                    self.attach(qvars, inv, HaskellField::None)?;
                    has_vars = HaskellFlag::Yes;
                }
                continue;
            }
            let id_tok = self.bump();
            let var_node = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                id_tok.start_u32(),
                id_tok.end_u32(),
            )?;
            self.attach(qvars, var_node, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
        }
        if has_vars == HaskellFlag::Yes {
            self.attach(forall_node, qvars, HaskellField::Variables)?;
        }
        if matches!(self.cur().kind, HaskellLexKind::Dot | HaskellLexKind::Arrow) {
            self.advance();
        }
        self.push_type(HsTypeFrame::FinishForallType {
            forall: forall_node,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn finish_forall_type(&mut self, forall: u32) -> Result<(), ParseError> {
        let body = self.take_result()?;
        self.attach(forall, body, HaskellField::Type)?;
        self.result = HsOptionalIdx::At(forall);
        Ok(())
    }

    fn type_after_app(&mut self) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::Yes {
            self.result = HsOptionalIdx::At(lhs);
            return Ok(());
        }
        let tok = self.cur();
        if tok.kind == HaskellLexKind::FatArrow {
            self.advance();
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node: NO_NODE,
                kind: HaskellNodeKind::Context,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::Arrow {
            self.advance();
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node: NO_NODE,
                kind: HaskellNodeKind::Function,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::VarSym
            && self.tok_text(tok)? == "%"
            && self.peek(2_usize).kind == HaskellLexKind::Arrow
        {
            self.advance();
            self.advance();
            self.advance();
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node: NO_NODE,
                kind: HaskellNodeKind::LinearFunction,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        if self.is_type_infix_op() == HaskellFlag::Yes {
            let op_node = self.parse_type_infix_op()?;
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node,
                kind: HaskellNodeKind::Infix,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        if tok.kind == HaskellLexKind::DoubleColon {
            self.advance();
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node: NO_NODE,
                kind: HaskellNodeKind::Annotated,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        self.result = HsOptionalIdx::At(lhs);
        Ok(())
    }

    fn type_constraint_after_app(&mut self) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        if self.at_layout_boundary() == HaskellFlag::Yes {
            self.result = HsOptionalIdx::At(lhs);
            return Ok(());
        }
        if self.is_type_infix_op() == HaskellFlag::Yes {
            let op_node = self.parse_type_infix_op()?;
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node,
                kind: HaskellNodeKind::Infix,
            });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::DoubleColon {
            self.advance();
            self.push_type(HsTypeFrame::BuildTypeBinary {
                lhs,
                op_node: NO_NODE,
                kind: HaskellNodeKind::Annotated,
            });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }
        self.result = HsOptionalIdx::At(lhs);
        Ok(())
    }

    fn build_type_binary(
        &mut self,
        lhs: u32,
        op_node: u32,
        kind: HaskellNodeKind,
    ) -> Result<(), ParseError> {
        let rhs = self.take_result()?;
        if kind == HaskellNodeKind::ImplicitParameter {
            self.attach(lhs, rhs, HaskellField::Type)?;
            self.result = HsOptionalIdx::At(lhs);
            return Ok(());
        }
        let (start, _) = draft_span(self.draft, lhs)?;
        let (_, end) = draft_span(self.draft, rhs)?;
        let node = self.alloc(kind, HaskellField::None, start, end)?;
        if kind == HaskellNodeKind::Context {
            self.attach(node, lhs, HaskellField::Context)?;
            self.attach(node, rhs, HaskellField::Type)?;
        } else if matches!(
            kind,
            HaskellNodeKind::Function | HaskellNodeKind::LinearFunction
        ) {
            self.attach(node, lhs, HaskellField::Parameter)?;
            self.attach(node, rhs, HaskellField::Result)?;
        } else if kind == HaskellNodeKind::Infix {
            self.attach(node, lhs, HaskellField::LeftOperand)?;
            if op_node != NO_NODE {
                self.attach(node, op_node, HaskellField::Operator)?;
            }
            self.attach(node, rhs, HaskellField::RightOperand)?;
        } else if kind == HaskellNodeKind::Annotated {
            self.attach(node, lhs, HaskellField::Type)?;
            self.attach(node, rhs, HaskellField::Kind)?;
        } else {
            self.attach(node, lhs, HaskellField::None)?;
            self.attach(node, rhs, HaskellField::None)?;
        }
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn can_start_type_atom(&self) -> Result<HaskellFlag, ParseError> {
        if self.at_layout_boundary() == HaskellFlag::Yes {
            return Ok(HaskellFlag::No);
        }
        let tok = self.cur();
        if tok.kind == HaskellLexKind::VarId {
            if matches!(self.tok_text(tok)?, "via" | "stock" | "anyclass" | "forall") {
                return Ok(HaskellFlag::No);
            }
            return Ok(HaskellFlag::Yes);
        }
        if matches!(
            tok.kind,
            HaskellLexKind::ConId
                | HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LUnboxed
                | HaskellLexKind::Underscore
                | HaskellLexKind::IntLit
                | HaskellLexKind::StringLit
                | HaskellLexKind::CharLit
                | HaskellLexKind::StarUnicode
                | HaskellLexKind::Quasiquote
                | HaskellLexKind::ThQuote
                | HaskellLexKind::At
        ) {
            return Ok(HaskellFlag::Yes);
        }
        if tok.kind == HaskellLexKind::Dollar
            && tok.no_space_before() == HaskellFlag::No
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::LParen | HaskellLexKind::VarId | HaskellLexKind::ConId
            )
        {
            return Ok(HaskellFlag::Yes);
        }
        if tok.kind == HaskellLexKind::Tick {
            if matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::ConSym | HaskellLexKind::VarSym
            ) {
                return Ok(HaskellFlag::No);
            }
            return Ok(HaskellFlag::Yes);
        }
        if tok.kind == HaskellLexKind::VarSym && self.tok_text(tok)? == "*" {
            return Ok(HaskellFlag::Yes);
        }
        if matches!(tok.kind, HaskellLexKind::Bang | HaskellLexKind::Tilde)
            && tok.no_space_before() == HaskellFlag::No
        {
            let next = self.peek(1_usize);
            if next.no_space_before() == HaskellFlag::Yes
                && matches!(
                    next.kind,
                    HaskellLexKind::VarId
                        | HaskellLexKind::ConId
                        | HaskellLexKind::LParen
                        | HaskellLexKind::LBracket
                        | HaskellLexKind::LUnboxed
                        | HaskellLexKind::Underscore
                )
            {
                return Ok(HaskellFlag::Yes);
            }
        }
        Ok(HaskellFlag::No)
    }

    fn type_app_loop(&mut self) -> Result<(), ParseError> {
        let func = self.take_result()?;
        if self.can_start_type_atom()? == HaskellFlag::No {
            self.result = HsOptionalIdx::At(func);
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::At {
            self.advance();
        }
        self.push_type(HsTypeFrame::TypeAppLoop);
        self.push_type(HsTypeFrame::BuildTypeApply { func });
        self.push_type(HsTypeFrame::StartTypeAtom);
        Ok(())
    }

    fn build_type_apply(&mut self, func: u32) -> Result<(), ParseError> {
        let arg = self.take_result()?;
        let (start, _) = draft_span(self.draft, func)?;
        let (_, end) = draft_span(self.draft, arg)?;
        let app = self.alloc(HaskellNodeKind::Apply, HaskellField::None, start, end)?;
        self.attach(app, func, HaskellField::Function)?;
        self.attach(app, arg, HaskellField::Argument)?;
        self.result = HsOptionalIdx::At(app);
        Ok(())
    }

    fn is_type_infix_op(&self) -> HaskellFlag {
        let tok = self.cur();
        if matches!(
            tok.kind,
            HaskellLexKind::VarSym
                | HaskellLexKind::ConSym
                | HaskellLexKind::Tilde
                | HaskellLexKind::Backtick
                | HaskellLexKind::Minus
                | HaskellLexKind::Dollar
        ) {
            return HaskellFlag::Yes;
        }
        if tok.kind == HaskellLexKind::Tick
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::ConSym | HaskellLexKind::VarSym
            )
        {
            return HaskellFlag::Yes;
        }
        let qual_cnt = self.count_qual_prefix_at(self.pos);
        if qual_cnt > 0_usize {
            let final_tok = self.tok_at(self.pos.saturating_add(qual_cnt.saturating_mul(2_usize)));
            if matches!(
                final_tok.kind,
                HaskellLexKind::VarSym | HaskellLexKind::ConSym | HaskellLexKind::Tilde
            ) {
                return HaskellFlag::Yes;
            }
        }
        HaskellFlag::No
    }

    fn parse_type_infix_op(&mut self) -> Result<u32, ParseError> {
        if self.cur().kind == HaskellLexKind::Tick {
            let tick = self.bump();
            let inner = self.parse_infix_op(HaskellField::None)?;
            let (_, end) = draft_span(self.draft, inner)?;
            let prom = self.alloc(
                HaskellNodeKind::Promoted,
                HaskellField::Operator,
                tick.start_u32(),
                end,
            )?;
            self.attach(prom, inner, HaskellField::None)?;
            return Ok(prom);
        }
        self.parse_infix_op(HaskellField::Operator)
    }
}
