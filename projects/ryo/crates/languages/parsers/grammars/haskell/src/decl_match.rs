//! Strictly iterative match-branch, guard, and `where`-clause parser for functions, bindings, and case alternatives.

use crate::arena;
use crate::decl_frames::{HsDeclFrame, HsDeclPlacement, HsMatchDelim};
use crate::fields::HaskellField;
use crate::frames::{HsExprFrame, HsParenContext, HsPatFrame};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::schema::HsDraftNodeId;
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{LeafClass, ParseError};

/// Schedule match branches (`= expr` or `| guards = expr`) followed by optional `where`.
pub(crate) fn matches_and_where(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    delim: HsMatchDelim,
) -> Result<(), ParseError> {
    parser.push_decl(HsDeclFrame::OptionalWhere { owner });
    let delim_kind = match delim {
        HsMatchDelim::Equals => HaskellLexKind::Equals,
        HsMatchDelim::Arrow => HaskellLexKind::Arrow,
    };
    if parser.cur().kind == delim_kind {
        let sep = parser.bump();
        let match_node = parser.alloc(
            HaskellNodeKind::Match,
            HaskellField::Match,
            sep.start,
            sep.end,
        )?;
        parser.attach(owner, match_node, HaskellField::Match)?;
        parser.push_decl(HsDeclFrame::MatchAfterRhs { match_node, owner });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Pipe {
        return start_guarded_match_branch(parser, owner, delim);
    }
    Err(parser.error_here())
}

/// Loop guarded `| g1, g2 = expr` (or `-> expr`) branches on `owner`.
pub(crate) fn match_branch_loop(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    delim: HsMatchDelim,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::Yes || parser.cur().kind != HaskellLexKind::Pipe
    {
        return Ok(());
    }
    start_guarded_match_branch(parser, owner, delim)
}

/// Consume one leading `|` and schedule its guard list, RHS expression, and subsequent branch loop.
pub(super) fn start_guarded_match_branch(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    delim: HsMatchDelim,
) -> Result<(), ParseError> {
    let pipe = parser.expect(HaskellLexKind::Pipe)?;
    let match_node = parser.alloc(
        HaskellNodeKind::Match,
        HaskellField::Match,
        pipe.start,
        pipe.end,
    )?;
    parser.attach(owner, match_node, HaskellField::Match)?;
    let guards_start = parser.cur().start;
    let guards = parser.alloc(
        HaskellNodeKind::Guards,
        HaskellField::Guards,
        guards_start,
        guards_start,
    )?;
    parser.attach(match_node, guards, HaskellField::Guards)?;
    parser.push_decl(HsDeclFrame::MatchBranchLoop { owner, delim });
    parser.push_decl(HsDeclFrame::MatchAfterRhs { match_node, owner });
    parser.push_decl(HsDeclFrame::GuardsLoop {
        guards,
        match_node,
        delim,
    });
    Ok(())
}

/// Loop comma-separated guard items inside `HaskellNodeKind::Guards` until `delim` (`=` or `->`), then start RHS expr.
pub(crate) fn guards_loop(
    parser: &mut HsParserState<'_>,
    guards: HsDraftNodeId,
    match_node: HsDraftNodeId,
    delim: HsMatchDelim,
) -> Result<(), ParseError> {
    let delim_kind = match delim {
        HsMatchDelim::Equals => HaskellLexKind::Equals,
        HsMatchDelim::Arrow => HaskellLexKind::Arrow,
    };
    if parser.cur().kind == delim_kind {
        let sep = parser.bump();
        arena::expand_end(parser.draft, match_node, sep.end)?;
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if parser.cur().kind == HaskellLexKind::Comma {
        parser.advance();
    }

    if parser.cur().kind == HaskellLexKind::KwLet
        && has_in_before_guard_sep(parser, delim_kind) == HaskellFlag::No
    {
        let kw = parser.bump();
        let let_g = parser.alloc(HaskellNodeKind::Let, HaskellField::Guard, kw.start, kw.end)?;
        let binds_start = parser.cur().start;
        let binds = parser.alloc(
            HaskellNodeKind::LocalBinds,
            HaskellField::Binds,
            binds_start,
            binds_start,
        )?;
        parser.attach(let_g, binds, HaskellField::Binds)?;
        parser.attach(guards, let_g, HaskellField::Guard)?;
        let opened = parser.open_layout(HsLayoutKind::Let);
        parser.push_decl(HsDeclFrame::GuardsLoop {
            guards,
            match_node,
            delim,
        });
        if opened == HaskellFlag::Yes {
            parser.push_decl(HsDeclFrame::DeclBlockLoop {
                container: binds,
                child_field: HaskellField::Decl,
                placement: HsDeclPlacement::NestedBlock,
            });
        }
        return Ok(());
    }

    if has_arrow_before_guard_sep(parser, delim_kind) == HaskellFlag::Yes {
        let pg_start = parser.cur().start;
        let pat_guard = parser.alloc(
            HaskellNodeKind::PatternGuard,
            HaskellField::Guard,
            pg_start,
            pg_start,
        )?;
        parser.attach(guards, pat_guard, HaskellField::Guard)?;
        parser.push_decl(HsDeclFrame::GuardsLoop {
            guards,
            match_node,
            delim,
        });
        parser.push_decl(HsDeclFrame::PatGuardAfterPat { guards, pat_guard });
        parser.push_pat(HsPatFrame::StartPatFull);
        return Ok(());
    }

    parser.push_decl(HsDeclFrame::GuardsLoop {
        guards,
        match_node,
        delim,
    });
    parser.push_decl(HsDeclFrame::GuardItemDone {
        guards,
        pat_guard: HsDraftNodeId::NONE,
    });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Scan at depth 0 inside a guard for `<-` before `,`, `delim_kind`, or nested block.
fn has_arrow_before_guard_sep(
    parser: &HsParserState<'_>,
    delim_kind: HaskellLexKind,
) -> HaskellFlag {
    let mut idx = parser.pos;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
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
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// Scan at depth 0 inside a `let` guard for `in` before `,` or `delim_kind`.
fn has_in_before_guard_sep(parser: &HsParserState<'_>, delim_kind: HaskellLexKind) -> HaskellFlag {
    let mut idx = parser.pos.add_one();
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if matches!(
            tok.kind,
            HaskellLexKind::LParen
                | HaskellLexKind::LBracket
                | HaskellLexKind::LBrace
                | HaskellLexKind::LUnboxed
        ) {
            idx = parser.skip_delim_at(idx);
            continue;
        }
        if tok.kind == HaskellLexKind::KwIn {
            return HaskellFlag::Yes;
        }
        if tok.kind == delim_kind || matches!(tok.kind, HaskellLexKind::Comma | HaskellLexKind::Eof)
        {
            return HaskellFlag::No;
        }
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// After pattern-guard LHS pattern, expect `<-` and parse RHS expression.
pub(crate) fn pat_guard_after_pat(
    parser: &mut HsParserState<'_>,
    guards: HsDraftNodeId,
    pat_guard: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(pat_guard, pat_node, HaskellField::Pattern)?;
    parser.expect_token(HaskellLexKind::LeftArrow)?;
    parser.push_decl(HsDeclFrame::GuardItemDone { guards, pat_guard });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Finish one guard item (`HaskellNodeKind::PatternGuard` RHS or `HaskellNodeKind::Boolean` wrapper).
pub(crate) fn guard_item_done(
    parser: &mut HsParserState<'_>,
    guards: HsDraftNodeId,
    pat_guard: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    if pat_guard != HsDraftNodeId::NONE {
        parser.attach(pat_guard, expr, HaskellField::Expression)?;
        let span = arena::draft_span(parser.draft, pat_guard)?;
        return arena::expand_end(parser.draft, guards, span.end);
    }
    let span = arena::draft_span(parser.draft, expr)?;
    let bool_g = parser.alloc(
        HaskellNodeKind::Boolean,
        HaskellField::Guard,
        span.start,
        span.end,
    )?;
    parser.attach(bool_g, expr, HaskellField::None)?;
    parser.attach(guards, bool_g, HaskellField::Guard)
}

/// Attach parsed RHS expression to `match_node` and expand `owner` span.
pub(crate) fn match_after_rhs(
    parser: &mut HsParserState<'_>,
    match_node: HsDraftNodeId,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(match_node, expr, HaskellField::Expression)?;
    let span = arena::draft_span(parser.draft, match_node)?;
    arena::expand_span(parser.draft, owner, span.start, span.end)
}

/// Parse optional trailing `where` clause on `Function`, `Bind`, or `Alternative`.
pub(crate) fn optional_where(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.at_layout_boundary() == HaskellFlag::Yes
        || parser.cur().kind != HaskellLexKind::KwWhere
    {
        return Ok(());
    }
    let kw = parser.bump();
    arena::expand_end(parser.draft, owner, kw.end)?;
    let opened = parser.open_layout(HsLayoutKind::Where);
    if opened == HaskellFlag::No {
        return Ok(());
    }
    let binds_start = parser.cur().start;
    let binds = parser.alloc(
        HaskellNodeKind::LocalBinds,
        HaskellField::Binds,
        binds_start,
        binds_start,
    )?;
    parser.push_decl(HsDeclFrame::FinishWhere { owner, binds });
    parser.push_decl(HsDeclFrame::DeclBlockLoop {
        container: binds,
        child_field: HaskellField::Decl,
        placement: HsDeclPlacement::NestedBlock,
    });
    Ok(())
}

/// Attach `LocalBinds` to `owner` if non-empty.
pub(crate) fn finish_where(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    binds: HsDraftNodeId,
) -> Result<(), ParseError> {
    let binds_node = *arena::draft_node(parser.draft, binds)?;
    if binds_node.leaf_class() == LeafClass::Leaf {
        arena::expand_end(parser.draft, owner, binds_node.end())
    } else {
        parser.attach(owner, binds, HaskellField::Binds)
    }
}
