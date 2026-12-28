//! Strictly iterative record, prefix, infix ADT constructor and `deriving` clause parser (`NP-04`, `NP-18`).

use crate::arena::{draft_span, expand_end};
use crate::decl_data::HsDeclDataStep as _;
use crate::fields::HaskellField;
use crate::frames::{HsDeclFrame, HsTypeFrame};
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsDeclDataConStep`.
pub(crate) trait HsDeclDataConStep {
    /// Start parsing one ADT/newtype constructor (optional `forall`, optional `Context =>`, then record/prefix/infix body).
    fn start_one_data_constructor(&mut self, dc: u32) -> Result<(), ParseError>;
    /// Attach one parsed existential context constraint to `dc` and expect `=>`.
    fn data_con_attach_constraint(&mut self, dc: u32) -> Result<(), ParseError>;
    /// Dispatch record, prefix, or infix body of `dc` after optional `forall`/`Context =>`.
    fn data_con_body(&mut self, dc: u32) -> Result<(), ParseError>;
    /// Start parsing a record ADT constructor `Con { ... }` attached to `dc`.
    fn start_record_data_con(&mut self, dc: u32) -> Result<(), ParseError>;
    /// Start parsing a prefix ADT constructor `Con arg1 arg2` or `(:+:) arg1 arg2` attached to `dc`.
    fn start_prefix_data_con(
        &mut self,
        dc: u32,
        is_prefix_sym: HaskellFlag,
    ) -> Result<(), ParseError>;
    /// Iteratively parse record fields `name1, name2 :: Type` inside `Con { ... }` (`NP-04`).
    fn record_con_fields_loop(&mut self, rec: u32, fields: u32) -> Result<(), ParseError>;
    /// Attach parsed field type to `FieldDecl` (`NP-04`).
    fn record_con_field_after_type(&mut self, field_decl: u32) -> Result<(), ParseError>;
    /// Iteratively parse positional argument types of a prefix ADT constructor (`NP-04`).
    fn prefix_con_args_loop(&mut self, prefix: u32) -> Result<(), ParseError>;
    /// Attach one parsed positional argument type to `Prefix` (`NP-04`).
    fn prefix_con_append_arg(&mut self, prefix: u32) -> Result<(), ParseError>;
    /// After LHS type operand of an infix constructor `T1 :+: T2`, parse constructor op and RHS type (`NP-04`).
    fn infix_con_after_lhs(&mut self, inf: u32) -> Result<(), ParseError>;
    /// Attach RHS type operand to `Infix` constructor (`NP-04`).
    fn infix_con_after_rhs(&mut self, inf: u32) -> Result<(), ParseError>;
    /// Check if an infix constructor operator (`ConSym` or backtick `` `Con` ``) appears at depth 0 before `|`/`deriving`.
    fn is_infix_data_con_here(&self) -> HaskellFlag;
    /// Iteratively parse zero or more `deriving [stock|newtype|anyclass] (C1, C2) [via T]` clauses on `decl`.
    fn deriving_loop(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Attach parsed derived classes to `Deriving` and check for optional `via <Type>`.
    fn deriving_after_classes(&mut self, decl: u32, der: u32) -> Result<(), ParseError>;
    /// Attach parsed `via` target type to `Via`, attach `Via` to `Deriving`, and continue `DerivingLoop`.
    fn deriving_after_via(&mut self, decl: u32, der: u32, via: u32) -> Result<(), ParseError>;
    /// Check if `=>` appears before `|`, `deriving`, `;`, or layout boundary inside a data constructor.
    fn has_top_level_fat_arrow_in_con(&self) -> HaskellFlag;
    /// Parse one or more comma-separated GADT constructor names before `::`.
    fn parse_gadt_con_names(&mut self, gc: u32) -> Result<(), ParseError>;
    /// Check if `=>` appears before `{`, `->`, `;`, or `}` in a GADT record constructor.
    fn has_top_level_fat_arrow_before_brace(&self) -> HaskellFlag;
}

impl HsDeclDataConStep for HsParserState<'_> {
    fn start_one_data_constructor(&mut self, dc: u32) -> Result<(), ParseError> {
        self.parse_optional_decl_forall(dc)?;
        if self.has_top_level_fat_arrow_in_con() == HaskellFlag::Yes {
            self.push_decl(HsDeclFrame::DataConBody { dc });
            self.push_decl(HsDeclFrame::DataConAttachConstraint { dc });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }
        self.data_con_body(dc)
    }

    fn data_con_attach_constraint(&mut self, dc: u32) -> Result<(), ParseError> {
        let constraint = self.take_result()?;
        let (c_start, _) = draft_span(self.draft, constraint)?;
        let arrow = self.expect(HaskellLexKind::FatArrow)?;
        let ctx = self.alloc(
            HaskellNodeKind::Context,
            HaskellField::Context,
            c_start,
            arrow.end_u32(),
        )?;
        self.attach(ctx, constraint, HaskellField::Constraint)?;
        self.attach(dc, ctx, HaskellField::Context)
    }

    fn data_con_body(&mut self, dc: u32) -> Result<(), ParseError> {
        self.parse_optional_decl_forall(dc)?;
        if self.has_top_level_fat_arrow_in_con() == HaskellFlag::Yes {
            self.push_decl(HsDeclFrame::DataConBody { dc });
            self.push_decl(HsDeclFrame::DataConAttachConstraint { dc });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }

        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }

        // GADT record constructor body continuing after existential `Context =>`
        if self.cur().kind == HaskellLexKind::LBrace {
            let open = self.bump();
            let rec = self.alloc(
                HaskellNodeKind::Record,
                HaskellField::Fields,
                open.start_u32(),
                open.end_u32(),
            )?;
            let fields = self.alloc(
                HaskellNodeKind::Fields,
                HaskellField::Fields,
                open.start_u32(),
                open.end_u32(),
            )?;
            self.attach(rec, fields, HaskellField::Fields)?;
            self.attach(dc, rec, HaskellField::Fields)?;
            self.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::ConId
            && self.peek(1_usize).kind == HaskellLexKind::LBrace
        {
            return self.start_record_data_con(dc);
        }

        let is_prefix_sym = if self.cur().kind == HaskellLexKind::LParen
            && self.peek(1_usize).kind == HaskellLexKind::ConSym
            && self.peek(2_usize).kind == HaskellLexKind::RParen
        {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        };
        if (self.cur().kind == HaskellLexKind::ConId || is_prefix_sym == HaskellFlag::Yes)
            && self.is_infix_data_con_here() == HaskellFlag::No
        {
            return self.start_prefix_data_con(dc, is_prefix_sym);
        }

        let inf_start = self.cur().start_u32();
        let inf = self.alloc(
            HaskellNodeKind::Infix,
            HaskellField::Constructor,
            inf_start,
            inf_start,
        )?;
        self.attach(dc, inf, HaskellField::Constructor)?;
        self.push_decl(HsDeclFrame::InfixConAfterLhs { inf });
        self.push_type(HsTypeFrame::StartTypeApp);
        Ok(())
    }

    fn start_record_data_con(&mut self, dc: u32) -> Result<(), ParseError> {
        let con_tok = self.bump();
        let con_node = self.alloc(
            HaskellNodeKind::Constructor,
            HaskellField::Name,
            con_tok.start_u32(),
            con_tok.end_u32(),
        )?;
        let open = self.expect(HaskellLexKind::LBrace)?;
        let rec = self.alloc(
            HaskellNodeKind::Record,
            HaskellField::Constructor,
            con_tok.start_u32(),
            open.end_u32(),
        )?;
        self.attach(rec, con_node, HaskellField::Name)?;
        let fields = self.alloc(
            HaskellNodeKind::Fields,
            HaskellField::Fields,
            open.start_u32(),
            open.end_u32(),
        )?;
        self.attach(rec, fields, HaskellField::Fields)?;
        self.attach(dc, rec, HaskellField::Constructor)?;
        self.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
        Ok(())
    }

    fn start_prefix_data_con(
        &mut self,
        dc: u32,
        is_prefix_sym: HaskellFlag,
    ) -> Result<(), ParseError> {
        let start = self.cur().start_u32();
        let con_node = if is_prefix_sym == HaskellFlag::Yes {
            let open = self.bump();
            let op = self.parse_infix_op(HaskellField::None)?;
            let close = self.expect(HaskellLexKind::RParen)?;
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                HaskellField::Name,
                open.start_u32(),
                close.end_u32(),
            )?;
            self.attach(pid, op, HaskellField::None)?;
            pid
        } else {
            let con_tok = self.bump();
            self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                con_tok.start_u32(),
                con_tok.end_u32(),
            )?
        };
        let (_, con_end) = draft_span(self.draft, con_node)?;
        let prefix = self.alloc(
            HaskellNodeKind::Prefix,
            HaskellField::Constructor,
            start,
            con_end,
        )?;
        self.attach(prefix, con_node, HaskellField::Name)?;
        self.attach(dc, prefix, HaskellField::Constructor)?;
        self.push_decl(HsDeclFrame::PrefixConArgsLoop { prefix });
        Ok(())
    }

    fn record_con_fields_loop(&mut self, rec: u32, fields: u32) -> Result<(), ParseError> {
        while matches!(
            self.cur().kind,
            HaskellLexKind::Comma | HaskellLexKind::Pragma
        ) {
            self.advance();
        }
        if self.cur().kind == HaskellLexKind::RBrace {
            let close = self.bump();
            expand_end(self.draft, fields, close.end_u32())?;
            expand_end(self.draft, rec, close.end_u32())?;
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Eof {
            return Err(self.error_here());
        }

        let fd_start = self.cur().start_u32();
        let field_decl = self.alloc(
            HaskellNodeKind::FieldDecl,
            HaskellField::RecordSlot,
            fd_start,
            fd_start,
        )?;
        self.attach(fields, field_decl, HaskellField::RecordSlot)?;

        // Parse one or more comma-separated field names (`a, b :: Type`).
        loop {
            if self.cur().kind == HaskellLexKind::VarId {
                let nt = self.bump();
                let var = self.alloc(
                    HaskellNodeKind::Variable,
                    HaskellField::Name,
                    nt.start_u32(),
                    nt.end_u32(),
                )?;
                self.attach(field_decl, var, HaskellField::Name)?;
            } else if self.cur().kind == HaskellLexKind::LParen {
                let open = self.bump();
                let op = self.parse_infix_op(HaskellField::None)?;
                let close = self.expect(HaskellLexKind::RParen)?;
                let pid = self.alloc(
                    HaskellNodeKind::PrefixId,
                    HaskellField::Name,
                    open.start_u32(),
                    close.end_u32(),
                )?;
                self.attach(pid, op, HaskellField::None)?;
                self.attach(field_decl, pid, HaskellField::Name)?;
            } else {
                return Err(self.error_here());
            }
            if self.cur().kind == HaskellLexKind::Comma {
                self.advance();
                continue;
            }
            break;
        }

        self.expect_token(HaskellLexKind::DoubleColon)?;
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        self.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
        self.push_decl(HsDeclFrame::RecordConFieldAfterType { field_decl });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn record_con_field_after_type(&mut self, field_decl: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(field_decl, ty, HaskellField::Type)
    }

    fn prefix_con_args_loop(&mut self, prefix: u32) -> Result<(), ParseError> {
        while self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::Pragma
        {
            self.advance();
        }
        if self.at_layout_boundary() == HaskellFlag::Yes
            || matches!(
                self.cur().kind,
                HaskellLexKind::Pipe
                    | HaskellLexKind::KwDeriving
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            )
        {
            return Ok(());
        }
        self.push_decl(HsDeclFrame::PrefixConArgsLoop { prefix });
        self.push_decl(HsDeclFrame::PrefixConAppendArg { prefix });
        self.push_type(HsTypeFrame::StartTypeAtom);
        Ok(())
    }

    fn prefix_con_append_arg(&mut self, prefix: u32) -> Result<(), ParseError> {
        let arg_ty = self.take_result()?;
        self.attach(prefix, arg_ty, HaskellField::RecordSlot)
    }

    fn infix_con_after_lhs(&mut self, inf: u32) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        self.attach(inf, lhs, HaskellField::LeftOperand)?;
        let op = if self.cur().kind == HaskellLexKind::ConSym
            || self.cur().kind == HaskellLexKind::Backtick
            || self.count_qual_prefix_at(self.pos) > 0_usize
        {
            self.parse_infix_op(HaskellField::Operator)?
        } else {
            return Err(self.error_here());
        };
        self.attach(inf, op, HaskellField::Operator)?;
        while self.cur().kind == HaskellLexKind::Pragma {
            self.advance();
        }
        self.push_decl(HsDeclFrame::InfixConAfterRhs { inf });
        self.push_type(HsTypeFrame::StartTypeApp);
        Ok(())
    }

    fn infix_con_after_rhs(&mut self, inf: u32) -> Result<(), ParseError> {
        let rhs = self.take_result()?;
        self.attach(inf, rhs, HaskellField::RightOperand)
    }

    fn is_infix_data_con_here(&self) -> HaskellFlag {
        let mut idx = self.pos.saturating_add(1_usize);
        if self.cur().kind == HaskellLexKind::LParen {
            idx = self.skip_delim_at(self.pos);
        }
        let col = self.active_implicit_col();
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if col > 0_u32 && tok.is_line_start() == HaskellFlag::Yes && tok.col <= col {
                return HaskellFlag::No;
            }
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
            if matches!(tok.kind, HaskellLexKind::ConSym | HaskellLexKind::Backtick) {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Pipe
                    | HaskellLexKind::KwDeriving
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn deriving_loop(&mut self, decl: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::Yes
            || self.cur().kind != HaskellLexKind::KwDeriving
        {
            return Ok(());
        }
        let kw = self.bump();
        let der = self.alloc(
            HaskellNodeKind::Deriving,
            HaskellField::Deriving,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        self.attach(decl, der, HaskellField::Deriving)?;
        if self.cur().kind == HaskellLexKind::KwNewtype {
            let strategy = self.bump();
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(der, snode, HaskellField::Strategy)?;
        } else if self.is_contextual("stock")? == HaskellFlag::Yes {
            let strategy = self.bump_as_contextual(HaskellLexKind::KwStock)?;
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(der, snode, HaskellField::Strategy)?;
        } else if self.is_contextual("anyclass")? == HaskellFlag::Yes {
            let strategy = self.bump_as_contextual(HaskellLexKind::KwAnyclass)?;
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(der, snode, HaskellField::Strategy)?;
        } else {
            // Default strategy (no keyword).
        }
        self.push_decl(HsDeclFrame::DerivingAfterClasses { decl, der });
        self.push_type(HsTypeFrame::StartTypeAtom);
        Ok(())
    }

    fn deriving_after_classes(&mut self, decl: u32, der: u32) -> Result<(), ParseError> {
        let classes = self.take_result()?;
        self.attach(der, classes, HaskellField::Classes)?;
        if self.at_layout_boundary() == HaskellFlag::No
            && self.is_contextual("via")? == HaskellFlag::Yes
        {
            let via_kw = self.bump_as_contextual(HaskellLexKind::KwVia)?;
            let via = self.alloc(
                HaskellNodeKind::Via,
                HaskellField::Via,
                via_kw.start_u32(),
                via_kw.end_u32(),
            )?;
            self.attach(der, via, HaskellField::Via)?;
            self.push_decl(HsDeclFrame::DerivingAfterVia { decl, der, via });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        let (_, der_end) = draft_span(self.draft, der)?;
        expand_end(self.draft, decl, der_end)?;
        self.push_decl(HsDeclFrame::DerivingLoop { decl });
        Ok(())
    }

    fn deriving_after_via(&mut self, decl: u32, der: u32, via: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(via, ty, HaskellField::Type)?;
        let (_, via_end) = draft_span(self.draft, via)?;
        expand_end(self.draft, der, via_end)?;
        expand_end(self.draft, decl, via_end)?;
        self.push_decl(HsDeclFrame::DerivingLoop { decl });
        Ok(())
    }

    fn has_top_level_fat_arrow_in_con(&self) -> HaskellFlag {
        let mut idx = self.pos;
        let col = self.active_implicit_col();
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if idx > self.pos
                && col > 0_u32
                && tok.is_line_start() == HaskellFlag::Yes
                && tok.col <= col
            {
                return HaskellFlag::No;
            }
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
            if tok.kind == HaskellLexKind::FatArrow {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Pipe
                    | HaskellLexKind::KwDeriving
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn parse_gadt_con_names(&mut self, gc: u32) -> Result<(), ParseError> {
        loop {
            if self.cur().kind == HaskellLexKind::ConId {
                let tok = self.bump();
                let node = self.alloc(
                    HaskellNodeKind::Constructor,
                    HaskellField::Name,
                    tok.start_u32(),
                    tok.end_u32(),
                )?;
                self.attach(gc, node, HaskellField::Name)?;
            } else if self.cur().kind == HaskellLexKind::LParen {
                let open = self.bump();
                let op = self.parse_infix_op(HaskellField::None)?;
                let close = self.expect(HaskellLexKind::RParen)?;
                let pid = self.alloc(
                    HaskellNodeKind::PrefixId,
                    HaskellField::Name,
                    open.start_u32(),
                    close.end_u32(),
                )?;
                self.attach(pid, op, HaskellField::None)?;
                self.attach(gc, pid, HaskellField::Name)?;
            } else {
                return Err(self.error_here());
            }
            if self.cur().kind == HaskellLexKind::Comma {
                self.advance();
                continue;
            }
            break;
        }
        Ok(())
    }

    fn has_top_level_fat_arrow_before_brace(&self) -> HaskellFlag {
        let mut idx = self.pos;
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if matches!(
                tok.kind,
                HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LUnboxed
            ) {
                idx = self.skip_delim_at(idx);
                continue;
            }
            if tok.kind == HaskellLexKind::FatArrow {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::LBrace
                    | HaskellLexKind::Arrow
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }
}
