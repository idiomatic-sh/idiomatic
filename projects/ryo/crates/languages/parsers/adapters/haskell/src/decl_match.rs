//! Strictly iterative match-branch, guard, and `where`-clause parser for functions, bindings, and case alternatives.

use crate::arena::{draft_node, draft_span, expand_end, expand_span};
use crate::fields::HaskellField;
use crate::frames::{
    HsDeclFrame, HsDeclPlacement, HsExprFrame, HsMatchDelim, HsParenContext, HsPatFrame,
};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{LeafClass, NO_NODE, ParseError};

/// Crate-private iterative step methods for `HsDeclMatchStep`.
pub(crate) trait HsDeclMatchStep {
    /// Schedule match branches (`= expr` or `| guards = expr`) followed by optional `where`.
    fn matches_and_where(&mut self, owner: u32, delim: HsMatchDelim) -> Result<(), ParseError>;
    /// Loop guarded `| g1, g2 = expr` (or `-> expr`) branches on `owner`.
    fn match_branch_loop(&mut self, owner: u32, delim: HsMatchDelim) -> Result<(), ParseError>;
    /// Consume one leading `|` and schedule its guard list, RHS expression, and subsequent branch loop.
    fn start_guarded_match_branch(
        &mut self,
        owner: u32,
        delim: HsMatchDelim,
    ) -> Result<(), ParseError>;
    /// Loop comma-separated guard items inside `HaskellNodeKind::Guards` until `delim` (`=` or `->`), then start RHS expr.
    fn guards_loop(
        &mut self,
        guards: u32,
        match_node: u32,
        delim: HsMatchDelim,
    ) -> Result<(), ParseError>;
    /// Scan at depth 0 inside a guard for `<-` before `,`, `delim_kind`, or nested block.
    fn has_arrow_before_guard_sep(&self, delim_kind: HaskellLexKind) -> HaskellFlag;
    /// Scan at depth 0 inside a `let` guard for `in` before `,` or `delim_kind`.
    fn has_in_before_guard_sep(&self, delim_kind: HaskellLexKind) -> HaskellFlag;
    /// After pattern-guard LHS pattern, expect `<-` and parse RHS expression.
    fn pat_guard_after_pat(&mut self, guards: u32, pat_guard: u32) -> Result<(), ParseError>;
    /// Finish one guard item (`HaskellNodeKind::PatternGuard` RHS or `HaskellNodeKind::Boolean` wrapper).
    fn guard_item_done(&mut self, guards: u32, pat_guard: u32) -> Result<(), ParseError>;
    /// Attach parsed RHS expression to `match_node` and expand `owner` span.
    fn match_after_rhs(&mut self, match_node: u32, owner: u32) -> Result<(), ParseError>;
    /// Parse optional trailing `where` clause on `Function`, `Bind`, or `Alternative`.
    fn optional_where(&mut self, owner: u32) -> Result<(), ParseError>;
    /// Attach `LocalBinds` to `owner` if non-empty.
    fn finish_where(&mut self, owner: u32, binds: u32) -> Result<(), ParseError>;
}

