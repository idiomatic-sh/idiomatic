//! Iterative `do`, `mdo`, `rec`, and list-comprehension qualifier parsing steps.

use crate::arena;
use crate::constants::{HS_CTX_BY, HS_CTX_GROUP, HS_CTX_REC, HS_CTX_USING};
use crate::decl_frames::{HsDeclFrame, HsDeclPlacement};
use crate::fields::HaskellField;
use crate::frames::{HsExprBlockFrame, HsExprFrame, HsParenContext, HsPatFrame};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::schema::{HsDraftNodeId, HsOptionalIdx, HsTokPos, KeywordName};
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::{ParseError, SourceOffset};

/// Start `do`, `mdo`, or `M.do` block.
pub(crate) fn start_do(
    parser: &mut HsParserState<'_>,
    do_mod: HsDraftNodeId,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let start = if do_mod == HsDraftNodeId::NONE {
        kw.start
    } else {
        arena::draft_span(parser.draft, do_mod)?.start
    };
    let do_node = parser.alloc(HaskellNodeKind::Do, HaskellField::None, start, kw.end)?;
    if do_mod != HsDraftNodeId::NONE {
        parser.attach(do_node, do_mod, HaskellField::None)?;
    }
    let opened = parser.open_layout(HsLayoutKind::Do);
    if opened == HaskellFlag::No {
        parser.result = HsOptionalIdx::At(do_node);
        return Ok(());
    }
    parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
    Ok(())
}

