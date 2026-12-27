//! Iterative `do`, `mdo`, `rec`, and list-comprehension qualifier parsing steps.

use crate::arena::{HsOptionalIdx, draft_span, expand_end};
use crate::fields::HaskellField;
use crate::frames::{
    HsDeclFrame, HsDeclPlacement, HsExprBlockFrame, HsExprFrame, HsParenContext, HsPatFrame,
};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{NO_NODE, ParseError};

/// Crate-private iterative step methods for `HsExprDoStep`.
pub(crate) trait HsExprDoStep {
    /// Start `do`, `mdo`, or `M.do` block.
    fn start_do(&mut self, do_mod: u32) -> Result<(), ParseError>;
    /// Loop statements inside `HaskellNodeKind::Do` or `HaskellNodeKind::Rec` until layout block ends.
    fn do_stmts_loop(&mut self, do_node: u32) -> Result<(), ParseError>;
    /// Check if `rec` is followed by `{` or an indented statement block (rather than `rec x` function call).
    fn is_rec_block_start(&self) -> HaskellFlag;
    /// Scan current `do` statement at depth 0 to check whether `<-` appears before layout/statement end.
    fn has_do_bind_arrow(&self) -> HaskellFlag;
    /// After `do` bind LHS pattern, expect `<-` and parse RHS expression.
    fn do_bind_after_pat(&mut self, bind: u32) -> Result<(), ParseError>;
    /// Attach `do` bind RHS expression to `HaskellNodeKind::Bind`.
    fn do_bind_after_expr(&mut self, bind: u32) -> Result<(), ParseError>;
    /// Wrap a `do` expression statement in `HaskellNodeKind::Exp` with `HaskellField::Statement`.
    fn do_exp_stmt_done(&mut self, do_node: u32) -> Result<(), ParseError>;
    /// After `let binds` inside `do`: if `in` follows, parse `LetIn` expression stmt; else emit `HaskellNodeKind::Let`.
    fn do_let_after_binds(
        &mut self,
        do_node: u32,
        binds: u32,
        let_start: u32,
    ) -> Result<(), ParseError>;
    /// Loop comma/pipe-separated qualifiers of a `ListComprehension` until `]`.
    fn comp_quals_loop(&mut self, comp: u32, quals: u32) -> Result<(), ParseError>;
    /// Scan at depth 0 inside `[e | ...]` for `<-` before `,`, `|`, `]`, or nested block expression.
    fn has_comp_arrow(&self) -> HaskellFlag;
    /// Check whether `let` in comprehension is followed by `in` before `,`, `|`, `]`.
    fn has_top_level_in_before_comp_sep(&self) -> HaskellFlag;
    /// After comprehension generator LHS pattern, expect `<-` and parse RHS expression.
    fn comp_gen_after_pat(&mut self, quals: u32, gen_node: u32) -> Result<(), ParseError>;
    /// Promote depth-0 `by`/`using` contextual keywords within a `then ...` transform qualifier.
    fn promote_transform_keywords(&mut self) -> Result<(), ParseError>;
    /// Attach expression to `Generator`/`Transform`, or wrap guard expression in `HaskellNodeKind::Boolean`.
    fn comp_qual_after_expr(&mut self, quals: u32, gen_node: u32) -> Result<(), ParseError>;
}

