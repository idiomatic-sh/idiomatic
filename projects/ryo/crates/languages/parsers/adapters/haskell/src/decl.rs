//! Strictly iterative value/binding/function/signature declaration parser (zero recursion).

use crate::arena::{HsOptionalIdx, append_child, checked_u32, draft_span, expand_end};
use crate::decl_data::HsDeclDataStep as _;
use crate::decl_data_con::HsDeclDataConStep as _;
use crate::decl_header::HsDeclHeaderStep as _;
use crate::decl_match::HsDeclMatchStep as _;
use crate::decl_special::HsDeclSpecialStep as _;
use crate::decl_types::HsDeclTypesStep as _;
use crate::fields::HaskellField;
use crate::frames::{
    HsDeclFrame, HsDeclPlacement, HsExprFrame, HsFuncHeadStage, HsMatchDelim, HsModuleLayoutState,
    HsParenContext, HsPatFrame, HsTypeFrame,
};
use crate::lex_tokens::HaskellLexKind;
use crate::pat::HsPatStep as _;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{NO_NODE, ParseError};

/// Classification of the leading separator found at depth 0 of a non-keyword declaration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HsDeclHeadKind {
    /// Type signature (`ident (, ident)* :: type`).
    Signature,
    /// Value binding or function equation (`lhs = rhs` or `lhs | guards = rhs`).
    ValueOrFunc {
        /// Token index of the `=` or `|` separator.
        sep_idx: usize,
    },
    /// No `::`, `=`, or `|` before layout boundary / `;` — valid top-level TH splice if top-level.
    SpliceOrError,
}

/// Crate-private iterative step methods for `HsDeclStep`.
pub(crate) trait HsDeclStep {
    /// Dispatch one module/declaration-related `HsDeclFrame`.
    fn step_decl(&mut self, frame: HsDeclFrame) -> Result<(), ParseError>;
    /// Loop top-level declarations inside `HaskellNodeKind::Declarations` until EOF or closing `}`.
    fn module_decls_loop(
        &mut self,
        decls: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError>;
    /// Loop declarations inside `LocalBinds`, `ClassDeclarations`, or `InstanceDeclarations`.
    fn decl_block_loop(
        &mut self,
        container: u32,
        child_field: HaskellField,
        placement: HsDeclPlacement,
    ) -> Result<(), ParseError>;
    /// Scan ahead at depth 0 within the current declaration to classify `Signature`, `Function`/`Bind`, or `TopSplice`.
    fn classify_decl_head(&self) -> HsDeclHeadKind;
    /// Parse one Haskell declaration and append it to `parent` with `child_field`.
    fn start_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        placement: HsDeclPlacement,
    ) -> Result<(), ParseError>;
    /// Whether `self.pos` can start a bare top-level Template Haskell splice (e.g. `makeLenses ''Foo`).
    fn can_start_top_splice(&self) -> HaskellFlag;
    /// Finalize `HaskellNodeKind::TopSplice` after its expression completes.
    fn finish_top_splice(&mut self, splice: u32) -> Result<(), ParseError>;
    /// Parse `foo :: Type` or `foo, bar :: Type` into `HaskellNodeKind::Signature`.
    fn parse_signature_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Attach parsed type to `HaskellNodeKind::Signature`.
    fn decl_after_sig_type(&mut self, sig: u32) -> Result<(), ParseError>;
    /// Check if `start_idx..sep_idx` has a top-level infix variable operator (`a +++ b = ...` or ``a `f` b = ...``).
    fn find_infix_func_op(&self, start_idx: usize, sep_idx: usize) -> HsOptionalIdx;
    /// Parse a value `HaskellNodeKind::Bind` (`x = e`, `(a, b) = p`) or `HaskellNodeKind::Function` (`f p1 p2 = e`, `a +++ b = e`).
    fn parse_value_or_func_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        sep_idx: usize,
    ) -> Result<(), ParseError>;
    /// Parse a zero-pattern `x = rhs` or `?cfg = rhs` binding.
    fn parse_simple_var_bind(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Parse parenthesized prefix operator bind `(+) = ...` or function `(+) x y = ...`.
    fn parse_prefix_op_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        start_idx: usize,
        sep_idx: usize,
    ) -> Result<(), ParseError>;
    /// Check if `(` at `open_idx` wraps a single prefix operator `(+)` / `(-)`.
    fn is_prefix_op_paren(&self, open_idx: usize) -> HaskellFlag;
    /// Loop function parameter patterns until `=` or `|` (also handles infix function operator between 1st and 2nd param).
    fn func_patterns_loop(
        &mut self,
        func: u32,
        pats: u32,
        stage: HsFuncHeadStage,
    ) -> Result<(), ParseError>;
    /// Attach parsed LHS pattern directly to an infix `Function` before its operator `Name` (preserves monotonic spans).
    fn func_attach_lhs_pat(&mut self, func: u32) -> Result<(), ParseError>;
    /// Append one parameter pattern to `Function`'s `Patterns`.
    fn func_append_pat(&mut self, pats: u32) -> Result<(), ParseError>;
    /// Attach LHS pattern to `HaskellNodeKind::Bind`, then parse matches and optional `where`.
    fn bind_after_lhs_pat(&mut self, bind: u32) -> Result<(), ParseError>;
}