impl HsDeclMatchStep for HsParserState<'_> {
    fn matches_and_where(&mut self, owner: u32, delim: HsMatchDelim) -> Result<(), ParseError> {
        self.push_decl(HsDeclFrame::OptionalWhere { owner });
        let delim_kind = match delim {
            HsMatchDelim::Equals => HaskellLexKind::Equals,
            HsMatchDelim::Arrow => HaskellLexKind::Arrow,
        };
        if self.cur().kind == delim_kind {
            let sep = self.bump();
            let match_node = self.alloc(
                HaskellNodeKind::Match,
                HaskellField::Match,
                sep.start_u32(),
                sep.end_u32(),
            )?;
            self.attach(owner, match_node, HaskellField::Match)?;
            self.push_decl(HsDeclFrame::MatchAfterRhs { match_node, owner });
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Pipe {
            return self.start_guarded_match_branch(owner, delim);
        }
        Err(self.error_here())
    }

    fn match_branch_loop(&mut self, owner: u32, delim: HsMatchDelim) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::Yes || self.cur().kind != HaskellLexKind::Pipe
        {
            return Ok(());
        }
        self.start_guarded_match_branch(owner, delim)
    }

    fn start_guarded_match_branch(
        &mut self,
        owner: u32,
        delim: HsMatchDelim,
    ) -> Result<(), ParseError> {
        let pipe = self.expect(HaskellLexKind::Pipe)?;
        let match_node = self.alloc(
            HaskellNodeKind::Match,
            HaskellField::Match,
            pipe.start_u32(),
            pipe.end_u32(),
        )?;
        self.attach(owner, match_node, HaskellField::Match)?;
        let guards_start = self.cur().start_u32();
        let guards = self.alloc(
            HaskellNodeKind::Guards,
            HaskellField::Guards,
            guards_start,
            guards_start,
        )?;
        self.attach(match_node, guards, HaskellField::Guards)?;
        self.push_decl(HsDeclFrame::MatchBranchLoop { owner, delim });
        self.push_decl(HsDeclFrame::MatchAfterRhs { match_node, owner });
        self.push_decl(HsDeclFrame::GuardsLoop {
            guards,
            match_node,
            delim,
        });
        Ok(())
    }

    fn guards_loop(
        &mut self,
        guards: u32,
        match_node: u32,
        delim: HsMatchDelim,
    ) -> Result<(), ParseError> {
        let delim_kind = match delim {
            HsMatchDelim::Equals => HaskellLexKind::Equals,
            HsMatchDelim::Arrow => HaskellLexKind::Arrow,
        };
        if self.cur().kind == delim_kind {
            let sep = self.bump();
            expand_end(self.draft, match_node, sep.end_u32())?;
            self.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
            return Ok(());
        }
        if self.cur().kind == HaskellLexKind::Comma {
            self.advance();
        }

        if self.cur().kind == HaskellLexKind::KwLet
            && self.has_in_before_guard_sep(delim_kind) == HaskellFlag::No
        {
            let kw = self.bump();
            let let_g = self.alloc(
                HaskellNodeKind::Let,
                HaskellField::Guard,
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
            self.attach(let_g, binds, HaskellField::Binds)?;
            self.attach(guards, let_g, HaskellField::Guard)?;
            let opened = self.open_layout(HsLayoutKind::Let);
            self.push_decl(HsDeclFrame::GuardsLoop {
                guards,
                match_node,
                delim,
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

        if self.has_arrow_before_guard_sep(delim_kind) == HaskellFlag::Yes {
            let pg_start = self.cur().start_u32();
            let pat_guard = self.alloc(
                HaskellNodeKind::PatternGuard,
                HaskellField::Guard,
                pg_start,
                pg_start,
            )?;
            self.attach(guards, pat_guard, HaskellField::Guard)?;
            self.push_decl(HsDeclFrame::GuardsLoop {
                guards,
                match_node,
                delim,
            });
            self.push_decl(HsDeclFrame::PatGuardAfterPat { guards, pat_guard });
            self.push_pat(HsPatFrame::StartPatFull);
            return Ok(());
        }

        self.push_decl(HsDeclFrame::GuardsLoop {
            guards,
            match_node,
            delim,
        });
        self.push_decl(HsDeclFrame::GuardItemDone {
            guards,
            pat_guard: NO_NODE,
        });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn has_arrow_before_guard_sep(&self, delim_kind: HaskellLexKind) -> HaskellFlag {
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
            if tok.kind == delim_kind
                || matches!(
                    tok.kind,
                    HaskellLexKind::Comma
                        | HaskellLexKind::Eof
                        | HaskellLexKind::KwDo
                        | HaskellLexKind::KwCase
                        | HaskellLexKind::Backslash
                )
            {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn has_in_before_guard_sep(&self, delim_kind: HaskellLexKind) -> HaskellFlag {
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
            if tok.kind == delim_kind
                || matches!(tok.kind, HaskellLexKind::Comma | HaskellLexKind::Eof)
            {
                return HaskellFlag::No;
            }
            idx = idx.saturating_add(1_usize);
        }
        HaskellFlag::No
    }

    fn pat_guard_after_pat(&mut self, guards: u32, pat_guard: u32) -> Result<(), ParseError> {
        let pat_node = self.take_result()?;
        self.attach(pat_guard, pat_node, HaskellField::Pattern)?;
        self.expect_token(HaskellLexKind::LeftArrow)?;
        self.push_decl(HsDeclFrame::GuardItemDone { guards, pat_guard });
        self.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        Ok(())
    }

    fn guard_item_done(&mut self, guards: u32, pat_guard: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        if pat_guard != NO_NODE {
            self.attach(pat_guard, expr, HaskellField::Expression)?;
            let (_, end) = draft_span(self.draft, pat_guard)?;
            return expand_end(self.draft, guards, end);
        }
        let (start, end) = draft_span(self.draft, expr)?;
        let bool_g = self.alloc(HaskellNodeKind::Boolean, HaskellField::Guard, start, end)?;
        self.attach(bool_g, expr, HaskellField::None)?;
        self.attach(guards, bool_g, HaskellField::Guard)
    }

    fn match_after_rhs(&mut self, match_node: u32, owner: u32) -> Result<(), ParseError> {
        let expr = self.take_result()?;
        self.attach(match_node, expr, HaskellField::Expression)?;
        let (span_start, span_end) = draft_span(self.draft, match_node)?;
        expand_span(self.draft, owner, span_start, span_end)
    }

    fn optional_where(&mut self, owner: u32) -> Result<(), ParseError> {
        if self.at_layout_boundary() == HaskellFlag::Yes
            || self.cur().kind != HaskellLexKind::KwWhere
        {
            return Ok(());
        }
        let kw = self.bump();
        expand_end(self.draft, owner, kw.end_u32())?;
        let opened = self.open_layout(HsLayoutKind::Where);
        if opened == HaskellFlag::No {
            return Ok(());
        }
        let binds_start = self.cur().start_u32();
        let binds = self.alloc(
            HaskellNodeKind::LocalBinds,
            HaskellField::Binds,
            binds_start,
            binds_start,
        )?;
        self.push_decl(HsDeclFrame::FinishWhere { owner, binds });
        self.push_decl(HsDeclFrame::DeclBlockLoop {
            container: binds,
            child_field: HaskellField::Decl,
            placement: HsDeclPlacement::NestedBlock,
        });
        Ok(())
    }

    fn finish_where(&mut self, owner: u32, binds: u32) -> Result<(), ParseError> {
        let binds_node = *draft_node(self.draft, binds)?;
        if binds_node.leaf_class() == LeafClass::Leaf {
            expand_end(self.draft, owner, u32::from(binds_node.end()))
        } else {
            self.attach(owner, binds, HaskellField::Binds)
        }
    }
}
