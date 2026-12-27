//! Strictly iterative parser for `type` synonyms, `class`, and `instance` declarations (`NP-03`, `NP-17`).

use crate::arena::{append_child, draft_node_mut, draft_span, expand_end};
use crate::decl_data::HsDeclDataStep as _;
use crate::decl_special::HsDeclSpecialStep as _;
use crate::fields::HaskellField;
use crate::frames::{HsClassOrInstKind, HsDeclFrame, HsDeclPlacement, HsTypeFrame};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsDeclTypesStep`.
pub(crate) trait HsDeclTypesStep {
    /// Dispatch keyword-led Haskell declarations (`data`, `newtype`, `type`, `class`, `instance`, `deriving`, `default`, `infix*`, `foreign`).
    fn parse_keyword_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Parse `type` synonym, `type family`, `type instance`, `type role`, or standalone kind signature `type Foo :: Kind`.
    fn parse_type_decl(&mut self, parent: u32, child_field: HaskellField)
    -> Result<(), ParseError>;
    /// Attach parsed RHS type to `TypeSynonym` or `KindSignature`, and parse optional injectivity `| r -> x`.
    fn finish_type_synonym(&mut self, syn: u32) -> Result<(), ParseError>;
    /// Parse `class [Context =>] Name params [| fundeps] [where class_decls]`.
    fn parse_class_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Parse `instance [pragma] [Context =>] Head [where instance_decls]`.
    fn parse_instance_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Parse optional `forall` and `Context =>` constraints on `Class`/`Instance`/`DerivingInstance`, then declared `Name` (`NP-17`).
    fn class_or_inst_context_loop(
        &mut self,
        decl: u32,
        kind: HsClassOrInstKind,
    ) -> Result<(), ParseError>;
    /// Expect `=>`, wrap parsed constraint in `Context`, and attach as `HaskellField::Context` (`NP-17`).
    fn class_or_inst_after_constraint(
        &mut self,
        decl: u32,
        kind: HsClassOrInstKind,
    ) -> Result<(), ParseError>;
    /// Iteratively parse head type arguments after class/instance `Name`, then optional fundeps and `where` block.
    fn class_or_inst_head_args_loop(
        &mut self,
        decl: u32,
        kind: HsClassOrInstKind,
    ) -> Result<(), ParseError>;
    /// Finalize `Class` or `Instance` span after its `where` declaration block completes.
    fn finish_block_decl(&mut self, decl: u32, body: u32) -> Result<(), ParseError>;
    /// Attach a parsed type (`self.result`) to `decl` under `field`.
    fn attach_decl_type(&mut self, decl: u32, field: HaskellField) -> Result<(), ParseError>;
    /// Parse type family injectivity annotation `| r -> a b` into `HaskellNodeKind::TypeFamilyInjectivity`.
    fn parse_type_family_injectivity(&mut self, owner: u32) -> Result<(), ParseError>;
    /// Check if `=>` appears at depth 0 before `where`, `|`, `;`, `}`, EOF, or layout boundary.
    fn has_top_level_fat_arrow_in_class_head(&self) -> HaskellFlag;
    /// Parse `| a b -> c, d -> e` functional dependencies on a `class` declaration.
    fn parse_fundeps(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Parse `infix` / `infixl` / `infixr` fixity declaration.
    fn parse_fixity_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Check whether contextual `pattern` starts a `PatternSynonym` declaration rather than `pattern x = ...`.
    fn looks_like_pattern_synonym(&self) -> HaskellFlag;
    /// Parse a `PatternSynonym` declaration (`pattern Foo :: ...`, `pattern Foo x = ...`, `pattern Foo x <- ... [where ...]`).
    fn parse_pattern_synonym(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
}

/// Active side while parsing a `class` functional dependency (`matched -> determined`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HsFundepSide {
    /// Collecting left-hand `Matched` variables before `->`.
    Matched,
    /// Collecting right-hand `Determined` variables after `->`.
    Determined,
}

impl HsDeclTypesStep for HsParserState<'_> {
    fn parse_keyword_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kind = self.cur().kind;
        if kind == HaskellLexKind::KwData {
            return self.parse_data_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwNewtype {
            return self.parse_newtype_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwType {
            return self.parse_type_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwClass {
            return self.parse_class_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwInstance {
            return self.parse_instance_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwDeriving {
            return self.parse_standalone_deriving(parent, child_field);
        }
        if kind == HaskellLexKind::KwDefault {
            return self.parse_default_decl(parent, child_field);
        }
        if matches!(
            kind,
            HaskellLexKind::KwInfix | HaskellLexKind::KwInfixl | HaskellLexKind::KwInfixr
        ) {
            return self.parse_fixity_decl(parent, child_field);
        }
        if kind == HaskellLexKind::KwForeign {
            return self.parse_foreign_decl(parent, child_field);
        }
        Err(self.error_here())
    }

    fn parse_type_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();

        if self.is_contextual("role")? == HaskellFlag::Yes {
            let role_kw = self.bump_as_contextual(HaskellLexKind::KwRole)?;
            return self.parse_type_role_decl(
                parent,
                child_field,
                kw.start_u32(),
                role_kw.end_u32(),
            );
        }

        if self.is_contextual("family")? == HaskellFlag::Yes {
            let fam_kw = self.bump_as_contextual(HaskellLexKind::KwFamily)?;
            return self.parse_type_family_decl(
                parent,
                child_field,
                kw.start_u32(),
                fam_kw.end_u32(),
            );
        }

        if self.cur().kind == HaskellLexKind::KwInstance {
            let inst_kw = self.bump();
            return self.parse_type_instance_decl(
                parent,
                child_field,
                kw.start_u32(),
                inst_kw.end_u32(),
            );
        }

        let decl = self.alloc(
            HaskellNodeKind::TypeSynonym,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;

        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Name)?;
            self.attach(decl, qual, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::ConId {
            let nt = self.bump();
            let name = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                nt.start_u32(),
                nt.end_u32(),
            )?;
            self.attach(decl, name, HaskellField::Name)?;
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
            self.attach(decl, pid, HaskellField::Name)?;
        } else {
            // Infix or parameterized type synonym LHS starts with a parameter.
        }

        self.parse_data_head_params(decl)?;

        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            self.advance();
            draft_node_mut(self.draft, decl)?.set_kind(HaskellNodeKind::KindSignature);
            self.push_decl(HsDeclFrame::FinishTypeSynonym { syn: decl });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }

        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Equals
        {
            self.advance();
            self.push_decl(HsDeclFrame::FinishTypeSynonym { syn: decl });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }

        self.expand_to_prev(decl, kw.start_u32())
    }

    fn finish_type_synonym(&mut self, syn: u32) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(syn, ty, HaskellField::Type)?;
        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Pipe {
            self.parse_type_family_injectivity(syn)?;
        }
        Ok(())
    }

    fn parse_class_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let decl = self.alloc(
            HaskellNodeKind::Class,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;
        self.push_decl(HsDeclFrame::ClassOrInstContextLoop {
            decl,
            kind: HsClassOrInstKind::Class,
        });
        Ok(())
    }

    fn parse_instance_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let decl = self.alloc(
            HaskellNodeKind::Instance,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;

        while self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(decl, pnode, HaskellField::None)?;
        }

        self.push_decl(HsDeclFrame::ClassOrInstContextLoop {
            decl,
            kind: HsClassOrInstKind::Instance,
        });
        Ok(())
    }

    fn class_or_inst_context_loop(
        &mut self,
        decl: u32,
        kind: HsClassOrInstKind,
    ) -> Result<(), ParseError> {
        while self.cur().kind == HaskellLexKind::Pragma {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(decl, pnode, HaskellField::None)?;
        }
        self.parse_optional_decl_forall(decl)?;
        if self.has_top_level_fat_arrow_in_class_head() == HaskellFlag::Yes {
            self.push_decl(HsDeclFrame::ClassOrInstContextLoop { decl, kind });
            self.push_decl(HsDeclFrame::ClassOrInstAfterConstraint { decl, kind });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }

        // All `Context =>` constraints have been consumed; now parse the single declared head name (`NP-17`).
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Name)?;
            self.attach(decl, qual, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::ConId {
            let nt = self.bump();
            let name = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                nt.start_u32(),
                nt.end_u32(),
            )?;
            self.attach(decl, name, HaskellField::Name)?;
        } else if self.cur().kind == HaskellLexKind::LParen
            && matches!(
                self.peek(1_usize).kind,
                HaskellLexKind::ConSym | HaskellLexKind::VarSym | HaskellLexKind::Tilde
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
            self.attach(decl, pid, HaskellField::Name)?;
        } else {
            // Infix or parenthesized class/instance head (e.g. `instance (Show a)`) continues into head args.
        }

        self.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
        Ok(())
    }

    fn class_or_inst_after_constraint(
        &mut self,
        decl: u32,
        _kind: HsClassOrInstKind,
    ) -> Result<(), ParseError> {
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
        self.attach(decl, ctx, HaskellField::Context)
    }

    fn class_or_inst_head_args_loop(
        &mut self,
        decl: u32,
        kind: HsClassOrInstKind,
    ) -> Result<(), ParseError> {
        while self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::Pragma
        {
            let pragma = self.bump();
            let pnode = self.alloc(
                HaskellNodeKind::Pragma,
                HaskellField::None,
                pragma.start_u32(),
                pragma.end_u32(),
            )?;
            self.attach(decl, pnode, HaskellField::None)?;
        }

        if self.at_layout_boundary() == HaskellFlag::Yes
            || matches!(
                self.cur().kind,
                HaskellLexKind::KwWhere
                    | HaskellLexKind::Pipe
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            )
        {
            if kind == HsClassOrInstKind::Class
                && self.at_layout_boundary() == HaskellFlag::No
                && self.cur().kind == HaskellLexKind::Pipe
            {
                self.parse_fundeps(decl)?;
            }

            if kind != HsClassOrInstKind::StandaloneDeriving
                && self.at_layout_boundary() == HaskellFlag::No
                && self.cur().kind == HaskellLexKind::KwWhere
            {
                let where_kw = self.bump();
                expand_end(self.draft, decl, where_kw.end_u32())?;
                let opened = self.open_layout(HsLayoutKind::DeclBlock);
                if opened == HaskellFlag::Yes {
                    let body_start = self.cur().start_u32();
                    let body_kind = if kind == HsClassOrInstKind::Class {
                        HaskellNodeKind::ClassDeclarations
                    } else {
                        HaskellNodeKind::InstanceDeclarations
                    };
                    let body = self.alloc(
                        body_kind,
                        HaskellField::Declarations,
                        body_start,
                        body_start,
                    )?;
                    self.attach(decl, body, HaskellField::Declarations)?;
                    self.push_decl(HsDeclFrame::FinishBlockDecl { decl, body });
                    self.push_decl(HsDeclFrame::DeclBlockLoop {
                        container: body,
                        child_field: HaskellField::Declaration,
                        placement: HsDeclPlacement::NestedBlock,
                    });
                    return Ok(());
                }
            }

            let end = self.prev_end();
            return expand_end(self.draft, decl, end);
        }

        if self.cur().kind == HaskellLexKind::DoubleColon {
            self.advance();
            self.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl,
                field: HaskellField::Kind,
            });
            self.push_type(HsTypeFrame::StartTypeAtom);
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::At {
            self.advance();
        }

        if matches!(
            self.cur().kind,
            HaskellLexKind::ConSym | HaskellLexKind::VarSym | HaskellLexKind::Backtick
        ) {
            let op = self.parse_infix_op(HaskellField::Operator)?;
            self.attach(decl, op, HaskellField::Operator)?;
            self.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
            return Ok(());
        }

        self.push_decl(HsDeclFrame::ClassOrInstHeadArgsLoop { decl, kind });
        self.push_decl(HsDeclFrame::AttachDeclType {
            decl,
            field: HaskellField::Type,
        });
        self.push_type(HsTypeFrame::StartTypeAtom);
        Ok(())
    }

    fn finish_block_decl(&mut self, decl: u32, body: u32) -> Result<(), ParseError> {
        let (_, span_end) = draft_span(self.draft, body)?;
        expand_end(self.draft, decl, span_end)
    }

    fn attach_decl_type(&mut self, decl: u32, field: HaskellField) -> Result<(), ParseError> {
        let ty = self.take_result()?;
        self.attach(decl, ty, field)
    }

    fn parse_type_family_injectivity(&mut self, owner: u32) -> Result<(), ParseError> {
        let pipe = self.expect(HaskellLexKind::Pipe)?;
        let inj = self.alloc(
            HaskellNodeKind::TypeFamilyInjectivity,
            HaskellField::None,
            pipe.start_u32(),
            pipe.end_u32(),
        )?;
        let res_tok = self.expect(HaskellLexKind::VarId)?;
        let res_node = self.alloc(
            HaskellNodeKind::Variable,
            HaskellField::Result,
            res_tok.start_u32(),
            res_tok.end_u32(),
        )?;
        self.attach(inj, res_node, HaskellField::Result)?;
        let arrow = self.expect(HaskellLexKind::Arrow)?;
        expand_end(self.draft, inj, arrow.end_u32())?;
        while self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::VarId
        {
            let det_tok = self.bump();
            let det = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::Determined,
                det_tok.start_u32(),
                det_tok.end_u32(),
            )?;
            self.attach(inj, det, HaskellField::Determined)?;
        }
        self.attach(owner, inj, HaskellField::None)
    }
    fn has_top_level_fat_arrow_in_class_head(&self) -> HaskellFlag {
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
                HaskellLexKind::KwWhere
                    | HaskellLexKind::Pipe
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

    fn parse_fundeps(&mut self, decl: u32) -> Result<(), ParseError> {
        let pipe = self.expect(HaskellLexKind::Pipe)?;
        let fundeps = self.alloc(
            HaskellNodeKind::Fundeps,
            HaskellField::Fundeps,
            pipe.start_u32(),
            pipe.end_u32(),
        )?;
        self.attach(decl, fundeps, HaskellField::Fundeps)?;
        let mut active_fd = crate::arena::HsOptionalIdx::Absent;
        let mut side = HsFundepSide::Matched;
        while self.at_layout_boundary() == HaskellFlag::No {
            let kind = self.cur().kind;
            if matches!(
                kind,
                HaskellLexKind::KwWhere
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                break;
            }
            if kind == HaskellLexKind::Comma {
                self.advance();
                active_fd = crate::arena::HsOptionalIdx::Absent;
                side = HsFundepSide::Matched;
                continue;
            }
            let fd = match active_fd {
                crate::arena::HsOptionalIdx::At(idx) => idx,
                crate::arena::HsOptionalIdx::Absent => {
                    let fd_start = self.cur().start_u32();
                    let created = self.alloc(
                        HaskellNodeKind::Fundep,
                        HaskellField::Fundep,
                        fd_start,
                        fd_start,
                    )?;
                    self.attach(fundeps, created, HaskellField::Fundep)?;
                    active_fd = crate::arena::HsOptionalIdx::At(created);
                    created
                }
            };
            if kind == HaskellLexKind::Arrow {
                let arrow = self.bump();
                expand_end(self.draft, fd, arrow.end_u32())?;
                side = HsFundepSide::Determined;
                continue;
            }
            if kind == HaskellLexKind::VarId {
                let var_tok = self.bump();
                let field = match side {
                    HsFundepSide::Matched => HaskellField::Matched,
                    HsFundepSide::Determined => HaskellField::Determined,
                };
                let vn = self.alloc(
                    HaskellNodeKind::Variable,
                    field,
                    var_tok.start_u32(),
                    var_tok.end_u32(),
                )?;
                self.attach(fd, vn, field)?;
                continue;
            }
            return Err(self.error_here());
        }
        Ok(())
    }

    fn parse_fixity_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let decl = self.alloc(
            HaskellNodeKind::Fixity,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;
        if self.cur().kind == HaskellLexKind::IntLit {
            let prec = self.parse_literal(HaskellField::Precedence)?;
            self.attach(decl, prec, HaskellField::Precedence)?;
        }
        while self.at_layout_boundary() == HaskellFlag::No {
            let kind = self.cur().kind;
            if matches!(
                kind,
                HaskellLexKind::Semicolon | HaskellLexKind::RBrace | HaskellLexKind::Eof
            ) {
                break;
            }
            if kind == HaskellLexKind::Comma {
                self.advance();
                continue;
            }
            if kind == HaskellLexKind::KwType || self.is_contextual("data")? == HaskellFlag::Yes {
                let ns_tok = self.bump();
                let ns = self.alloc(
                    HaskellNodeKind::Namespace,
                    HaskellField::Namespace,
                    ns_tok.start_u32(),
                    ns_tok.end_u32(),
                )?;
                self.attach(decl, ns, HaskellField::Namespace)?;
                continue;
            }
            if self.is_infix_op_here() == HaskellFlag::Yes {
                let op = self.parse_infix_op(HaskellField::Operator)?;
                self.attach(decl, op, HaskellField::Operator)?;
            } else {
                return Err(self.error_here());
            }
        }
        self.expand_to_prev(decl, kw.start_u32())
    }

    fn looks_like_pattern_synonym(&self) -> HaskellFlag {
        let next = self.peek(1_usize);
        if next.kind == HaskellLexKind::ConId {
            return HaskellFlag::Yes;
        }
        if next.kind == HaskellLexKind::LParen {
            let after = self.skip_delim_at(self.pos.saturating_add(1_usize));
            if matches!(
                self.tok_at(after).kind,
                HaskellLexKind::DoubleColon
                    | HaskellLexKind::Equals
                    | HaskellLexKind::LeftArrow
                    | HaskellLexKind::Comma
            ) {
                return HaskellFlag::Yes;
            }
        }
        if next.kind == HaskellLexKind::VarId
            && matches!(
                self.peek(2_usize).kind,
                HaskellLexKind::ConSym | HaskellLexKind::Backtick
            )
        {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    fn parse_pattern_synonym(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump_as_contextual(HaskellLexKind::KwPattern)?;
        let decl = self.alloc(
            HaskellNodeKind::PatternSynonym,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        append_child(self.draft, parent, decl, child_field)?;
        while self.at_layout_boundary() == HaskellFlag::No {
            let kind = self.cur().kind;
            if matches!(
                kind,
                HaskellLexKind::KwWhere
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                break;
            }
            if matches!(
                kind,
                HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LBrace
            ) {
                self.jump_past_delim();
            } else {
                self.advance();
            }
        }
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::KwWhere
        {
            let where_kw = self.bump();
            expand_end(self.draft, decl, where_kw.end_u32())?;
            let opened = self.open_layout(HsLayoutKind::Where);
            if opened == HaskellFlag::Yes {
                let body_start = self.cur().start_u32();
                let body = self.alloc(
                    HaskellNodeKind::LocalBinds,
                    HaskellField::Binds,
                    body_start,
                    body_start,
                )?;
                self.attach(decl, body, HaskellField::Binds)?;
                self.push_decl(HsDeclFrame::FinishBlockDecl { decl, body });
                self.push_decl(HsDeclFrame::DeclBlockLoop {
                    container: body,
                    child_field: HaskellField::Decl,
                    placement: HsDeclPlacement::NestedBlock,
                });
                return Ok(());
            }
        }
        self.expand_to_prev(decl, kw.start_u32())
    }
}
