//! Strictly iterative parsers for `type role`, `type family`, `type instance`, standalone `deriving`,
//! `default`, `infix*`, `foreign`, and `pattern` declarations (`NP-03`, `NP-18`).

use crate::arena::{append_child, draft_span, expand_end};
use crate::decl_data::HsDeclDataStep as _;
use crate::decl_types::HsDeclTypesStep as _;
use crate::fields::HaskellField;
use crate::frames::{HsClassOrInstKind, HsDeclFrame, HsTypeFrame};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsDeclSpecialStep`.
pub(crate) trait HsDeclSpecialStep {
    /// Parse `type role Name (nominal | representational | phantom | _)*` (`NP-03`, `NP-18`).
    fn parse_type_role_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError>;
    /// Parse `type family Name params [:: Kind | = r [| r -> a]] [where eqs]` (`NP-03`, `NP-18`).
    fn parse_type_family_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError>;
    /// Iteratively parse closed `type family ... where` equations (`LHS = RHS`).
    fn type_family_eqs_loop(&mut self, node: u32, eqs: u32) -> Result<(), ParseError>;
    /// After LHS of a closed type family equation, expect `=` and parse RHS type.
    fn type_family_eq_after_lhs(&mut self, eq: u32) -> Result<(), ParseError>;
    /// Parse `type instance [forall ...] LHS = RHS` (`NP-03`).
    fn parse_type_instance_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError>;
    /// After LHS of `type instance`, expect `=` and parse RHS type.
    fn type_instance_after_lhs(&mut self, node: u32) -> Result<(), ParseError>;
    /// Parse standalone `deriving [stock|newtype|anyclass|via T] instance [Context =>] Head` (`NP-03`, `NP-18`).
    fn parse_standalone_deriving(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// After `via <Type>` in standalone `deriving via T instance ...`, parse `instance [Context =>] Head`.
    fn standalone_deriving_after_via(&mut self, decl: u32, via: u32) -> Result<(), ParseError>;
    /// Parse `default [Class] (T1, T2)` or class `default foo :: Type` (`NP-03`).
    fn parse_default_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Iteratively parse comma-separated types inside `default (T1, T2)`.
    fn default_types_loop(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Parse `foreign import/export cconv [safety] [entity] var :: Type` (`NP-03`, `NP-18`).
    fn parse_foreign_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// After parsing type of `foreign import`/`export`, attach to `Signature` and expand `decl`.
    fn foreign_after_type(&mut self, decl: u32, sig: u32) -> Result<(), ParseError>;
    /// Open optional `where` closed-family equations block on `TypeFamily`.
    fn maybe_start_type_family_where(&mut self, node: u32) -> Result<(), ParseError>;
    /// Check if `where` follows a type family's `:: Kind` signature before layout boundary.
    fn has_where_in_type_family_head(&self) -> HaskellFlag;
}

impl HsDeclSpecialStep for HsParserState<'_> {
    fn parse_type_role_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError> {
        let node = self.alloc(
            HaskellNodeKind::RoleAnnotation,
            HaskellField::None,
            kw_start,
            kw_end,
        )?;
        append_child(self.draft, parent, node, child_field)?;

        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Name)?;
            self.attach(node, qual, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::ConId {
            let tok = self.bump();
            let name = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                tok.start_u32(),
                tok.end_u32(),
            )?;
            self.attach(node, name, HaskellField::Name)?;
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
            self.attach(node, pid, HaskellField::Name)?;
        } else {
            return Err(self.error_here());
        }

        while self.at_layout_boundary() == HaskellFlag::No {
            if matches!(
                self.cur().kind,
                HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
            ) {
                break;
            }
            let role_tok = if self.is_contextual("nominal")? == HaskellFlag::Yes {
                self.bump_as_contextual(HaskellLexKind::KwNominal)?
            } else if self.is_contextual("representational")? == HaskellFlag::Yes {
                self.bump_as_contextual(HaskellLexKind::KwRepresentational)?
            } else if self.is_contextual("phantom")? == HaskellFlag::Yes {
                self.bump_as_contextual(HaskellLexKind::KwPhantom)?
            } else if self.cur().kind == HaskellLexKind::Underscore {
                self.bump()
            } else {
                return Err(self.error_here());
            };
            let rnode = self.alloc(
                HaskellNodeKind::TypeRole,
                HaskellField::Role,
                role_tok.start_u32(),
                role_tok.end_u32(),
            )?;
            self.attach(node, rnode, HaskellField::Role)?;
        }

        self.expand_to_prev(node, kw_start)
    }

    fn parse_type_family_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError> {
        let node = self.alloc(
            HaskellNodeKind::TypeFamily,
            HaskellField::None,
            kw_start,
            kw_end,
        )?;
        append_child(self.draft, parent, node, child_field)?;

        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Name)?;
            self.attach(node, qual, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::ConId {
            let nt = self.bump();
            let name = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                nt.start_u32(),
                nt.end_u32(),
            )?;
            self.attach(node, name, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::LParen
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::ConSym | HaskellLexKind::VarSym
            )
            && self.peek(2_usize).kind == HaskellLexKind::RParen
        {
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
            self.attach(node, pid, HaskellField::Name)?;
        } else {
            // Infix type family head starts with LHS parameter.
        }

        self.parse_data_head_params(node)?;

        // Optional result signature `= r` or `= (r :: k)` + optional injectivity `| r -> a b`,
        // or optional `:: Kind` before optional `where` equations!
        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Equals
        {
            let eq = self.bump();
            let res_start = self.cur().start_u32();
            let res = self.alloc(
                HaskellNodeKind::TypeFamilyResult,
                HaskellField::Result,
                eq.start_u32(),
                res_start,
            )?;
            self.attach(node, res, HaskellField::Result)?;
            if self.cur().kind == HaskellLexKind::LParen {
                self.jump_past_delim();
                let binder = self.alloc(
                    HaskellNodeKind::TypeBinder,
                    HaskellField::None,
                    res_start,
                    self.prev_end(),
                )?;
                self.attach(res, binder, HaskellField::None)?;
            } else if self.cur().kind == HaskellLexKind::VarId {
                let rv = self.bump();
                let rvn = self.alloc(
                    HaskellNodeKind::Variable,
                    HaskellField::None,
                    rv.start_u32(),
                    rv.end_u32(),
                )?;
                self.attach(res, rvn, HaskellField::None)?;
            } else {
                return Err(self.error_here());
            }
            if self.at_layout_boundary() == HaskellFlag::No
                && self.cur().kind == HaskellLexKind::Pipe
            {
                self.parse_type_family_injectivity(node)?;
            }
        } else if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            self.advance();
            // If `where` follows the kind signature, schedule closed-family body after kind completes?
            // Notice `StartTypeFull` stops cleanly at `where`!
            if self.has_where_in_type_family_head() == HaskellFlag::Yes {
                // Schedule `where` equations after kind finishes via `FinishTypeSynonym`?
                // Even cleaner: open `where` right after kind using a small check:
                // Actually let's check if `where` is after the kind: we parse kind via `StartTypeFull`,
                // and if we also push a frame or handle `where` in `TypeFamilyEqsLoop`?
                // Look: `TypeFamilyEqsLoop { node, eqs: NO_NODE }` can open `where` if `eqs == NO_NODE`!
                self.push_decl(HsDeclFrame::TypeFamilyEqsLoop {
                    node,
                    eqs: ryo_parser::NO_NODE,
                });
            }
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl: node,
                field: HaskellField::Kind,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        } else {
            // Open type family without result/kind signature.
        }

        self.maybe_start_type_family_where(node)
    }

    fn type_family_eqs_loop(&mut self, node: u32, eqs: u32) -> Result<(), ParseError> {
        if eqs == ryo_parser::NO_NODE {
            return self.maybe_start_type_family_where(node);
        }
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            let end = self.close_layout()?;
            expand_end(self.draft, eqs, end)?;
            expand_end(self.draft, node, end)?;
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(eqs, pnode, HaskellField::None)?;
            self.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
            return Ok(());
        }
        let eq_start = self.cur().start_u32();
        let eq = self.alloc(
            HaskellNodeKind::Equation,
            HaskellField::Equation,
            eq_start,
            eq_start,
        )?;
        self.attach(eqs, eq, HaskellField::Equation)?;
        self.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
        self.push_decl(HsDeclFrame::TypeFamilyEqAfterLhs { eq });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn type_family_eq_after_lhs(&mut self, eq: u32) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        self.attach(eq, lhs, HaskellField::Type)?;
        self.expect_token(HaskellLexKind::Equals)?;
        self.push_decl(HsDeclFrame::AttachDeclType {
            decl: eq,
            field: HaskellField::Result,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn parse_type_instance_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError> {
        let node = self.alloc(
            HaskellNodeKind::TypeInstance,
            HaskellField::None,
            kw_start,
            kw_end,
        )?;
        append_child(self.draft, parent, node, child_field)?;
        self.push_decl(HsDeclFrame::TypeInstanceAfterLhs { node });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn type_instance_after_lhs(&mut self, node: u32) -> Result<(), ParseError> {
        let lhs = self.take_result()?;
        self.attach(node, lhs, HaskellField::Type)?;
        self.expect_token(HaskellLexKind::Equals)?;
        self.push_decl(HsDeclFrame::AttachDeclType {
            decl: node,
            field: HaskellField::Result,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn parse_standalone_deriving(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let decl = self.alloc(
            HaskellNodeKind::DerivingInstance,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;

        if self.is_contextual("via")? == HaskellFlag::Yes {
            let via_kw = self.bump_as_contextual(HaskellLexKind::KwVia)?;
            let via = self.alloc(
                HaskellNodeKind::Via,
                HaskellField::Via,
                via_kw.start_u32(),
                via_kw.end_u32(),
            )?;
            self.attach(decl, via, HaskellField::Via)?;
            self.push_decl(HsDeclFrame::StandaloneDerivingAfterVia { decl, via });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::KwNewtype {
            let strategy = self.bump();
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(decl, snode, HaskellField::Strategy)?;
        } else if self.is_contextual("stock")? == HaskellFlag::Yes {
            let strategy = self.bump_as_contextual(HaskellLexKind::KwStock)?;
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(decl, snode, HaskellField::Strategy)?;
        } else if self.is_contextual("anyclass")? == HaskellFlag::Yes {
            let strategy = self.bump_as_contextual(HaskellLexKind::KwAnyclass)?;
            let snode = self.alloc(
                HaskellNodeKind::DerivingStrategy,
                HaskellField::Strategy,
                strategy.start_u32(),
                strategy.end_u32(),
            )?;
            self.attach(decl, snode, HaskellField::Strategy)?;
        } else {
            // Default deriving strategy.
        }

        self.expect_token(HaskellLexKind::KwInstance)?;
        self.push_decl(HsDeclFrame::ClassOrInstContextLoop {
            decl,
            kind: HsClassOrInstKind::StandaloneDeriving,
        });
        Ok(())
    }

    fn standalone_deriving_after_via(&mut self, decl: u32, via: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(via, ty, HaskellField::Type)?;
        self.expect_token(HaskellLexKind::KwInstance)?;
        self.push_decl(HsDeclFrame::ClassOrInstContextLoop {
            decl,
            kind: HsClassOrInstKind::StandaloneDeriving,
        });
        Ok(())
    }

    fn parse_default_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let is_named_default = self.cur().kind == HaskellLexKind::ConId
            && self.peek(1_usize).kind == HaskellLexKind::LParen;
        if self.cur().kind == HaskellLexKind::LParen || is_named_default {
            let decl = self.alloc(
                HaskellNodeKind::DefaultTypes,
                HaskellField::None,
                kw.start_u32(),
                kw.end_u32(),
            )?;
            append_child(self.draft, parent, decl, child_field)?;
            if is_named_default {
                let cls = self.bump();
                let cnode = self.alloc(
                    HaskellNodeKind::Constructor,
                    HaskellField::Name,
                    cls.start_u32(),
                    cls.end_u32(),
                )?;
                self.attach(decl, cnode, HaskellField::Name)?;
            }
            self.expect_token(HaskellLexKind::LParen)?;
            if self.cur().kind == HaskellLexKind::RParen {
                let close = self.bump();
                return expand_end(self.draft, decl, close.end_u32());
            }
            self.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl,
                field: HaskellField::Type,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }

        // `DefaultSignatures`: `default foo :: Type` (or `default foo, bar :: Type`)
        let decl = self.alloc(
            HaskellNodeKind::DefaultSignature,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;
        loop {
            let name = self.parse_decl_ident_or_op(HaskellField::Name)?;
            self.attach(decl, name, HaskellField::Name)?;
            if self.cur().kind == HaskellLexKind::Comma {
                self.advance();
                continue;
            }
            break;
        }
        self.expect_token(HaskellLexKind::DoubleColon)?;
        self.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Type,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn default_types_loop(&mut self, decl: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::RParen {
            let close = self.bump();
            return expand_end(self.draft, decl, close.end_u32());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
            if self.cur().kind == HaskellLexKind::RParen {
                let close = self.bump();
                return expand_end(self.draft, decl, close.end_u32());
            }
            self.push_decl(HsDeclFrame::DefaultTypesLoop { decl });
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl,
                field: HaskellField::Type,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        Err(self.error_here())
    }

    fn parse_foreign_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let kind = if self.is_contextual("export")? == HaskellFlag::Yes {
            self.advance_as_contextual(HaskellLexKind::KwExport)?;
            HaskellNodeKind::ForeignExport
        } else {
            self.expect_token(HaskellLexKind::KwImport)?;
            HaskellNodeKind::ForeignImport
        };
        let decl = self.alloc(kind, HaskellField::None, kw.start_u32(), kw.end_u32())?;
        append_child(self.draft, parent, decl, child_field)?;

        // Calling convention (`ccall`, `stdcall`, `capi`, `prim`, `javascript`, `cplusplus`, etc.)
        if self.cur().kind == HaskellLexKind::VarId {
            let cconv_tok = self.bump();
            let cconv = self.alloc(
                HaskellNodeKind::CallingConvention,
                HaskellField::CallingConvention,
                cconv_tok.start_u32(),
                cconv_tok.end_u32(),
            )?;
            self.attach(decl, cconv, HaskellField::CallingConvention)?;
        } else {
            return Err(self.error_here());
        }

        // Optional safety (`safe`, `unsafe`, `interruptible`) when NOT immediately followed by `::`.
        if self.cur().kind == HaskellLexKind::VarId
            && self.peek(1_usize).kind != HaskellLexKind::DoubleColon
            && matches!(
                self.tok_text(self.cur())?,
                "safe" | "unsafe" | "interruptible"
            )
        {
            let safety_tok = self.bump();
            let safety = self.alloc(
                HaskellNodeKind::Safety,
                HaskellField::Safety,
                safety_tok.start_u32(),
                safety_tok.end_u32(),
            )?;
            self.attach(decl, safety, HaskellField::Safety)?;
        }

        // Optional foreign entity string (`"strlen"`, `"static ..."`, `"wrapper"`, `"dynamic"`).
        if self.cur().kind == HaskellLexKind::StringLit {
            let ent_tok = self.bump();
            let ent = self.alloc(
                HaskellNodeKind::Entity,
                HaskellField::Entity,
                ent_tok.start_u32(),
                ent_tok.end_u32(),
            )?;
            self.attach(decl, ent, HaskellField::Entity)?;
        }

        // Signature: `var_name :: Type`.
        let sig_start = self.cur().start_u32();
        let sig = self.alloc(
            HaskellNodeKind::Signature,
            HaskellField::Signature,
            sig_start,
            sig_start,
        )?;
        self.attach(decl, sig, HaskellField::Signature)?;
        let name = self.parse_decl_ident_or_op(HaskellField::Name)?;
        self.attach(sig, name, HaskellField::Name)?;
        self.expect_token(HaskellLexKind::DoubleColon)?;
        self.push_decl(HsDeclFrame::ForeignAfterType { decl, sig });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn foreign_after_type(&mut self, decl: u32, sig: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(sig, ty, HaskellField::Type)?;
        let (_, end) = draft_span(self.draft, sig)?;
        expand_end(self.draft, decl, end)
    }

    fn maybe_start_type_family_where(&mut self, node: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::KwWhere
        {
            let where_kw = self.bump();
            expand_end(self.draft, node, where_kw.end_u32())?;
            let opened = self.open_layout(HsLayoutKind::DeclBlock);
            if opened == HaskellFlag::Yes {
                let block_start = self.cur().start_u32();
                let eqs = self.alloc(
                    HaskellNodeKind::Equations,
                    HaskellField::ClosedFamily,
                    block_start,
                    block_start,
                )?;
                self.attach(node, eqs, HaskellField::ClosedFamily)?;
                self.push_decl(HsDeclFrame::TypeFamilyEqsLoop { node, eqs });
                return Ok(());
            }
        }
        let end = self.prev_end();
        expand_end(self.draft, node, end)
    }

    fn has_where_in_type_family_head(&self) -> HaskellFlag {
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
                HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LBrace
            ) {
                idx = self.skip_delim_at(idx);
                continue;
            }
            if tok.kind == HaskellLexKind::KwWhere {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }
}