impl HsExprDoStep for HsParserState<'_> {
    fn start_do(&mut self, do_mod: u32) -> Result<(), ParseError> {
        let kw = self.bump();
        let start = if do_mod == NO_NODE {
            kw.start_u32()
        } else {
            draft_span(self.draft, do_mod)?.0
        };
        let do_node = self.alloc(HaskellNodeKind::Do, HaskellField::None, start, kw.end_u32())?;
        if do_mod != NO_NODE {
            self.attach(do_node, do_mod, HaskellField::None)?;
        }
        let opened = self.open_layout(HsLayoutKind::Do);
        if opened == HaskellFlag::No {
            self.result = HsOptionalIdx::At(do_node);
            return Ok(());
        }
        self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
        Ok(())
    }

    fn do_stmts_loop(&mut self, do_node: u32) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            let end = self.close_layout()?;
            expand_end(self.draft, do_node, end)?;
            self.result = HsOptionalIdx::At(do_node);
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::KwLet {
            let kw = self.bump();
            let binds_start = self.cur().start_u32();
            let binds = self.alloc(
                HaskellNodeKind::LocalBinds,
                HaskellField::Binds,
                binds_start,
                binds_start,
            )?;
            let opened = self.open_layout(HsLayoutKind::Let);
            self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
            self.push_block(HsExprBlockFrame::DoLetAfterBinds {
                do_node,
                binds,
                let_start: kw.start_u32(),
            });
            if opened == HaskellFlag::Yes {
                self.push_decl(HsDeclFrame::DeclBlockLoop {
                    container: binds,
                    child_field: HaskellField::Decl,
                    placement: HsDeclPlacement::NestedBlock,
                });
            }
            return Ok(());
        }

        if self.is_contextual("rec")? == HaskellFlag::Yes
            && self.is_rec_block_start() == HaskellFlag::Yes
        {
            let kw = self.bump_as_contextual(HaskellLexKind::KwRec)?;
            let rec_node = self.alloc(
                HaskellNodeKind::Rec,
                HaskellField::Statement,
                kw.start_u32(),
                kw.end_u32(),
            )?;
            self.attach(do_node, rec_node, HaskellField::Statement)?;
            let opened = self.open_layout(HsLayoutKind::Do);
            self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
            if opened == HaskellFlag::Yes {
                self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node: rec_node });
            }
            return Ok(());
        }

        if self.has_do_bind_arrow() == HaskellFlag::Yes {
            let bind_start = self.cur().start_u32();
            let bind = self.alloc(
                HaskellNodeKind::Bind,
                HaskellField::Statement,
                bind_start,
                bind_start,
            )?;
            self.attach(do_node, bind, HaskellField::Statement)?;
            self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
            self.push_block(HsExprBlockFrame::DoBindAfterPat { bind });
            self.push_pat(HsPatFrame::StartPatFull);
            return Ok(());
        }

        self.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
        self.push_block(HsExprBlockFrame::DoExpStmtDone { do_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn is_rec_block_start(&self) -> HaskellFlag {
        let next = self.peek(1_usize);
        if next.kind == HaskellLexKind::LBrace {
            return HaskellFlag::Yes;
        }
        if next.is_line_start() == HaskellFlag::Yes
            && next.col > self.cur().col
            && !matches!(
                next.kind,
                HaskellLexKind::LeftArrow | HaskellLexKind::Equals
            )
        {
            return HaskellFlag::Yes;
        }
        HaskellFlag::No
    }

    fn has_do_bind_arrow(&self) -> HaskellFlag {
        let col = self.active_implicit_col();
        let mut idx = self.pos;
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
            if tok.kind == HaskellLexKind::LeftArrow {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Semicolon
                    | HaskellLexKind::Eof
                    | HaskellLexKind::RBrace
                    | HaskellLexKind::RParen
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::RUnboxed
                    | HaskellLexKind::KwDo
                    | HaskellLexKind::KwMdo
                    | HaskellLexKind::KwCase
                    | HaskellLexKind::KwOf
                    | HaskellLexKind::KwLet
                    | HaskellLexKind::KwIn
                    | HaskellLexKind::KwIf
                    | HaskellLexKind::KwThen
                    | HaskellLexKind::KwElse
                    | HaskellLexKind::KwWhere
                    | HaskellLexKind::Backslash
                    | HaskellLexKind::Equals
                    | HaskellLexKind::Arrow
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn do_bind_after_pat(&mut self, bind: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(bind, pat_node, HaskellField::Pattern)?;
        self.expect_token(HaskellLexKind::LeftArrow)?;
        self.push_block(HsExprBlockFrame::DoBindAfterExpr { bind });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn do_bind_after_expr(&mut self, bind: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(bind, expr, HaskellField::Expression)
    }

    fn do_exp_stmt_done(&mut self, do_node: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        let (start, end) = draft_span(self.draft, expr)?;
        let exp_node = self.alloc(HaskellNodeKind::Exp, HaskellField::Statement, start, end)?;
        self.attach(exp_node, expr, HaskellField::None)?;
        self.attach(do_node, exp_node, HaskellField::Statement)
    }

    fn do_let_after_binds(
        &mut self,
        do_node: u32,
        binds: u32,
        let_start: u32,
    ) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::KwIn {
            self.advance();
            let (_, binds_end) = draft_span(self.draft, binds)?;
            let let_in = self.alloc(
                HaskellNodeKind::LetIn,
                HaskellField::None,
                let_start,
                binds_end.max(let_start),
            )?;
            self.attach(let_in, binds, HaskellField::Binds)?;
            self.push_block(HsExprBlockFrame::DoExpStmtDone { do_node });
            self.push_block(HsExprBlockFrame::LetAfterBody { let_node: let_in });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        let (_, binds_end) = draft_span(self.draft, binds)?;
        let let_stmt = self.alloc(
            HaskellNodeKind::Let,
            HaskellField::Statement,
            let_start,
            binds_end.max(let_start),
        )?;
        self.attach(let_stmt, binds, HaskellField::Binds)?;
        self.attach(do_node, let_stmt, HaskellField::Statement)
    }

    fn comp_quals_loop(&mut self, comp: u32, quals: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::RBracket {
            let close = self.bump();
            expand_end(self.draft, comp, close.end_u32())?;
            self.result = HsOptionalIdx::At(comp);
            return Ok(());
        }
        if matches!(
            self.cur().kind,
            HaskellLexKind::Comma | HaskellLexKind::Pipe
        ) {
            self.advance();
            if self.cur().kind == HaskellLexKind::RBracket {
                let close = self.bump();
                expand_end(self.draft, comp, close.end_u32())?;
                self.result = HsOptionalIdx::At(comp);
                return Ok(());
            }
        }

        if self.cur().kind == HaskellLexKind::KwLet
            && self.has_top_level_in_before_comp_sep() == HaskellFlag::No
        {
            let kw = self.bump();
            let let_q = self.alloc(
                HaskellNodeKind::Let,
                HaskellField::Qualifier,
                kw.start_u32(),
                kw.end_u32(),
            )?;
            let binds_start = self.cur().start_u32();
            let binds = self.alloc(
                HaskellNodeKind::LocalBinds,
                HaskellField::Binds,
                binds_start,
                binds_start,
            )?;
            self.attach(let_q, binds, HaskellField::Binds)?;
            self.attach(quals, let_q, HaskellField::Qualifier)?;
            let opened = self.open_layout(HsLayoutKind::Let);
            self.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
            if opened == HaskellFlag::Yes {
                self.push_decl(HsDeclFrame::DeclBlockLoop {
                    container: binds,
                    child_field: HaskellField::Decl,
                    placement: HsDeclPlacement::NestedBlock,
                });
            }
            return Ok(());
        }

        if self.cur().kind == HaskellLexKind::KwThen {
            let kw = self.bump();
            let tr = self.alloc(
                HaskellNodeKind::Transform,
                HaskellField::Qualifier,
                kw.start_u32(),
                kw.end_u32(),
            )?;
            self.attach(quals, tr, HaskellField::Qualifier)?;
            if self.is_contextual("group")? == HaskellFlag::Yes {
                self.advance_as_contextual(HaskellLexKind::KwGroup)?;
            }
            self.promote_transform_keywords()?;
            if matches!(
                self.cur().kind,
                HaskellLexKind::KwBy | HaskellLexKind::KwUsing
            ) {
                self.advance();
            }
            self.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
            self.push_block(HsExprBlockFrame::CompQualAfterExpr {
                quals,
                gen_node: tr,
            });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }

        if self.has_comp_arrow() == HaskellFlag::Yes {
            let gen_start = self.cur().start_u32();
            let gen_node = self.alloc(
                HaskellNodeKind::Generator,
                HaskellField::Qualifier,
                gen_start,
                gen_start,
            )?;
            self.attach(quals, gen_node, HaskellField::Qualifier)?;
            self.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
            self.push_block(HsExprBlockFrame::CompGenAfterPat { quals, gen_node });
            self.push_pat(HsPatFrame::StartPatFull);
            return Ok(());
        }

        self.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
        self.push_block(HsExprBlockFrame::CompQualAfterExpr {
            quals,
            gen_node: NO_NODE,
        });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn has_comp_arrow(&self) -> HaskellFlag {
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
            if tok.kind == HaskellLexKind::LeftArrow {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Comma
                    | HaskellLexKind::Pipe
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::Eof
                    | HaskellLexKind::KwDo
                    | HaskellLexKind::KwCase
                    | HaskellLexKind::Backslash
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn has_top_level_in_before_comp_sep(&self) -> HaskellFlag {
        let mut idx = self.pos.saturating_add(1_usize);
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
            if tok.kind == HaskellLexKind::KwIn {
                return HaskellFlag::Yes;
            }
            if matches!(
                tok.kind,
                HaskellLexKind::Comma
                    | HaskellLexKind::Pipe
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::Eof
            ) {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn comp_gen_after_pat(&mut self, quals: u32, gen_node: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(gen_node, pat_node, HaskellField::Pattern)?;
        self.expect_token(HaskellLexKind::LeftArrow)?;
        self.push_block(HsExprBlockFrame::CompQualAfterExpr { quals, gen_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn promote_transform_keywords(&mut self) -> Result<(), ParseError> {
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
            if matches!(
                tok.kind,
                HaskellLexKind::Comma
                    | HaskellLexKind::Pipe
                    | HaskellLexKind::RBracket
                    | HaskellLexKind::Eof
            ) {
                break;
            }
            if tok.kind == HaskellLexKind::VarId {
                match self.tok_text(tok)? {
                    "by" => {
                        let slot = self
                            .tokens
                            .get_mut(idx)
                            .ok_or(ParseError::NodeIndexOverflow { index: idx })?;
                        slot.kind = HaskellLexKind::KwBy;
                    }
                    "using" => {
                        let slot = self
                            .tokens
                            .get_mut(idx)
                            .ok_or(ParseError::NodeIndexOverflow { index: idx })?;
                        slot.kind = HaskellLexKind::KwUsing;
                    }
                    _ => {}
                }
            }
            idx = idx.saturating_add(1_usize);
        }
        Ok(())
    }

    fn comp_qual_after_expr(&mut self, quals: u32, gen_node: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        if gen_node != NO_NODE {
            self.attach(gen_node, expr, HaskellField::Expression)?;
            if matches!(
                self.cur().kind,
                HaskellLexKind::KwBy | HaskellLexKind::KwUsing
            ) {
                self.advance();
                self.push_block(HsExprBlockFrame::CompQualAfterExpr { quals, gen_node });
                self.push_expr(HsExprFrame::StartExpr {
                    paren_ctx: HsParenContext::Plain,
                });
            }
            return Ok(());
        }
        let (start, end) = draft_span(self.draft, expr)?;
        let bool_q = self.alloc(
            HaskellNodeKind::Boolean,
            HaskellField::Qualifier,
            start,
            end,
        )?;
        self.attach(bool_q, expr, HaskellField::None)?;
        self.attach(quals, bool_q, HaskellField::Qualifier)
    }
}
