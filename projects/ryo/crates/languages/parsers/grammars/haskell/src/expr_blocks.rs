//! Strictly iterative block expressions: lambdas, `\case`, `if`, `case`, `let..in`, `do`/`mdo`/`rec`, comprehensions.

use crate::arena;
use crate::constants::HS_CTX_CASES;
use crate::decl_frames::{HsDeclFrame, HsDeclPlacement, HsMatchDelim};
use crate::expr_do;
use crate::fields::HaskellField;
use crate::frames::{
    HsAltArity, HsExprBlockFrame, HsExprFrame, HsLetContext, HsParenContext, HsPatFrame,
};
use crate::lex_tokens::{HaskellLexKind, HsLayoutKind};
use crate::pat;
use crate::schema::{HsDraftNodeId, HsOptionalIdx, KeywordName};
use crate::state::HsParserState;
use crate::state_atoms;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Dispatch block-expression `HsExprBlockFrame`s.
pub(crate) fn step_expr_block(
    parser: &mut HsParserState<'_>,
    frame: HsExprBlockFrame,
) -> Result<(), ParseError> {
    match frame {
        HsExprBlockFrame::CompQualsLoop { comp, quals } => {
            expr_do::comp_quals_loop(parser, comp, quals)
        }
        HsExprBlockFrame::CompGenAfterPat { quals, gen_node } => {
            expr_do::comp_gen_after_pat(parser, quals, gen_node)
        }
        HsExprBlockFrame::CompQualAfterExpr { quals, gen_node } => {
            expr_do::comp_qual_after_expr(parser, quals, gen_node)
        }
        HsExprBlockFrame::LambdaPatsLoop { lam, pats } => lambda_pats_loop(parser, lam, pats),
        HsExprBlockFrame::LambdaAppendPat { pats } => lambda_append_pat(parser, pats),
        HsExprBlockFrame::FinishLambda { lam } => finish_lambda(parser, lam),
        HsExprBlockFrame::IfAfterCond { cond_node } => if_after_cond(parser, cond_node),
        HsExprBlockFrame::IfAfterThen { cond_node } => if_after_then(parser, cond_node),
        HsExprBlockFrame::IfAfterElse { cond_node } => if_after_else(parser, cond_node),
        HsExprBlockFrame::MultiWayIfLoop { node } => {
            multi_way_if_loop(parser, node);
            Ok(())
        }
        HsExprBlockFrame::CaseAfterScrutinee { case_node } => {
            case_after_scrutinee(parser, case_node)
        }
        HsExprBlockFrame::CaseAltsLoop { owner, alts, arity } => {
            case_alts_loop(parser, owner, alts, arity)
        }
        HsExprBlockFrame::AltAfterPat { alt } => alt_after_pat(parser, alt),
        HsExprBlockFrame::AltMultiPatsLoop { alt, pats } => alt_multi_pats_loop(parser, alt, pats),
        HsExprBlockFrame::AltAppendPat { pats } => alt_append_pat(parser, pats),
        HsExprBlockFrame::LetAfterBinds {
            let_node,
            binds,
            ctx,
        } => let_after_binds(parser, let_node, binds, ctx),
        HsExprBlockFrame::LetAfterBody { let_node } => let_after_body(parser, let_node),
        HsExprBlockFrame::DoStmtsLoop { do_node } => expr_do::do_stmts_loop(parser, do_node),
        HsExprBlockFrame::DoBindAfterPat { bind } => expr_do::do_bind_after_pat(parser, bind),
        HsExprBlockFrame::DoBindAfterExpr { bind } => expr_do::do_bind_after_expr(parser, bind),
        HsExprBlockFrame::DoExpStmtDone { do_node } => expr_do::do_exp_stmt_done(parser, do_node),
        HsExprBlockFrame::DoLetAfterBinds {
            do_node,
            binds,
            let_start,
        } => expr_do::do_let_after_binds(parser, do_node, binds, let_start),
    }
}

