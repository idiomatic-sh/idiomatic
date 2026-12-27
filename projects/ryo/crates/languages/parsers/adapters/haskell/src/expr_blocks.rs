//! Strictly iterative block expressions: lambdas, `\case`, `if`, `case`, `let..in`, `do`/`mdo`/`rec`, comprehensions.

use crate::arena::{HsOptionalIdx, draft_span, expand_end};
use crate::expr_do::HsExprDoStep as _;
use crate::fields::HaskellField;
use crate::frames::{
    HsAltArity, HsDeclFrame, HsDeclPlacement, HsExprBlockFrame, HsExprFrame, HsLetContext,
    HsMatchDelim, HsParenContext, HsPatFrame,
};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::pat::HsPatStep as _;
use crate::state::HsParserState;
use crate::state_atoms::HsStateAtomStep as _;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{NO_NODE, ParseError};

/// Crate-private iterative step methods for `HsExprBlockStep`.
pub(crate) trait HsExprBlockStep {
    /// Dispatch block-expression `HsExprBlockFrame`s.
    fn step_expr_block(&mut self, frame: HsExprBlockFrame) -> Result<(), ParseError>;
    /// Start parsing `\`, `\case`, `\cases`, `if`, `if |`, `case`, `let ... in`, `do`, `mdo`, or `M.do`.
    fn start_block_expr(&mut self) -> Result<(), ParseError>;
    /// Start `\p1 p2 -> body`, `\case { ... }`, or `\cases { ... }`.
    fn start_lambda(&mut self) -> Result<(), ParseError>;
    /// Collect parameter patterns of `\p1 p2 -> body` until `->`.
    fn lambda_pats_loop(&mut self, lam: u32, pats: u32) -> Result<(), ParseError>;
    /// Append one parameter pattern to `Lambda`'s `Patterns`.
    fn lambda_append_pat(&mut self, pats: u32) -> Result<(), ParseError>;
    /// Attach body expression to `HaskellNodeKind::Lambda`.
    fn finish_lambda(&mut self, lam: u32) -> Result<(), ParseError>;
    /// Start `if c then t else e` or `MultiWayIf` (`if | g1 -> e1 | g2 -> e2`).
    fn start_if(&mut self) -> Result<(), ParseError>;
    /// After `if cond`, consume optional `;` (`DoAndIfThenElse`), expect `then`, parse true branch.
    fn if_after_cond(&mut self, cond_node: u32) -> Result<(), ParseError>;
    /// After `then expr`, consume optional `;`, expect `else`, parse false branch.
    fn if_after_then(&mut self, cond_node: u32) -> Result<(), ParseError>;
    /// Finish `HaskellNodeKind::Conditional` after `else` branch.
    fn if_after_else(&mut self, cond_node: u32) -> Result<(), ParseError>;
    /// Loop `| guards -> expr` branches of `MultiWayIf`.
    fn multi_way_if_loop(&mut self, node: u32) -> Result<(), ParseError>;
    /// Start `case scrut of { alts }`.
    fn start_case(&mut self) -> Result<(), ParseError>;
    /// After `case scrut`, expect `of` and open alternatives layout block.
    fn case_after_scrutinee(&mut self, case_node: u32) -> Result<(), ParseError>;
    /// Open layout block for `case ... of`, `\case`, or `\cases` alternatives (supports `EmptyCase`).
    fn open_case_alternatives(&mut self, owner: u32, arity: HsAltArity) -> Result<(), ParseError>;
    /// Loop case alternatives until layout block ends.
    fn case_alts_loop(
        &mut self,
        owner: u32,
        alts: u32,
        arity: HsAltArity,
    ) -> Result<(), ParseError>;
    /// Attach single pattern to `Alternative`, then parse `-> expr` or `| guards -> expr` and optional `where`.
    fn alt_after_pat(&mut self, alt: u32) -> Result<(), ParseError>;
    /// Loop patterns for one `\cases` alternative until `->` or `|`.
    fn alt_multi_pats_loop(&mut self, alt: u32, pats: u32) -> Result<(), ParseError>;
    /// Append one pattern to `\cases` alternative `Patterns`.
    fn alt_append_pat(&mut self, pats: u32) -> Result<(), ParseError>;
    /// Start `let local_binds in expr`.
    fn start_let_in(&mut self) -> Result<(), ParseError>;
    /// After `let` `LocalBinds` finish: expect `in expr` for `LetIn`, or finish standalone `HaskellNodeKind::Let`.
    fn let_after_binds(
        &mut self,
        let_node: u32,
        binds: u32,
        ctx: HsLetContext,
    ) -> Result<(), ParseError>;
    /// Finish `HaskellNodeKind::LetIn` after its `in expr` body completes.
    fn let_after_body(&mut self, let_node: u32) -> Result<(), ParseError>;
}

