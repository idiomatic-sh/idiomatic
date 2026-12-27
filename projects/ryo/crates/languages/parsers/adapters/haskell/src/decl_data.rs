//! Strictly iterative `data`, `data family`, `data instance`, `newtype`, ADT/GADT constructor parser (`NP-03`, `NP-04`).

use crate::arena::{append_child, draft_span, expand_end};
use crate::decl_data_con::HsDeclDataConStep as _;
use crate::fields::HaskellField;
use crate::frames::{HsDeclFrame, HsTypeFrame};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind, HsLayoutMode};
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsDeclDataStep`.
pub(crate) trait HsDeclDataStep {
    /// Parse `data`, `data family`, or `data instance`.
    fn parse_data_decl(&mut self, parent: u32, child_field: HaskellField)
    -> Result<(), ParseError>;
    /// Parse `data family Name params [:: Kind]` without opaque skipping (`NP-03`).
    fn parse_data_family_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError>;
    /// Parse `newtype [instance] [Context =>] Name tparams = Con arg [deriving ...]`.
    fn parse_newtype_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError>;
    /// Parse optional `forall` and `Context =>` before a `data`/`newtype` head, then schedule `DataHeadAfterContext`.
    fn start_data_or_newtype_head(
        &mut self,
        decl: u32,
        is_newtype: HaskellFlag,
    ) -> Result<(), ParseError>;
    /// Attach one parsed `data`/`newtype` head context constraint and expect `=>`.
    fn data_head_attach_constraint(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Parse `data`/`newtype` head name, type parameters, optional kind signature, body, and deriving clauses.
    fn data_head_after_context(
        &mut self,
        decl: u32,
        is_newtype: HaskellFlag,
    ) -> Result<(), ParseError>;
    /// Parse type parameters and optional `:: Kind` on a `data`/`newtype`/`data family` head.
    fn parse_data_head_params(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Parse `= constructors`, `where gadt_constructors`, and trailing `deriving` clauses on `DataType` / `DataInstance`.
    fn parse_data_body_and_deriving(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Start one `|`-separated ADT constructor and schedule `DataConAfterOne`.
    fn data_con_loop(&mut self, decl: u32, cons: u32) -> Result<(), ParseError>;
    /// After one ADT constructor finishes, continue on `|` or transition to `DerivingLoop`.
    fn data_con_after_one(&mut self, decl: u32, cons: u32) -> Result<(), ParseError>;
    /// After a `newtype` constructor finishes, transition to `DerivingLoop`.
    fn finish_newtype_con(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Open GADT `where` constructor block (`data Expr a where ...`).
    fn start_gadt_constructors(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Iteratively parse GADT constructors inside `gcons` without `skip_to_decl_end` (`NP-03`).
    fn gadt_cons_loop(&mut self, decl: u32, gcons: u32) -> Result<(), ParseError>;
    /// After `{ fields }` in a GADT record constructor, expect `->` and parse the result type.
    fn gadt_record_after_fields(&mut self, gc: u32) -> Result<(), ParseError>;
    /// Parse one optional `forall ... .` quantifier prefix onto `owner`.
    fn parse_optional_decl_forall(&mut self, owner: u32) -> Result<(), ParseError>;
    /// Parse the declared type constructor name of `data`/`newtype`/`data family` if present here.
    fn parse_data_head_name(&mut self, decl: u32) -> Result<(), ParseError>;
    /// Check whether a GADT constructor body after `::` uses record `{ ... } -> Res` form.
    fn is_gadt_record_body_here(&self) -> Result<HaskellFlag, ParseError>;
    /// Check if `=>` appears before `=`, `where`, `deriving`, or layout boundary in a `data` head.
    fn has_top_level_fat_arrow_in_head(&self) -> HaskellFlag;
}

impl HsDeclDataStep for HsParserState<'_> {
    fn parse_data_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        if self.is_contextual("family")? == HaskellFlag::Yes {
            let fam_kw = self.bump_as_contextual(HaskellLexKind::KwFamily)?;
            return self.parse_data_family_decl(
                parent,
                child_field,
                kw.start_u32(),
                fam_kw.end_u32(),
            );
        }
        let kind = if self.cur().kind == HaskellLexKind::KwInstance {
            self.advance();
            HaskellNodeKind::DataInstance
        } else {
            HaskellNodeKind::DataType
        };
        let decl = self.alloc(kind, HaskellField::None, kw.start_u32(), kw.end_u32())?;
        append_child(self.draft, parent, decl, child_field)?;
        self.start_data_or_newtype_head(decl, HaskellFlag::No)
    }

    fn parse_data_family_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
        kw_start: u32,
        kw_end: u32,
    ) -> Result<(), ParseError> {
        let node = self.alloc(
            HaskellNodeKind::DataFamily,
            HaskellField::None,
            kw_start,
            kw_end,
        )?;
        append_child(self.draft, parent, node, child_field)?;
        self.parse_data_head_name(node)?;
        self.parse_data_head_params(node)?;
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            self.advance();
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl: node,
                field: HaskellField::Kind,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }
        self.expand_to_prev(node, kw_start)
    }

    fn parse_newtype_decl(
        &mut self,
        parent: u32,
        child_field: HaskellField,
    ) -> Result<(), ParseError> {
        let kw = self.bump();
        let kind = if self.cur().kind == HaskellLexKind::KwInstance {
            self.advance();
            HaskellNodeKind::DataInstance
        } else {
            HaskellNodeKind::Newtype
        };
        let decl = self.alloc(kind, HaskellField::None, kw.start_u32(), kw.end_u32())?;
        append_child(self.draft, parent, decl, child_field)?;
        self.start_data_or_newtype_head(decl, HaskellFlag::Yes)
    }

    fn start_data_or_newtype_head(
        &mut self,
        decl: u32,
        is_newtype: HaskellFlag,
    ) -> Result<(), ParseError> {
        self.parse_optional_decl_forall(decl)?;
        if self.has_top_level_fat_arrow_in_head() == HaskellFlag::Yes {
            self.push_decl(HsDeclFrame::DataHeadAfterContext { decl, is_newtype });
            self.push_decl(HsDeclFrame::DataHeadAttachConstraint { decl });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }
        self.data_head_after_context(decl, is_newtype)
    }

    fn data_head_attach_constraint(&mut self, decl: u32) -> Result<(), ParseError> {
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

    fn data_head_after_context(
        &mut self,
        decl: u32,
        is_newtype: HaskellFlag,
    ) -> Result<(), ParseError> {
        self.parse_optional_decl_forall(decl)?;
        if self.has_top_level_fat_arrow_in_head() == HaskellFlag::Yes {
            self.push_decl(HsDeclFrame::DataHeadAfterContext { decl, is_newtype });
            self.push_decl(HsDeclFrame::DataHeadAttachConstraint { decl });
            self.push_type(HsTypeFrame::StartTypeConstraint);
            return Ok(());
        }
        self.parse_data_head_name(decl)?;
        self.parse_data_head_params(decl)?;

        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::DoubleColon
        {
            // Kind signature on data/newtype head (e.g., `data Expr a :: Type where ...`).
            // Parse the kind iteratively, then continue with body/deriving on return?
            // If `=` or `where` follows the kind signature, parse kind up to `=`/`where`!
            self.advance();
            self.push_decl(HsDeclFrame::DataHeadAfterContext { decl, is_newtype });
            self.push_decl(HsDeclFrame::AttachDeclType {
                decl,
                field: HaskellField::Kind,
            });
            self.push_type(HsTypeFrame::StartTypeFull);
            return Ok(());
        }

        if is_newtype == HaskellFlag::Yes {
            if self.at_layout_boundary() == HaskellFlag::No
                && self.cur().kind == HaskellLexKind::Equals
            {
                self.advance();
                let nc_start = self.cur().start_u32();
                let nc = self.alloc(
                    HaskellNodeKind::NewtypeConstructor,
                    HaskellField::Constructor,
                    nc_start,
                    nc_start,
                )?;
                self.attach(decl, nc, HaskellField::Constructor)?;
                self.push_decl(HsDeclFrame::FinishNewtypeCon { decl });
                return self.start_one_data_constructor(nc);
            }
            if self.at_layout_boundary() == HaskellFlag::No
                && self.cur().kind == HaskellLexKind::KwWhere
            {
                return self.start_gadt_constructors(decl);
            }
            self.push_decl(HsDeclFrame::DerivingLoop { decl });
            return Ok(());
        }

        self.parse_data_body_and_deriving(decl)
    }

    fn parse_data_head_params(&mut self, decl: u32) -> Result<(), ParseError> {
        let mut params_node = crate::arena::HsOptionalIdx::Absent;
        while self.at_layout_boundary() == HaskellFlag::No {
            let kind = self.cur().kind;
            if matches!(
                kind,
                HaskellLexKind::Equals
                    | HaskellLexKind::DoubleColon
                    | HaskellLexKind::KwWhere
                    | HaskellLexKind::KwDeriving
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                break;
            }
            let p_start = self.cur().start_u32();
            let param = if matches!(
                kind,
                HaskellLexKind::LParen
                    | HaskellLexKind::LBracket
                    | HaskellLexKind::LBrace
                    | HaskellLexKind::LUnboxed
            ) {
                self.jump_past_delim();
                let p_kind = if kind == HaskellLexKind::LBrace {
                    HaskellNodeKind::Inferred
                } else {
                    HaskellNodeKind::TypeBinder
                };
                self.alloc(p_kind, HaskellField::None, p_start, self.prev_end())?
            } else if kind == HaskellLexKind::At {
                let at_tok = self.bump();
                let end = if self.cur().kind == HaskellLexKind::Eof {
                    at_tok.end_u32()
                } else {
                    self.bump().end_u32()
                };
                self.alloc(HaskellNodeKind::Invisible, HaskellField::None, p_start, end)?
            } else if kind == HaskellLexKind::ConId && self.count_qual_prefix_at(self.pos) > 0_usize
            {
                self.parse_qualified_ident(HaskellField::None)?
            } else {
                let tok = self.bump();
                let node_kind = if tok.kind == HaskellLexKind::ConId {
                    HaskellNodeKind::Constructor
                } else if tok.kind == HaskellLexKind::ConSym {
                    HaskellNodeKind::ConstructorOperator
                } else if tok.kind == HaskellLexKind::VarSym {
                    HaskellNodeKind::Operator
                } else if tok.kind == HaskellLexKind::Underscore {
                    HaskellNodeKind::Wildcard
                } else {
                    HaskellNodeKind::Variable
                };
                self.alloc(
                    node_kind,
                    HaskellField::None,
                    tok.start_u32(),
                    tok.end_u32(),
                )?
            };
            let container = match params_node {
                crate::arena::HsOptionalIdx::At(idx) => idx,
                crate::arena::HsOptionalIdx::Absent => {
                    let container = self.alloc(
                        HaskellNodeKind::TypeParams,
                        HaskellField::None,
                        p_start,
                        p_start,
                    )?;
                    self.attach(decl, container, HaskellField::None)?;
                    params_node = crate::arena::HsOptionalIdx::At(container);
                    container
                }
            };
            self.attach(container, param, HaskellField::None)?;
        }
        Ok(())
    }

    fn parse_data_body_and_deriving(&mut self, decl: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Equals
        {
            let eq = self.bump();
            let cons = self.alloc(
                HaskellNodeKind::DataConstructors,
                HaskellField::Constructors,
                eq.end_u32(),
                eq.end_u32(),
            )?;
            self.attach(decl, cons, HaskellField::Constructors)?;
            self.push_decl(HsDeclFrame::DataConLoop { decl, cons });
            return Ok(());
        }
        if self.at_layout_boundary() == HaskellFlag::No
            && self.cur().kind == HaskellLexKind::KwWhere
        {
            return self.start_gadt_constructors(decl);
        }
        self.push_decl(HsDeclFrame::DerivingLoop { decl });
        Ok(())
    }

    fn data_con_loop(&mut self, decl: u32, cons: u32) -> Result<(), ParseError> {
        let start = self.cur().start_u32();
        let dc = self.alloc(
            HaskellNodeKind::DataConstructor,
            HaskellField::Constructor,
            start,
            start,
        )?;
        self.attach(cons, dc, HaskellField::Constructor)?;
        self.push_decl(HsDeclFrame::DataConAfterOne { decl, cons });
        self.start_one_data_constructor(dc)
    }

    fn data_con_after_one(&mut self, decl: u32, cons: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Pipe {
            self.advance();
            self.push_decl(HsDeclFrame::DataConLoop { decl, cons });
            return Ok(());
        }
        let (_, cons_end) = draft_span(self.draft, cons)?;
        expand_end(self.draft, decl, cons_end)?;
        self.push_decl(HsDeclFrame::DerivingLoop { decl });
        Ok(())
    }

    fn finish_newtype_con(&mut self, decl: u32) -> Result<(), ParseError> {
        let end = self.prev_end();
        expand_end(self.draft, decl, end)?;
        self.push_decl(HsDeclFrame::DerivingLoop { decl });
        Ok(())
    }

    fn start_gadt_constructors(&mut self, decl: u32) -> Result<(), ParseError> {
        let where_kw = self.bump();
        expand_end(self.draft, decl, where_kw.end_u32())?;
        let opened = self.open_layout(HsLayoutKind::DeclBlock);
        if opened == HaskellFlag::No {
            self.push_decl(HsDeclFrame::DerivingLoop { decl });
            return Ok(());
        }
        let block_start = self.cur().start_u32();
        let gcons = self.alloc(
            HaskellNodeKind::GadtConstructors,
            HaskellField::Constructors,
            block_start,
            block_start,
        )?;
        self.attach(decl, gcons, HaskellField::Constructors)?;
        self.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
        Ok(())
    }

    fn gadt_cons_loop(&mut self, decl: u32, gcons: u32) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            let end = self.close_layout()?;
            expand_end(self.draft, gcons, end)?;
            expand_end(self.draft, decl, end)?;
            self.push_decl(HsDeclFrame::DerivingLoop { decl });
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::KwDeriving
            && matches!(
                self.layout.last().map(|entry| entry.mode),
                Some(HsLayoutMode::Implicit(_))
            )
        {
            let end = self.close_layout()?;
            expand_end(self.draft, gcons, end)?;
            expand_end(self.draft, decl, end)?;
            self.push_decl(HsDeclFrame::DerivingLoop { decl });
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
            self.attach(gcons, pnode, HaskellField::None)?;
            self.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
            return Ok(());
        }

        let con_start = self.cur().start_u32();
        let gc = self.alloc(
            HaskellNodeKind::GadtConstructor,
            HaskellField::Constructor,
            con_start,
            con_start,
        )?;
        self.attach(gcons, gc, HaskellField::Constructor)?;
        self.parse_gadt_con_names(gc)?;
        self.expect_token(HaskellLexKind::DoubleColon)?;

        self.push_decl(HsDeclFrame::GadtConsLoop { decl, gcons });
        if self.is_gadt_record_body_here()? == HaskellFlag::Yes {
            self.parse_optional_decl_forall(gc)?;
            if self.has_top_level_fat_arrow_before_brace() == HaskellFlag::Yes {
                // Record GADT with context: parse context then `{ fields } -> Res`.
                self.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
                // Wait for `{` after context attachment.
                self.push_decl(HsDeclFrame::DataConBody { dc: gc });
                self.push_decl(HsDeclFrame::DataConAttachConstraint { dc: gc });
                self.push_type(HsTypeFrame::StartTypeConstraint);
                return Ok(());
            }
            let open = self.expect(HaskellLexKind::LBrace)?;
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
            self.attach(gc, rec, HaskellField::Fields)?;
            self.push_decl(HsDeclFrame::GadtRecordAfterFields { gc });
            self.push_decl(HsDeclFrame::RecordConFieldsLoop { rec, fields });
            return Ok(());
        }

        self.push_decl(HsDeclFrame::AttachDeclType {
            decl: gc,
            field: HaskellField::Type,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn gadt_record_after_fields(&mut self, gc: u32) -> Result<(), ParseError> {
        self.expect_token(HaskellLexKind::Arrow)?;
        self.push_decl(HsDeclFrame::AttachDeclType {
            decl: gc,
            field: HaskellField::Result,
        });
        self.push_type(HsTypeFrame::StartTypeFull);
        Ok(())
    }

    fn parse_optional_decl_forall(&mut self, owner: u32) -> Result<(), ParseError> {
        if self.cur().kind != HaskellLexKind::KwForallUnicode
            && self.is_contextual("forall")? == HaskellFlag::No
        {
            return Ok(());
        }
        let kw = if self.cur().kind == HaskellLexKind::KwForallUnicode {
            self.bump()
        } else {
            self.bump_as_contextual(HaskellLexKind::KwForall)?
        };
        let fa = self.alloc(
            HaskellNodeKind::Forall,
            HaskellField::Forall,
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
        while !matches!(self.cur().kind, HaskellLexKind::Dot | HaskellLexKind::Eof) {
            if self.at_layout_boundary() == HaskellFlag::Yes {
                break;
            }
            let tok = self.cur();
            if tok.kind == HaskellLexKind::LParen || tok.kind == HaskellLexKind::LBrace {
                self.jump_past_delim();
                let kind = if tok.kind == HaskellLexKind::LBrace {
                    HaskellNodeKind::Inferred
                } else {
                    HaskellNodeKind::TypeBinder
                };
                let binder =
                    self.alloc(kind, HaskellField::None, tok.start_u32(), self.prev_end())?;
                self.attach(qvars, binder, HaskellField::None)?;
                has_vars = HaskellFlag::Yes;
                continue;
            }
            let id = self.bump();
            let var = self.alloc(
                HaskellNodeKind::Variable,
                HaskellField::None,
                id.start_u32(),
                id.end_u32(),
            )?;
            self.attach(qvars, var, HaskellField::None)?;
            has_vars = HaskellFlag::Yes;
        }
        if has_vars == HaskellFlag::Yes {
            self.attach(fa, qvars, HaskellField::Variables)?;
        }
        let dot = self.expect(HaskellLexKind::Dot)?;
        expand_end(self.draft, fa, dot.end_u32())?;
        self.attach(owner, fa, HaskellField::Forall)
    }

    fn is_gadt_record_body_here(&self) -> Result<HaskellFlag, ParseError> {
        let mut idx = self.pos;
        let col = self.active_implicit_col();
        let mut in_forall = HaskellFlag::No;
        while idx < self.tokens.len() {
            let tok = self.tok_at(idx);
            if idx > self.pos
                && col > 0_u32
                && tok.is_line_start() == HaskellFlag::Yes
                && tok.col <= col
            {
                return Ok(HaskellFlag::No);
            }
            if in_forall == HaskellFlag::Yes {
                if tok.kind == HaskellLexKind::Dot {
                    in_forall = HaskellFlag::No;
                    idx = idx.saturating_add(1_usize);
                } else if matches!(tok.kind, HaskellLexKind::LParen | HaskellLexKind::LBrace) {
                    idx = self.skip_delim_at(idx);
                } else if matches!(
                    tok.kind,
                    HaskellLexKind::Eof | HaskellLexKind::Semicolon | HaskellLexKind::RBrace
                ) {
                    return Ok(HaskellFlag::No);
                } else {
                    idx = idx.saturating_add(1_usize);
                }
                continue;
            }
            if tok.kind == HaskellLexKind::LBrace {
                return Ok(HaskellFlag::Yes);
            }
            if tok.kind == HaskellLexKind::KwForallUnicode
                || (tok.kind == HaskellLexKind::VarId && self.tok_text(tok)? == "forall")
            {
                in_forall = HaskellFlag::Yes;
                idx = idx.saturating_add(1_usize);
                continue;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::LParen | HaskellLexKind::LBracket | HaskellLexKind::LUnboxed
            ) {
                idx = self.skip_delim_at(idx);
                continue;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Arrow
                    | HaskellLexKind::Semicolon
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::Eof
            ) {
                return Ok(HaskellFlag::No);
            }
            idx = idx.saturating_add(1_usize);
        }
        Ok(HaskellFlag::No)
    }

    fn has_top_level_fat_arrow_in_head(&self) -> HaskellFlag {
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
                HaskellLexKind::Equals
                    | HaskellLexKind::DoubleColon
                    | HaskellLexKind::KwWhere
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

    fn parse_data_head_name(&mut self, decl: u32) -> Result<(), ParseError> {
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            let qual = self.parse_qualified_ident(HaskellField::Name)?;
            return self.attach(decl, qual, HaskellField::Name);
        }
        if self.cur().kind == HaskellLexKind::ConId {
            let name_tok = self.bump();
            let name = self.alloc(
                HaskellNodeKind::Constructor,
                HaskellField::Name,
                name_tok.start_u32(),
                name_tok.end_u32(),
            )?;
            return self.attach(decl, name, HaskellField::Name);
        }
        if self.cur().kind == HaskellLexKind::LParen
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
            return self.attach(decl, pid, HaskellField::Name);
        }
        Ok(())
    }
}