/// Loop statements inside `HaskellNodeKind::Do` or `HaskellNodeKind::Rec` until layout block ends.
pub(crate) fn do_stmts_loop(
    parser: &mut HsParserState<'_>,
    do_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, do_node, end)?;
        parser.result = HsOptionalIdx::At(do_node);
        return Ok(());
    }

    if parser.cur().kind == HaskellLexKind::KwLet {
        let kw = parser.bump();
        let binds_start = parser.cur().start;
        let binds = parser.alloc(
            HaskellNodeKind::LocalBinds,
            HaskellField::Binds,
            binds_start,
            binds_start,
        )?;
        let opened = parser.open_layout(HsLayoutKind::Let);
        parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
        parser.push_block(HsExprBlockFrame::DoLetAfterBinds {
            do_node,
            binds,
            let_start: kw.start,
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

    if parser.is_contextual(KeywordName(HS_CTX_REC))? == HaskellFlag::Yes
        && is_rec_block_start(parser) == HaskellFlag::Yes
    {
        let kw = parser.bump_as_contextual(HaskellLexKind::KwRec)?;
        let rec_node = parser.alloc(
            HaskellNodeKind::Rec,
            HaskellField::Statement,
            kw.start,
            kw.end,
        )?;
        parser.attach(do_node, rec_node, HaskellField::Statement)?;
        let opened = parser.open_layout(HsLayoutKind::Do);
        parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
        if opened == HaskellFlag::Yes {
            parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node: rec_node });
        }
        return Ok(());
    }

    if has_do_bind_arrow(parser) == HaskellFlag::Yes {
        let bind_start = parser.cur().start;
        let bind = parser.alloc(
            HaskellNodeKind::Bind,
            HaskellField::Statement,
            bind_start,
            bind_start,
        )?;
        parser.attach(do_node, bind, HaskellField::Statement)?;
        parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
        parser.push_block(HsExprBlockFrame::DoBindAfterPat { bind });
        parser.push_pat(HsPatFrame::StartPatFull);
        return Ok(());
    }

    parser.push_block(HsExprBlockFrame::DoStmtsLoop { do_node });
    parser.push_block(HsExprBlockFrame::DoExpStmtDone { do_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Check if `rec` is followed by `{` or an indented statement block (rather than `rec x` function call).
fn is_rec_block_start(parser: &HsParserState<'_>) -> HaskellFlag {
    let next = parser.peek(HsTokPos(1_usize));
    if next.kind == HaskellLexKind::LBrace {
        return HaskellFlag::Yes;
    }
    if next.is_line_start() == HaskellFlag::Yes
        && next.col.0 > parser.cur().col.0
        && !matches!(
            next.kind,
            HaskellLexKind::LeftArrow | HaskellLexKind::Equals
        )
    {
        return HaskellFlag::Yes;
    }
    HaskellFlag::No
}

/// Scan current `do` statement at depth 0 to check whether `<-` appears before layout/statement end.
fn has_do_bind_arrow(parser: &HsParserState<'_>) -> HaskellFlag {
    let col = parser.active_implicit_col();
    let mut idx = parser.pos;
    while idx.0 < parser.tokens.len() {
        let tok = parser.tok_at(idx);
        if idx.0 > parser.pos.0
            && col.0 > 0_u32
            && tok.is_line_start() == HaskellFlag::Yes
            && tok.col.0 <= col.0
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
            idx = parser.skip_delim_at(idx);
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
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// After `do` bind LHS pattern, expect `<-` and parse RHS expression.
pub(crate) fn do_bind_after_pat(
    parser: &mut HsParserState<'_>,
    bind: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(bind, pat_node, HaskellField::Pattern)?;
    parser.expect_token(HaskellLexKind::LeftArrow)?;
    parser.push_block(HsExprBlockFrame::DoBindAfterExpr { bind });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Attach `do` bind RHS expression to `HaskellNodeKind::Bind`.
pub(crate) fn do_bind_after_expr(
    parser: &mut HsParserState<'_>,
    bind: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(bind, expr, HaskellField::Expression)
}

/// Wrap a `do` expression statement in `HaskellNodeKind::Exp` with `HaskellField::Statement`.
pub(crate) fn do_exp_stmt_done(
    parser: &mut HsParserState<'_>,
    do_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    let span = arena::draft_span(parser.draft, expr)?;
    let exp_node = parser.alloc(
        HaskellNodeKind::Exp,
        HaskellField::Statement,
        span.start,
        span.end,
    )?;
    parser.attach(exp_node, expr, HaskellField::None)?;
    parser.attach(do_node, exp_node, HaskellField::Statement)
}

/// After `let binds` inside `do`: if `in` follows, parse `LetIn` expression stmt; else emit `HaskellNodeKind::Let`.
pub(crate) fn do_let_after_binds(
    parser: &mut HsParserState<'_>,
    do_node: HsDraftNodeId,
    binds: HsDraftNodeId,
    let_start: SourceOffset,
) -> Result<(), ParseError> {
    let binds_end = arena::draft_span(parser.draft, binds)?.end;
    let end = if u32::from(binds_end) >= u32::from(let_start) {
        binds_end
    } else {
        let_start
    };
    if parser.cur().kind == HaskellLexKind::KwIn {
        parser.advance();
        let let_in = parser.alloc(HaskellNodeKind::LetIn, HaskellField::None, let_start, end)?;
        parser.attach(let_in, binds, HaskellField::Binds)?;
        parser.push_block(HsExprBlockFrame::DoExpStmtDone { do_node });
        parser.push_block(HsExprBlockFrame::LetAfterBody { let_node: let_in });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    let let_stmt = parser.alloc(
        HaskellNodeKind::Let,
        HaskellField::Statement,
        let_start,
        end,
    )?;
    parser.attach(let_stmt, binds, HaskellField::Binds)?;
    parser.attach(do_node, let_stmt, HaskellField::Statement)
}

/// Loop comma/pipe-separated qualifiers of a `ListComprehension` until `]`.
pub(crate) fn comp_quals_loop(
    parser: &mut HsParserState<'_>,
    comp: HsDraftNodeId,
    quals: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::RBracket {
        let close = parser.bump();
        arena::expand_end(parser.draft, comp, close.end)?;
        parser.result = HsOptionalIdx::At(comp);
        return Ok(());
    }
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Comma | HaskellLexKind::Pipe
    ) {
        parser.advance();
        if parser.cur().kind == HaskellLexKind::RBracket {
            let close = parser.bump();
            arena::expand_end(parser.draft, comp, close.end)?;
            parser.result = HsOptionalIdx::At(comp);
            return Ok(());
        }
    }

    if parser.cur().kind == HaskellLexKind::KwLet
        && has_top_level_in_before_comp_sep(parser) == HaskellFlag::No
    {
        return start_comp_let(parser, comp, quals);
    }

    if parser.cur().kind == HaskellLexKind::KwThen {
        return start_comp_transform(parser, comp, quals);
    }

    if has_comp_arrow(parser) == HaskellFlag::Yes {
        let gen_start = parser.cur().start;
        let gen_node = parser.alloc(
            HaskellNodeKind::Generator,
            HaskellField::Qualifier,
            gen_start,
            gen_start,
        )?;
        parser.attach(quals, gen_node, HaskellField::Qualifier)?;
        parser.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
        parser.push_block(HsExprBlockFrame::CompGenAfterPat { quals, gen_node });
        parser.push_pat(HsPatFrame::StartPatFull);
        return Ok(());
    }

    parser.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
    parser.push_block(HsExprBlockFrame::CompQualAfterExpr {
        quals,
        gen_node: HsDraftNodeId::NONE,
    });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Start a `let` qualifier inside a list comprehension.
pub(super) fn start_comp_let(
    parser: &mut HsParserState<'_>,
    comp: HsDraftNodeId,
    quals: HsDraftNodeId,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let let_q = parser.alloc(
        HaskellNodeKind::Let,
        HaskellField::Qualifier,
        kw.start,
        kw.end,
    )?;
    let binds_start = parser.cur().start;
    let binds = parser.alloc(
        HaskellNodeKind::LocalBinds,
        HaskellField::Binds,
        binds_start,
        binds_start,
    )?;
    parser.attach(let_q, binds, HaskellField::Binds)?;
    parser.attach(quals, let_q, HaskellField::Qualifier)?;
    let opened = parser.open_layout(HsLayoutKind::Let);
    parser.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
    if opened == HaskellFlag::Yes {
        parser.push_decl(HsDeclFrame::DeclBlockLoop {
            container: binds,
            child_field: HaskellField::Decl,
            placement: HsDeclPlacement::NestedBlock,
        });
    }
    Ok(())
}

/// Start a `then [group] [by|using]` transform qualifier inside a list comprehension.
pub(super) fn start_comp_transform(
    parser: &mut HsParserState<'_>,
    comp: HsDraftNodeId,
    quals: HsDraftNodeId,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    let tr = parser.alloc(
        HaskellNodeKind::Transform,
        HaskellField::Qualifier,
        kw.start,
        kw.end,
    )?;
    parser.attach(quals, tr, HaskellField::Qualifier)?;
    if parser.is_contextual(KeywordName(HS_CTX_GROUP))? == HaskellFlag::Yes {
        parser.advance_as_contextual(HaskellLexKind::KwGroup)?;
    }
    promote_transform_keywords(parser)?;
    if matches!(
        parser.cur().kind,
        HaskellLexKind::KwBy | HaskellLexKind::KwUsing
    ) {
        parser.advance();
    }
    parser.push_block(HsExprBlockFrame::CompQualsLoop { comp, quals });
    parser.push_block(HsExprBlockFrame::CompQualAfterExpr {
        quals,
        gen_node: tr,
    });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Scan at depth 0 inside `[e | ...]` for `<-` before `,`, `|`, `]`, or nested block expression.
fn has_comp_arrow(parser: &HsParserState<'_>) -> HaskellFlag {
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
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// Check whether `let` in comprehension is followed by `in` before `,`, `|`, `]`.
fn has_top_level_in_before_comp_sep(parser: &HsParserState<'_>) -> HaskellFlag {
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
        if matches!(
            tok.kind,
            HaskellLexKind::Comma
                | HaskellLexKind::Pipe
                | HaskellLexKind::RBracket
                | HaskellLexKind::Eof
        ) {
            return HaskellFlag::No;
        }
        idx = idx.add_one();
    }
    HaskellFlag::No
}

/// After comprehension generator LHS pattern, expect `<-` and parse RHS expression.
pub(crate) fn comp_gen_after_pat(
    parser: &mut HsParserState<'_>,
    quals: HsDraftNodeId,
    gen_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(gen_node, pat_node, HaskellField::Pattern)?;
    parser.expect_token(HaskellLexKind::LeftArrow)?;
    parser.push_block(HsExprBlockFrame::CompQualAfterExpr { quals, gen_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Promote depth-0 `by`/`using` contextual keywords within a `then ...` transform qualifier.
pub(super) fn promote_transform_keywords(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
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
            match parser.tok_text(tok)?.0 {
                HS_CTX_BY => {
                    let Some(slot) = parser.tokens.get_mut(idx.0) else {
                        return Err(ParseError::NodeIndexOverflow { index: idx.0 });
                    };
                    slot.kind = HaskellLexKind::KwBy;
                }
                HS_CTX_USING => {
                    let Some(slot) = parser.tokens.get_mut(idx.0) else {
                        return Err(ParseError::NodeIndexOverflow { index: idx.0 });
                    };
                    slot.kind = HaskellLexKind::KwUsing;
                }
                _ => {}
            }
        }
        idx = idx.add_one();
    }
    Ok(())
}

/// Attach expression to `Generator`/`Transform`, or wrap guard expression in `HaskellNodeKind::Boolean`.
pub(crate) fn comp_qual_after_expr(
    parser: &mut HsParserState<'_>,
    quals: HsDraftNodeId,
    gen_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    if gen_node != HsDraftNodeId::NONE {
        parser.attach(gen_node, expr, HaskellField::Expression)?;
        if matches!(
            parser.cur().kind,
            HaskellLexKind::KwBy | HaskellLexKind::KwUsing
        ) {
            parser.advance();
            parser.push_block(HsExprBlockFrame::CompQualAfterExpr { quals, gen_node });
            parser.push_expr(HsExprFrame::StartExpr {
                paren_ctx: HsParenContext::Plain,
            });
        }
        return Ok(());
    }
    let span = arena::draft_span(parser.draft, expr)?;
    let bool_q = parser.alloc(
        HaskellNodeKind::Boolean,
        HaskellField::Qualifier,
        span.start,
        span.end,
    )?;
    parser.attach(bool_q, expr, HaskellField::None)?;
    parser.attach(quals, bool_q, HaskellField::Qualifier)
}