/// Start parsing `\`, `\case`, `\cases`, `if`, `if |`, `case`, `let ... in`, `do`, `mdo`, or `M.do`.
pub(crate) fn start_block_expr(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let tok = parser.cur();
    if tok.kind == HaskellLexKind::Backslash {
        return start_lambda(parser);
    }
    if tok.kind == HaskellLexKind::KwIf {
        return start_if(parser);
    }
    if tok.kind == HaskellLexKind::KwCase {
        return start_case(parser);
    }
    if tok.kind == HaskellLexKind::KwLet {
        return start_let_in(parser);
    }
    if matches!(tok.kind, HaskellLexKind::KwDo | HaskellLexKind::KwMdo) {
        return expr_do::start_do(parser, HsDraftNodeId::NONE);
    }
    if tok.kind == HaskellLexKind::ConId && parser.count_qual_prefix_at(parser.pos).0 > 0_usize {
        let start = tok.start;
        let mod_node = state_atoms::parse_module_name(parser, HaskellField::Module)?;
        parser.expect_token(HaskellLexKind::Dot)?;
        let do_mod = parser.alloc(
            HaskellNodeKind::DoModule,
            HaskellField::None,
            start,
            parser.prev_end(),
        )?;
        parser.attach(do_mod, mod_node, HaskellField::Module)?;
        return expr_do::start_do(parser, do_mod);
    }
    Err(parser.error_here())
}

/// Start `\p1 p2 -> body`, `\case { ... }`, or `\cases { ... }`.
pub(super) fn start_lambda(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let bs = parser.bump();
    if parser.cur().kind == HaskellLexKind::KwCase {
        let kw = parser.bump();
        let node = parser.alloc(
            HaskellNodeKind::LambdaCase,
            HaskellField::None,
            bs.start,
            kw.end,
        )?;
        return open_case_alternatives(parser, node, HsAltArity::SinglePattern);
    }
    if parser.is_contextual(KeywordName(HS_CTX_CASES))? == HaskellFlag::Yes {
        let kw = parser.bump_as_contextual(HaskellLexKind::KwCases)?;
        let node = parser.alloc(
            HaskellNodeKind::LambdaCases,
            HaskellField::None,
            bs.start,
            kw.end,
        )?;
        return open_case_alternatives(parser, node, HsAltArity::MultiPattern);
    }
    let lam = parser.alloc(
        HaskellNodeKind::Lambda,
        HaskellField::None,
        bs.start,
        bs.end,
    )?;
    let pat_start = parser.cur().start;
    let pats = parser.alloc(
        HaskellNodeKind::Patterns,
        HaskellField::Patterns,
        pat_start,
        pat_start,
    )?;
    parser.attach(lam, pats, HaskellField::Patterns)?;
    parser.push_block(HsExprBlockFrame::LambdaPatsLoop { lam, pats });
    Ok(())
}

/// Collect parameter patterns of `\p1 p2 -> body` until `->`.
pub(super) fn lambda_pats_loop(
    parser: &mut HsParserState<'_>,
    lam: HsDraftNodeId,
    pats: HsDraftNodeId,
) -> Result<(), ParseError> {
    if parser.cur().kind == HaskellLexKind::Arrow {
        parser.advance();
        parser.push_block(HsExprBlockFrame::FinishLambda { lam });
        parser.push_expr(HsExprFrame::StartExpr {
            paren_ctx: HsParenContext::Plain,
        });
        return Ok(());
    }
    if pat::can_start_pat_atom(parser) == HaskellFlag::No {
        return Err(parser.error_here());
    }
    parser.push_block(HsExprBlockFrame::LambdaPatsLoop { lam, pats });
    parser.push_block(HsExprBlockFrame::LambdaAppendPat { pats });
    parser.push_pat(HsPatFrame::StartPatAtom);
    Ok(())
}

/// Append one parameter pattern to `Lambda`'s `Patterns`.
pub(super) fn lambda_append_pat(
    parser: &mut HsParserState<'_>,
    pats: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(pats, pat_node, HaskellField::None)
}

/// Attach body expression to `HaskellNodeKind::Lambda`.
pub(super) fn finish_lambda(
    parser: &mut HsParserState<'_>,
    lam: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(lam, expr, HaskellField::Expression)?;
    parser.result = HsOptionalIdx::At(lam);
    Ok(())
}