impl HsExprBlockStep for HsParserState<'_> {
    fn step_expr_block(&mut self, frame: HsExprBlockFrame) -> Result<(), ParseError> {
        match frame {
            HsExprBlockFrame::CompQualsLoop { comp, quals } => self.comp_quals_loop(comp, quals),
            HsExprBlockFrame::CompGenAfterPat { quals, gen_node } => {
                self.comp_gen_after_pat(quals, gen_node)
            }
            HsExprBlockFrame::CompQualAfterExpr { quals, gen_node } => {
                self.comp_qual_after_expr(quals, gen_node)
            }
            HsExprBlockFrame::LambdaPatsLoop { lam, pats } => self.lambda_pats_loop(lam, pats),
            HsExprBlockFrame::LambdaAppendPat { pats } => self.lambda_append_pat(pats),
            HsExprBlockFrame::FinishLambda { lam } => self.finish_lambda(lam),
            HsExprBlockFrame::IfAfterCond { cond_node } => self.if_after_cond(cond_node),
            HsExprBlockFrame::IfAfterThen { cond_node } => self.if_after_then(cond_node),
            HsExprBlockFrame::IfAfterElse { cond_node } => self.if_after_else(cond_node),
            HsExprBlockFrame::MultiWayIfLoop { node } => self.multi_way_if_loop(node),
            HsExprBlockFrame::CaseAfterScrutinee { case_node } => {
                self.case_after_scrutinee(case_node)
            }
            HsExprBlockFrame::CaseAltsLoop { owner, alts, arity } => {
                self.case_alts_loop(owner, alts, arity)
            }
            HsExprBlockFrame::AltAfterPat { alt } => self.alt_after_pat(alt),
            HsExprBlockFrame::AltMultiPatsLoop { alt, pats } => self.alt_multi_pats_loop(alt, pats),
            HsExprBlockFrame::AltAppendPat { pats } => self.alt_append_pat(pats),
            HsExprBlockFrame::LetAfterBinds {
                let_node,
                binds,
                ctx,
            } => self.let_after_binds(let_node, binds, ctx),
            HsExprBlockFrame::LetAfterBody { let_node } => self.let_after_body(let_node),
            HsExprBlockFrame::DoStmtsLoop { do_node } => self.do_stmts_loop(do_node),
            HsExprBlockFrame::DoBindAfterPat { bind } => self.do_bind_after_pat(bind),
            HsExprBlockFrame::DoBindAfterExpr { bind } => self.do_bind_after_expr(bind),
            HsExprBlockFrame::DoExpStmtDone { do_node } => self.do_exp_stmt_done(do_node),
            HsExprBlockFrame::DoLetAfterBinds {
                do_node,
                binds,
                let_start,
            } => self.do_let_after_binds(do_node, binds, let_start),
        }
    }

    fn start_block_expr(&mut self) -> Result<(), ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::Backslash {
            return self.start_lambda();
        }
        if tok.kind == HaskellLexKind::KwIf {
            return self.start_if();
        }
        if tok.kind == HaskellLexKind::KwCase {
            return self.start_case();
        }
        if tok.kind == HaskellLexKind::KwLet {
            return self.start_let_in();
        }
        if matches!(tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
            return self.start_do(NO_NODE);
        }
        if tok.kind == HaskellLexKind::ConId && self.count_qual_prefix_at(self.pos) > 0_usize {
            let start = tok.start_u32();
            let mod_node = self.parse_module_name(HaskellField::Module)?;
            self.expect_token(HaskellLexKind::Dot)?;
            let do_mod = self.alloc(
                HaskellNodeKind::DoModule,
                HaskellField::None,
                start,
                self.prev_end(),
            )?;
            self.attach(do_mod, mod_node, HaskellField::Module)?;
            return self.start_do(do_mod);
        }
        Err(self.error_here())
    }

    fn start_lambda(&mut self) -> Result<(), ParseError> {
        let bs = self.bump();
        if self.cur().kind == HaskellLexKind::KwCase {
            let kw = self.bump();
            let node = self.alloc(
                HaskellNodeKind::LambdaCase,
                HaskellField::None,
                bs.start_u32(),
                kw.end_u32(),
            )?;
            return self.open_case_alternatives(node, HsAltArity::SinglePattern);
        }
        if self.is_contextual("cases")? == HaskellFlag::Yes {
            let kw = self.bump_as_contextual(HaskellLexKind::KwCases)?;
            let node = self.alloc(
                HaskellNodeKind::LambdaCases,
                HaskellField::None,
                bs.start_u32(),
                kw.end_u32(),
            )?;
            return self.open_case_alternatives(node, HsAltArity::MultiPattern);
        }
        let lam = self.alloc(
            HaskellNodeKind::Lambda,
            HaskellField::None,
            bs.start_u32(),
            bs.end_u32(),
        )?;
        let pat_start = self.cur().start_u32();
        let pats = self.alloc(
            HaskellNodeKind::Patterns,
            HaskellField::Patterns,
            pat_start,
            pat_start,
        )?;
        self.attach(lam, pats, HaskellField::Patterns)?;
        self.push_block(HsExprBlockFrame::LambdaPatsLoop { lam, pats });
        Ok(())
    }

    fn lambda_pats_loop(&mut self, lam: u32, pats: u32) -> Result<(), ParseError> {
        if self.cur().kind == HaskellLexKind::Arrow {
            self.advance();
            self.push_block(HsExprBlockFrame::FinishLambda { lam });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        if self.can_start_pat_atom() == HaskellFlag::No {
            return Err(self.error_here());
        }
        self.push_block(HsExprBlockFrame::LambdaPatsLoop { lam, pats });
        self.push_block(HsExprBlockFrame::LambdaAppendPat { pats });
        self.push_pat(HsPatFrame::StartPatAtom);
        Ok(())
    }

    fn lambda_append_pat(&mut self, pats: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(pats, pat_node, HaskellField::None)
    }

    fn finish_lambda(&mut self, lam: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(lam, expr, HaskellField::Expression)?;
        self.result = HsOptionalIdx::At(lam);
        Ok(())
    }

    fn start_if(&mut self) -> Result<(), ParseError> {
        let kw = self.bump();
        if self.cur().kind == HaskellLexKind::Pipe {
            let node = self.alloc(
                HaskellNodeKind::MultiWayIf,
                HaskellField::None,
                kw.start_u32(),
                kw.end_u32(),
            )?;
            self.push_block(HsExprBlockFrame::MultiWayIfLoop { node });
            return Ok(());
        }
        let cond_node = self.alloc(
            HaskellNodeKind::Conditional,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        self.push_block(HsExprBlockFrame::IfAfterCond { cond_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn if_after_cond(&mut self, cond_node: u32) -> Result<(), ParseError> {
        let cond = self.take_result()?;
        self.attach(cond_node, cond, HaskellField::If)?;
        self.eat_semis();
        self.expect_token(HaskellLexKind::KwThen)?;
        self.push_block(HsExprBlockFrame::IfAfterThen { cond_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn if_after_then(&mut self, cond_node: u32) -> Result<(), ParseError> {
        let then_expr = self.take_result()?;
        self.attach(cond_node, then_expr, HaskellField::Then)?;
        self.eat_semis();
        self.expect_token(HaskellLexKind::KwElse)?;
        self.push_block(HsExprBlockFrame::IfAfterElse { cond_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn if_after_else(&mut self, cond_node: u32) -> Result<(), ParseError> {
        let else_expr = self.take_result()?;
        self.attach(cond_node, else_expr, HaskellField::Else)?;
        self.result = HsOptionalIdx::At(cond_node);
        Ok(())
    }

    fn multi_way_if_loop(&mut self, node: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::No && self.cur().kind == HaskellLexKind::Pipe {
            self.push_block(HsExprBlockFrame::MultiWayIfLoop { node });
            self.push_decl(HsDeclFrame::MatchBranchLoop {
                owner: node,
                delim: HsMatchDelim::Arrow,
            });
            return Ok(());
        }
        self.result = HsOptionalIdx::At(node);
        Ok(())
    }

    fn start_case(&mut self) -> Result<(), ParseError> {
        let kw = self.bump();
        let case_node = self.alloc(
            HaskellNodeKind::Case,
            HaskellField::None,
            kw.start_u32(),
            kw.end_u32(),
        )?;
        self.push_block(HsExprBlockFrame::CaseAfterScrutinee { case_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn case_after_scrutinee(&mut self, case_node: u32) -> Result<(), ParseError> {
        let scrut = self.take_result()?;
        self.attach(case_node, scrut, HaskellField::Expression)?;
        let of_kw = self.expect(HaskellLexKind::KwOf)?;
        expand_end(self.draft, case_node, of_kw.end_u32())?;
        self.open_case_alternatives(case_node, HsAltArity::SinglePattern)
    }

    fn open_case_alternatives(&mut self, owner: u32, arity: HsAltArity) -> Result<(), ParseError> {
        let opened = self.open_layout(HsLayoutKind::Case);
        if opened == HaskellFlag::No {
            self.result = HsOptionalIdx::At(owner);
            return Ok(());
        }
        let alts_start = self.cur().start_u32();
        let alts = self.alloc(
            HaskellNodeKind::Alternatives,
            HaskellField::Alternatives,
            alts_start,
            alts_start,
        )?;
        self.attach(owner, alts, HaskellField::Alternatives)?;
        self.push_block(HsExprBlockFrame::CaseAltsLoop { owner, alts, arity });
        Ok(())
    }

    fn case_alts_loop(
        &mut self,
        owner: u32,
        alts: u32,
        arity: HsAltArity,
    ) -> Result<(), ParseError> {
        self.eat_semis();
        if self.at_block_end() == HaskellFlag::Yes {
            let end = self.close_layout()?;
            expand_end(self.draft, alts, end)?;
            expand_end(self.draft, owner, end)?;
            self.result = HsOptionalIdx::At(owner);
            return Ok(());
        }
        let alt_start = self.cur().start_u32();
        let alt = self.alloc(
            HaskellNodeKind::Alternative,
            HaskellField::Alternative,
            alt_start,
            alt_start,
        )?;
        self.attach(alts, alt, HaskellField::Alternative)?;
        self.push_block(HsExprBlockFrame::CaseAltsLoop { owner, alts, arity });
        if arity == HsAltArity::MultiPattern {
            let pats = self.alloc(
                HaskellNodeKind::Patterns,
                HaskellField::Patterns,
                alt_start,
                alt_start,
            )?;
            self.attach(alt, pats, HaskellField::Patterns)?;
            self.push_block(HsExprBlockFrame::AltMultiPatsLoop { alt, pats });
            return Ok(());
        }
        self.push_block(HsExprBlockFrame::AltAfterPat { alt });
        self.push_pat(HsPatFrame::StartPatFull);
        Ok(())
    }

    fn alt_after_pat(&mut self, alt: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(alt, pat_node, HaskellField::Pattern)?;
        self.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: alt,
            delim: HsMatchDelim::Arrow,
        });
        Ok(())
    }

    fn alt_multi_pats_loop(&mut self, alt: u32, pats: u32) -> Result<(), ParseError> {
        if matches!(
            self.cur().kind,
            HaskellLexKind::Arrow | HaskellLexKind::Pipe
        ) {
            self.push_decl(HsDeclFrame::MatchesAndWhere {
                owner: alt,
                delim: HsMatchDelim::Arrow,
            });
            return Ok(());
        }
        if self.can_start_pat_atom() == HaskellFlag::No {
            return Err(self.error_here());
        }
        self.push_block(HsExprBlockFrame::AltMultiPatsLoop { alt, pats });
        self.push_block(HsExprBlockFrame::AltAppendPat { pats });
        self.push_pat(HsPatFrame::StartPatAtom);
        Ok(())
    }

    fn alt_append_pat(&mut self, pats: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(pats, pat_node, HaskellField::None)
    }

    fn start_let_in(&mut self) -> Result<(), ParseError> {
        let kw = self.bump();
        let let_node = self.alloc(
            HaskellNodeKind::LetIn,
            HaskellField::None,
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
        let opened = self.open_layout(HsLayoutKind::Let);
        self.push_block(HsExprBlockFrame::LetAfterBinds {
            let_node,
            binds,
            ctx: HsLetContext::LetIn,
        });
        if opened == HaskellFlag::Yes {
            self.attach(let_node, binds, HaskellField::Binds)?;
            self.push_decl(HsDeclFrame::DeclBlockLoop {
                container: binds,
                child_field: HaskellField::Decl,
                placement: HsDeclPlacement::NestedBlock,
            });
        }
        Ok(())
    }

    fn let_after_binds(
        &mut self,
        let_node: u32,
        binds: u32,
        ctx: HsLetContext,
    ) -> Result<(), ParseError> {
        let (_, binds_end) = draft_span(self.draft, binds)?;
        expand_end(self.draft, let_node, binds_end)?;
        if ctx == HsLetContext::Stmt {
            self.result = HsOptionalIdx::At(let_node);
            return Ok(());
        }
        self.expect_token(HaskellLexKind::KwIn)?;
        self.push_block(HsExprBlockFrame::LetAfterBody { let_node });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn let_after_body(&mut self, let_node: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(let_node, expr, HaskellField::Expression)?;
        self.result = HsOptionalIdx::At(let_node);
        Ok(())
    }
}