impl HsDeclStep for HsParserState<'_> {
    fn step_decl(&mut self, frame: HsDeclFrame) -> Result<(), ParseError> {
        match frame {
            HsDeclFrame::ModuleRoot { root } => self.module_root(root),
            HsDeclFrame::ModuleImportsLoop {
                root,
                imports,
                layout_state,
            } => self.module_imports_loop(root, imports, layout_state),
            HsDeclFrame::ModuleDeclsLoop {
                decls,
                layout_state,
            } => self.module_decls_loop(decls, layout_state),
            HsDeclFrame::StartDecl {
                parent,
                child_field,
                placement,
            } => self.start_decl(parent, child_field, placement),
            HsDeclFrame::DeclBlockLoop {
                container,
                child_field,
                placement,
            } => self.decl_block_loop(container, child_field, placement),
            HsDeclFrame::DeclAfterSigType { sig } => self.decl_after_sig_type(sig),
            HsDeclFrame::FuncPatternsLoop { func, pats, stage } => {
                self.func_patterns_loop(func, pats, stage)
            }
            HsDeclFrame::FuncAttachLhsPat { func } => self.func_attach_lhs_pat(func),
            HsDeclFrame::FuncAppendPat { pats } => self.func_append_pat(pats),
            HsDeclFrame::BindAfterLhsPat { bind } => self.bind_after_lhs_pat(bind),
            HsDeclFrame::MatchesAndWhere { owner, delim } => self.matches_and_where(owner, delim),
            HsDeclFrame::MatchBranchLoop { owner, delim } => self.match_branch_loop(owner, delim),
            HsDeclFrame::GuardsLoop {
                guards,
                match_node,
                delim,
            } => self.guards_loop(guards, match_node, delim),
            HsDeclFrame::PatGuardAfterPat { guards, pat_guard } => {
                self.pat_guard_after_pat(guards, pat_guard)
            }
            HsDeclFrame::GuardItemDone { guards, pat_guard } => {
                self.guard_item_done(guards, pat_guard)
            }
            HsDeclFrame::MatchAfterRhs { match_node, owner } => {
                self.match_after_rhs(match_node, owner)
            }
            HsDeclFrame::OptionalWhere { owner } => self.optional_where(owner),
            HsDeclFrame::FinishWhere { owner, binds } => self.finish_where(owner, binds),
            HsDeclFrame::FinishTopSplice { splice } => self.finish_top_splice(splice),
            HsDeclFrame::FinishTypeSynonym { syn } => self.finish_type_synonym(syn),
            HsDeclFrame::FinishBlockDecl { decl, body } => self.finish_block_decl(decl, body),
            HsDeclFrame::AttachDeclType { decl, field } => self.attach_decl_type(decl, field),
            HsDeclFrame::DataHeadAfterContext { decl, is_newtype } => {
                self.data_head_after_context(decl, is_newtype)
            }
            HsDeclFrame::DataHeadAttachConstraint { decl } => {
                self.data_head_attach_constraint(decl)
            }
            HsDeclFrame::DataConLoop { decl, cons } => self.data_con_loop(decl, cons),
            HsDeclFrame::DataConAfterOne { decl, cons } => self.data_con_after_one(decl, cons),
            HsDeclFrame::FinishNewtypeCon { decl } => self.finish_newtype_con(decl),
            HsDeclFrame::DataConAttachConstraint { dc } => self.data_con_attach_constraint(dc),
            HsDeclFrame::DataConBody { dc } => self.data_con_body(dc),
            HsDeclFrame::RecordConFieldsLoop { rec, fields } => {
                self.record_con_fields_loop(rec, fields)
            }
            HsDeclFrame::RecordConFieldAfterType { field_decl } => {
                self.record_con_field_after_type(field_decl)
            }
            HsDeclFrame::PrefixConArgsLoop { prefix } => self.prefix_con_args_loop(prefix),
            HsDeclFrame::PrefixConAppendArg { prefix } => self.prefix_con_append_arg(prefix),
            HsDeclFrame::InfixConAfterLhs { inf } => self.infix_con_after_lhs(inf),
            HsDeclFrame::InfixConAfterRhs { inf } => self.infix_con_after_rhs(inf),
            HsDeclFrame::GadtConsLoop { decl, gcons } => self.gadt_cons_loop(decl, gcons),
            HsDeclFrame::GadtRecordAfterFields { gc } => self.gadt_record_after_fields(gc),
            HsDeclFrame::DerivingLoop { decl } => self.deriving_loop(decl),
            HsDeclFrame::DerivingAfterClasses { decl, der } => {
                self.deriving_after_classes(decl, der)
            }
            HsDeclFrame::DerivingAfterVia { decl, der, via } => {
                self.deriving_after_via(decl, der, via)
            }
            HsDeclFrame::TypeInstanceAfterLhs { node } => self.type_instance_after_lhs(node),
            HsDeclFrame::TypeFamilyEqsLoop { node, eqs } => self.type_family_eqs_loop(node, eqs),
            HsDeclFrame::TypeFamilyEqAfterLhs { eq } => self.type_family_eq_after_lhs(eq),
            HsDeclFrame::ClassOrInstContextLoop { decl, kind } => {
                self.class_or_inst_context_loop(decl, kind)
            }
            HsDeclFrame::ClassOrInstAfterConstraint { decl, kind } => {
                self.class_or_inst_after_constraint(decl, kind)
            }
            HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind } => {
                self.class_or_inst_head_args_loop(decl, kind)
            }
            HsDeclFrame::DefaultTypesLoop { decl } => self.default_types_loop(decl),
            HsDeclFrame::StandaloneDerivingAfterVia { decl, via } => {
                self.standalone_deriving_after_via(decl, via)
            }
            HsDeclFrame::ForeignAfterType { decl, sig } => self.foreign_after_type(decl, sig),
        }
    }

    fn module_decls_loop(
        &mut self,
        decls: u32,
        layout_state: HsModuleLayoutState,
    ) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            if layout_state == HsModuleLayoutState::Open {
                let end = self.close_layout()?;
                expand_end(self.draft, decls, end)?;
            }
            return Ok(());
        }
        self.push_decl(HsDeclFrame::ModuleDeclsLoop {
            decls,
            layout_state,
        });
        self.push_decl(HsDeclFrame::StartDecl {
            parent: decls,
            child_field: HaskellField::None,
            placement: HsDeclPlacement::TopLevel,
        });
        Ok(())
    }

    fn decl_block_loop(
        &mut self,
        container: u32,
        child_field: HaskellField,
        placement: HsDeclPlacement,
    ) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            let end = self.close_layout()?;
            expand_end(self.draft, container, end)?;
            return Ok(());
        }
        self.push_decl(HsDeclFrame::DeclBlockLoop {
            container,
            child_field,
            placement,
        });
        self.push_decl(HsDeclFrame::StartDecl {
            parent: container,
            child_field,
            placement,
        });
        Ok(())
    }

    fn classify_decl_head(&self) -> HsDeclHeadKind {
        let col = self.active_implicit_col();
        let mut idx = self.pos;
        let mut saw_double_colon = HaskellFlag::No;
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if idx > self.pos
                && col > 0_u32
                && tok.is_line_start() == HaskellFlag::Yes
                && tok.col <= col
            {
                break;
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
            if tok.kind == HaskellLexKind::DoubleColon {
                saw_double_colon = HaskellFlag::Yes;
            } else if matches!(tok.kind, HaskellLexKind::Equals | HaskellLexKind::Pipe) {
                return HsDeclHeadKind::ValueOrFunc { sep_idx: idx };
            } else if matches!(
                tok.kind,
                HaskellLexKind::Semicolon
                    | HaskellLexKind::Eof
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::KwIn
            ) {
                break;
            } else {
                // Continue scanning LHS tokens.
            }
            idx = idx.saturating_add(1_usize);
        }
        if saw_double_colon == HaskellFlag::Yes {
            HsDeclHeadKind::Signature
        } else {
            HsDeclHeadKind::SpliceOrError
        }
    }

    fn start_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        placement: HsDeclPlacement,
    ) -> Result<(), ParseError> {
        let tok = self.cur();

        if tok.kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let node = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            return append_child(self.draft, parent, node, child_field);
        }

        if matches!(
            tok.kind,
            HaskellLexKind::KwData
                | HaskellLexKind::KwNewtype
                | HaskellLexKind::KwType
                | HaskellLexKind::KwClass
                | HaskellLexKind::KwInstance
                | HaskellLexKind::KwDeriving
                | HaskellLexKind::KwDefault
                | HaskellLexKind::KwInfix
                | HaskellLexKind::KwInfixl
                | HaskellLexKind::KwInfixr
                | HaskellLexKind::KwForeign
        ) {
            return self.parse_keyword_decl(parent, child_field);
        }

        if self.is_contextual("pattern")? == HaskellFlag::Yes
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::ConId | HaskellLexKind::LParen | HaskellLexKind::VarId
            )
            && self.looks_like_pattern_synonym() == HaskellFlag::Yes
        {
            return self.parse_pattern_synonym(parent, child_field);
        }

        if placement == HsDeclPlacement::TopLevel && tok.kind == HaskellLexKind::Dollar {
            let splice = self.alloc(
                HaskellNodeKind::TopSplice,
                HaskellField::None,
                tok.start_u32(),
                tok.end_u32(),
            )?;
            append_child(self.draft, parent, splice, child_field)?;
            self.push_decl(HsDeclFrame::FinishTopSplice { splice });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }

        match self.classify_decl_head() {
            HsDeclHeadKind::Signature => self.parse_signature_decl(parent, child_field),
            HsDeclHeadKind::ValueOrFunc { sep_idx } => {
                self.parse_value_or_func_decl(parent, child_field, sep_idx)
            }
            HsDeclHeadKind::SpliceOrError => {
                if placement == HsDeclPlacement::TopLevel
                    && self.can_start_top_splice() == HaskellFlag::Yes
                {
                    let splice = self.alloc(
                        HaskellNodeKind::TopSplice,
                        HaskellField::None,
                        tok.start_u32(),
                        tok.end_u32(),
                    )?;
                    append_child(self.draft, parent, splice, child_field)?;
                    self.push_decl(HsDeclFrame::FinishTopSplice { splice });
                    self.push_expr(HsExprFrame::StartExpr {
                        paren_ctx: HsParenContext::Plain,
                    });
                    return Ok(());
                }
                Err(self.error_here())
            }
        }
    }

    fn can_start_top_splice(&self) -> HaskellFlag {
        if matches!(
            self.cur().kind,
            HaskellLexKind::VarId
                | HaskellLexKind::ConId
                | HaskellLexKind::LParen
                | HaskellLexKind::Quasiquote
                | HaskellLexKind::Dollar
        ) {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }

    fn finish_top_splice(&mut self, splice: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(splice, expr, HaskellField::Expression)
    }

    fn parse_signature_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let start = self.cur().start_u32();
        let sig = self.alloc(HaskellNodeKind::Signature, HaskellField::None, start, start)?;
        append_child(self.draft, parent, sig, child_field)?;

        let first_name = self.parse_decl_ident_or_op(HaskellField::Name)?;
        if self.cur().kind == HaskellLexKind::Comma {
            let bl_start = draft_span(self.draft, first_name)?.0;
            let bl = self.alloc(
                HaskellNodeKind::BindingList,
                HaskellField::Names,
                bl_start,
                bl_start,
            )?;
            self.attach(bl, first_name, HaskellField::Name)?;
            while self.cur().kind == HaskellLexKind::Comma {
                self.advance();
                let next_name = self.parse_decl_ident_or_op(HaskellField::Name)?;
                self.attach(bl, next_name, HaskellField::Name)?;
            }
            self.attach(sig, bl, HaskellField::Names)?;
        } else {
            self.attach(sig, first_name, HaskellField::Name)?;
        }

        self.expect_token(HaskellLexKind::DoubleColon)?;
        self.push_decl(HsDeclFrame::DeclAfterSigType { sig });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn decl_after_sig_type(&mut self, sig: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(sig, ty, HaskellField::Type)
    }

    fn find_infix_func_op(&self, start_idx: usize, sep_idx: usize) -> HsOptionalIdx {
        let mut idx = start_idx;
        while idx < sep_idx {
            let qual_cnt = self.count_qual_prefix_at(idx);
            if qual_cnt > 0_usize {
                idx = idx
                    .saturating_add(qual_cnt.saturating_mul(2_usize))
                    .saturating_add(1_usize);
                continue;
            }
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
            if idx > start_idx
                && matches!(
                    tok.kind,
                    HaskellLexKind::VarSym
                        | HaskellLexKind::Minus
                        | HaskellLexKind::Dot
                        | HaskellLexKind::Dollar
                        | HaskellLexKind::Backtick
                )
                && let Ok(idx_u32) = checked_u32(idx)
            {
                return HsOptionalIdx::At(idx_u32);
            }
            idx = idx.saturating_add(1_usize);
        }
        HsOptionalIdx::Absent
    }

    fn parse_value_or_func_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        sep_idx: usize,
    ) -> Result<(), ParseError> {
        let start_idx = self.pos;
        let start_tok = self.cur();

        if matches!(
            start_tok.kind,
            HaskellLexKind::VarId | HaskellLexKind::ImplicitVar
        ) && start_idx.saturating_add(1_usize) == sep_idx
        {
            return self.parse_simple_var_bind(parent, child_field);
        }

        if start_tok.kind == HaskellLexKind::LParen
            && self.is_prefix_op_paren(start_idx) == HaskellFlag::Yes
        {
            return self.parse_prefix_op_decl(parent, child_field, start_idx, sep_idx);
        }

        if let HsOptionalIdx::At(_) = self.find_infix_func_op(start_idx, sep_idx) {
            let func = self.alloc(
                HaskellNodeKind::Function,
                HaskellField::None,
                start_tok.start_u32(),
                start_tok.start_u32(),
            )?;
            append_child(self.draft, parent, func, child_field)?;
            self.push_decl(HsDeclFrame::FuncPatternsLoop {
                func,
                pats: NO_NODE,
                stage: HsFuncHeadStage::ExpectInfixOp,
            });
            self.push_decl(HsDeclFrame::FuncAttachLhsPat { func });
            self.push_pat(HsPatFrame::StartPatFull);
            return Ok(());
        }

        if start_tok.kind == HaskellLexKind::VarId
            && !matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::At | HaskellLexKind::ConSym | HaskellLexKind::DoubleColon
            )
        {
            let var_tok = self.bump();
            let func = self.alloc(
                HaskellNodeKind::Function,
                HaskellField::None,
                var_tok.start_u32(),
                var_tok.end_u32(),
            )?;
            append_child(self.draft, parent, func, child_field)?;
            let name = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::Name,
                var_tok.start_u32(),
                var_tok.end_u32(),
            )?;
            self.attach(func, name, HaskellField::Name)?;
            let pat_start = self.cur().start_u32();
            let pats = self.alloc(
                HaskellNodeKind::Patterns,
                HaskellField::Patterns,
                pat_start,
                pat_start,
            )?;
            self.attach(func, pats, HaskellField::Patterns)?;
            self.push_decl(HsDeclFrame::FuncPatternsLoop {
                func,
                pats,
                stage: HsFuncHeadStage::CollectAtoms,
            });
            return Ok(());
        }

        let bind = self.alloc(
            HaskellNodeKind::Bind,
            HaskellField::None,
            start_tok.start_u32(),
            start_tok.start_u32(),
        )?;
        append_child(self.draft, parent, bind, child_field)?;
        self.push_decl(HsDeclFrame::BindAfterLhsPat { bind });
        self.push_pat(HsPatFrame::StartPatFull);
        Ok(())
    }

    fn parse_simple_var_bind(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let var_tok = self.bump();
        let bind = self.alloc(
            HaskellNodeKind::Bind,
            HaskellField::None,
            var_tok.start_u32(),
            var_tok.end_u32(),
        )?;
        append_child(self.draft, parent, bind, child_field)?;
        let name_kind = if var_tok.kind == HaskellLexKind::ImplicitVar {
            HaskellNodeKind::ImplicitVariable
        } else {
            HaskellNodeKind::Variable
        };
        let name = self.alloc(
            name_kind,
            HaskellField::Name,
            var_tok.start_u32(),
            var_tok.end_u32(),
        )?;
        self.attach(bind, name, HaskellField::Name)?;
        self.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: bind,
            delim: HsMatchDelim::Equals,
        });
        Ok(())
    }

    fn parse_prefix_op_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        start_idx: usize,
        sep_idx: usize,
    ) -> Result<(), ParseError> {
        let after_paren = self.skip_delim_at(start_idx);
        let name = self.parse_decl_ident_or_op(HaskellField::Name)?;
        let (span_start, span_end) = draft_span(self.draft, name)?;
        if after_paren == sep_idx {
            let bind = self.alloc(
                HaskellNodeKind::Bind,
                HaskellField::None,
                span_start,
                span_end,
            )?;
            append_child(self.draft, parent, bind, child_field)?;
            self.attach(bind, name, HaskellField::Name)?;
            self.push_decl(HsDeclFrame::MatchesAndWhere {
                owner: bind,
                delim: HsMatchDelim::Equals,
            });
            return Ok(());
        }
        let func = self.alloc(
            HaskellNodeKind::Function,
            HaskellField::None,
            span_start,
            span_end,
        )?;
        append_child(self.draft, parent, func, child_field)?;
        self.attach(func, name, HaskellField::Name)?;
        let pat_start = self.cur().start_u32();
        let pats = self.alloc(
            HaskellNodeKind::Patterns,
            HaskellField::Patterns,
            pat_start,
            pat_start,
        )?;
        self.attach(func, pats, HaskellField::Patterns)?;
        self.push_decl(HsDeclFrame::FuncPatternsLoop {
            func,
            pats,
            stage: HsFuncHeadStage::CollectAtoms,
        });
        Ok(())
    }

    fn is_prefix_op_paren(&self, open_idx: usize) -> HaskellFlag {
        let close_idx = self.skip_delim_at(open_idx);
        if close_idx != open_idx.saturating_add(3_usize) {
            return HaskellFlag::No;
        }
        let inner = self.tok_at(open_idx.saturating_add(1_usize));
        if matches!(
            inner.kind,
            HaskellLexKind::VarSym
                | HaskellLexKind::Minus
                | HaskellLexKind::Dot
                | HaskellLexKind::Dollar
                | HaskellLexKind::Bang
        ) {
            HaskellFlag::Yes
        } else {
            HaskellFlag::No
        }
    }

    fn func_patterns_loop(
        &mut self,
        func: u32,
        pats: u32,
        stage: HsFuncHeadStage,
    ) -> Result<(), ParseError> {
        if stage == HsFuncHeadStage::ExpectInfixOp {
            let op_node = self.parse_infix_op(HaskellField::Name)?;
            self.attach(func, op_node, HaskellField::Name)?;
            let rhs_start = self.cur().start_u32();
            let rhs_pats = self.alloc(
                HaskellNodeKind::Patterns,
                HaskellField::Patterns,
                rhs_start,
                rhs_start,
            )?;
            self.attach(func, rhs_pats, HaskellField::Patterns)?;
            self.push_decl(HsDeclFrame::FuncPatternsLoop {
                func,
                pats: rhs_pats,
                stage: HsFuncHeadStage::CollectAtoms,
            });
            self.push_decl(HsDeclFrame::FuncAppendPat { pats: rhs_pats });
            self.push_pat(HsPatFrame::StartPatFull);
            return Ok(());
        }
        if matches!(
            self.cur().kind,
            HaskellLexKind::Equals | HaskellLexKind::Pipe
        ) {
            let (_, pats_end) = draft_span(self.draft, pats)?;
            expand_end(self.draft, func, pats_end)?;
            self.push_decl(HsDeclFrame::MatchesAndWhere {
                owner: func,
                delim: HsMatchDelim::Equals,
            });
            return Ok(());
        }
        if self.can_start_pat_atom() == HaskellFlag::No {
            return Err(self.error_here());
        }
        self.push_decl(HsDeclFrame::FuncPatternsLoop {
            func,
            pats,
            stage: HsFuncHeadStage::CollectAtoms,
        });
        self.push_decl(HsDeclFrame::FuncAppendPat { pats });
        self.push_pat(HsPatFrame::StartPatAtom);
        Ok(())
    }

    fn func_attach_lhs_pat(&mut self, func: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(func, pat_node, HaskellField::Pattern)
    }

    fn func_append_pat(&mut self, pats: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(pats, pat_node, HaskellField::None)
    }

    fn bind_after_lhs_pat(&mut self, bind: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(bind, pat_node, HaskellField::Pattern)?;
        self.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: bind,
            delim: HsMatchDelim::Equals,
        });
        Ok(())
    }
}