/// Start `if c then t else e` or `MultiWayIf` (`if | g1 -> e1 | g2 -> e2`).
pub(super) fn start_if(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let kw = parser.bump();
    if parser.cur().kind == HaskellLexKind::Pipe {
        let node = parser.alloc(
            HaskellNodeKind::MultiWayIf,
            HaskellField::None,
            kw.start,
            kw.end,
        )?;
        parser.push_block(HsExprBlockFrame::MultiWayIfLoop { node });
        return Ok(());
    }
    let cond_node = parser.alloc(
        HaskellNodeKind::Conditional,
        HaskellField::None,
        kw.start,
        kw.end,
    )?;
    parser.push_block(HsExprBlockFrame::IfAfterCond { cond_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// After `if cond`, consume optional `;` (`DoAndIfThenElse`), expect `then`, parse true branch.
pub(super) fn if_after_cond(
    parser: &mut HsParserState<'_>,
    cond_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let cond = parser.take_result()?;
    parser.attach(cond_node, cond, HaskellField::If)?;
    parser.eat_semis();
    parser.expect_token(HaskellLexKind::KwThen)?;
    parser.push_block(HsExprBlockFrame::IfAfterThen { cond_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// After `then expr`, consume optional `;`, expect `else`, parse false branch.
pub(super) fn if_after_then(
    parser: &mut HsParserState<'_>,
    cond_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let then_expr = parser.take_result()?;
    parser.attach(cond_node, then_expr, HaskellField::Then)?;
    parser.eat_semis();
    parser.expect_token(HaskellLexKind::KwElse)?;
    parser.push_block(HsExprBlockFrame::IfAfterElse { cond_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Finish `HaskellNodeKind::Conditional` after `else` branch.
pub(super) fn if_after_else(
    parser: &mut HsParserState<'_>,
    cond_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let else_expr = parser.take_result()?;
    parser.attach(cond_node, else_expr, HaskellField::Else)?;
    parser.result = HsOptionalIdx::At(cond_node);
    Ok(())
}

/// Loop `| guards -> expr` branches of `MultiWayIf`.
pub(super) fn multi_way_if_loop(parser: &mut HsParserState<'_>, node: HsDraftNodeId) {
    if parser.at_layout_boundary() == HaskellFlag::No && parser.cur().kind == HaskellLexKind::Pipe {
        parser.push_block(HsExprBlockFrame::MultiWayIfLoop { node });
        parser.push_decl(HsDeclFrame::MatchBranchLoop {
            owner: node,
            delim: HsMatchDelim::Arrow,
        });
        return;
    }
    parser.result = HsOptionalIdx::At(node);
}

/// Start `case scrut of { alts }`.
pub(super) fn start_case(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let kw = parser.bump();
    let case_node = parser.alloc(HaskellNodeKind::Case, HaskellField::None, kw.start, kw.end)?;
    parser.push_block(HsExprBlockFrame::CaseAfterScrutinee { case_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// After `case scrut`, expect `of` and open alternatives layout block.
pub(super) fn case_after_scrutinee(
    parser: &mut HsParserState<'_>,
    case_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let scrut = parser.take_result()?;
    parser.attach(case_node, scrut, HaskellField::Expression)?;
    let of_kw = parser.expect(HaskellLexKind::KwOf)?;
    arena::expand_end(parser.draft, case_node, of_kw.end)?;
    open_case_alternatives(parser, case_node, HsAltArity::SinglePattern)
}

/// Open layout block for `case ... of`, `\case`, or `\cases` alternatives (supports `EmptyCase`).
pub(super) fn open_case_alternatives(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    arity: HsAltArity,
) -> Result<(), ParseError> {
    let opened = parser.open_layout(HsLayoutKind::Case);
    if opened == HaskellFlag::No {
        parser.result = HsOptionalIdx::At(owner);
        return Ok(());
    }
    let alts_start = parser.cur().start;
    let alts = parser.alloc(
        HaskellNodeKind::Alternatives,
        HaskellField::Alternatives,
        alts_start,
        alts_start,
    )?;
    parser.attach(owner, alts, HaskellField::Alternatives)?;
    parser.push_block(HsExprBlockFrame::CaseAltsLoop { owner, alts, arity });
    Ok(())
}

/// Loop case alternatives until layout block ends.
pub(super) fn case_alts_loop(
    parser: &mut HsParserState<'_>,
    owner: HsDraftNodeId,
    alts: HsDraftNodeId,
    arity: HsAltArity,
) -> Result<(), ParseError> {
    parser.eat_semis();
    if parser.at_block_end() == HaskellFlag::Yes {
        let end = parser.close_layout()?;
        arena::expand_end(parser.draft, alts, end)?;
        arena::expand_end(parser.draft, owner, end)?;
        parser.result = HsOptionalIdx::At(owner);
        return Ok(());
    }
    let alt_start = parser.cur().start;
    let alt = parser.alloc(
        HaskellNodeKind::Alternative,
        HaskellField::Alternative,
        alt_start,
        alt_start,
    )?;
    parser.attach(alts, alt, HaskellField::Alternative)?;
    parser.push_block(HsExprBlockFrame::CaseAltsLoop { owner, alts, arity });
    if arity == HsAltArity::MultiPattern {
        let pats = parser.alloc(
            HaskellNodeKind::Patterns,
            HaskellField::Patterns,
            alt_start,
            alt_start,
        )?;
        parser.attach(alt, pats, HaskellField::Patterns)?;
        parser.push_block(HsExprBlockFrame::AltMultiPatsLoop { alt, pats });
        return Ok(());
    }
    parser.push_block(HsExprBlockFrame::AltAfterPat { alt });
    parser.push_pat(HsPatFrame::StartPatFull);
    Ok(())
}

/// Attach single pattern to `Alternative`, then parse `-> expr` or `| guards -> expr` and optional `where`.
pub(super) fn alt_after_pat(
    parser: &mut HsParserState<'_>,
    alt: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(alt, pat_node, HaskellField::Pattern)?;
    parser.push_decl(HsDeclFrame::MatchesAndWhere {
        owner: alt,
        delim: HsMatchDelim::Arrow,
    });
    Ok(())
}

/// Loop patterns for one `\cases` alternative until `->` or `|`.
pub(super) fn alt_multi_pats_loop(
    parser: &mut HsParserState<'_>,
    alt: HsDraftNodeId,
    pats: HsDraftNodeId,
) -> Result<(), ParseError> {
    if matches!(
        parser.cur().kind,
        HaskellLexKind::Arrow | HaskellLexKind::Pipe
    ) {
        parser.push_decl(HsDeclFrame::MatchesAndWhere {
            owner: alt,
            delim: HsMatchDelim::Arrow,
        });
        return Ok(());
    }
    if pat::can_start_pat_atom(parser) == HaskellFlag::No {
        return Err(parser.error_here());
    }
    parser.push_block(HsExprBlockFrame::AltMultiPatsLoop { alt, pats });
    parser.push_block(HsExprBlockFrame::AltAppendPat { pats });
    parser.push_pat(HsPatFrame::StartPatAtom);
    Ok(())
}

/// Append one pattern to `\cases` alternative `Patterns`.
pub(super) fn alt_append_pat(
    parser: &mut HsParserState<'_>,
    pats: HsDraftNodeId,
) -> Result<(), ParseError> {
    let pat_node = parser.take_result()?;
    parser.attach(pats, pat_node, HaskellField::None)
}

/// Start `let local_binds in expr`.
pub(super) fn start_let_in(parser: &mut HsParserState<'_>) -> Result<(), ParseError> {
    let kw = parser.bump();
    let let_node = parser.alloc(HaskellNodeKind::LetIn, HaskellField::None, kw.start, kw.end)?;
    let binds_start = parser.cur().start;
    let binds = parser.alloc(
        HaskellNodeKind::LocalBinds,
        HaskellField::Binds,
        binds_start,
        binds_start,
    )?;
    let opened = parser.open_layout(HsLayoutKind::Let);
    parser.push_block(HsExprBlockFrame::LetAfterBinds {
        let_node,
        binds,
        ctx: HsLetContext::LetIn,
    });
    if opened == HaskellFlag::Yes {
        parser.attach(let_node, binds, HaskellField::Binds)?;
        parser.push_decl(HsDeclFrame::DeclBlockLoop {
            container: binds,
            child_field: HaskellField::Decl,
            placement: HsDeclPlacement::NestedBlock,
        });
    }
    Ok(())
}

/// After `let` `LocalBinds` finish: expect `in expr` for `LetIn`, or finish standalone `HaskellNodeKind::Let`.
pub(super) fn let_after_binds(
    parser: &mut HsParserState<'_>,
    let_node: HsDraftNodeId,
    binds: HsDraftNodeId,
    ctx: HsLetContext,
) -> Result<(), ParseError> {
    let binds_span = arena::draft_span(parser.draft, binds)?;
    arena::expand_end(parser.draft, let_node, binds_span.end)?;
    if ctx == HsLetContext::Stmt {
        parser.result = HsOptionalIdx::At(let_node);
        return Ok(());
    }
    parser.expect_token(HaskellLexKind::KwIn)?;
    parser.push_block(HsExprBlockFrame::LetAfterBody { let_node });
    parser.push_expr(HsExprFrame::StartExpr {
        paren_ctx: HsParenContext::Plain,
    });
    Ok(())
}

/// Finish `HaskellNodeKind::LetIn` after its `in expr` body completes.
pub(super) fn let_after_body(
    parser: &mut HsParserState<'_>,
    let_node: HsDraftNodeId,
) -> Result<(), ParseError> {
    let expr = parser.take_result()?;
    parser.attach(let_node, expr, HaskellField::Expression)?;
    parser.result = HsOptionalIdx::At(let_node);
    Ok(())
}
