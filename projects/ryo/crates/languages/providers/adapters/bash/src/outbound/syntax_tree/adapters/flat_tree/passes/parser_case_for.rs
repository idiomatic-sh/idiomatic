//! Iterative parsing of Bash `for`, `select`, C-style `for (( ... ))`, `do ... done`, and `case ... esac`.

use super::super::schemas;
use super::super::types::ParseFailure;
use super::parser::{BashParser, is_ident_cont, is_ident_start, is_kw_boundary};
use super::parser_frames::{
    ArithFrame, ArithStop, CForPhase, CasePhase, CmdFrame, CompoundFrame, ForPhase, ParseFrame,
    StmtListReq, StmtStop, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

/// Start either `for (( init; cond; update ))` or `for`/`select` loop.
pub(super) fn start_for_or_select(
    parser: &mut BashParser<'_, '_>,
    stop: StmtStop,
) -> Result<Flag, ParseFailure> {
    let is_select = parser.peek() == b's';
    let (kw_len, kw_tok) = if is_select {
        (6_usize, Token::KwSelect)
    } else {
        (3_usize, Token::KwFor)
    };
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(kw_len);
    let end = parser.pos_u32();
    parser.emit_tok(kw_tok, Field::None, start, end);
    parser.skip_hspace();
    if !is_select && parser.starts_with(b"((") == Flag::Raised {
        let dp_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(2_usize);
        let dp_e = parser.pos_u32();
        parser.emit_tok(Token::DoubleLParen, Field::None, dp_s, dp_e);
        let cfor = parser.alloc_node(Node::CStyleForStatement, start, dp_e)?;
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                for_node: cfor,
                phase: CForPhase::Init,
            }));
        return Ok(Flag::Raised);
    }
    let var_s = parser.pos_u32();
    if is_ident_start(parser.peek()) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    parser.pos = parser.pos.saturating_add(1_usize);
    while parser.pos < parser.bytes.len() && is_ident_cont(parser.peek()) == Flag::Raised {
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let var_e = parser.pos_u32();
    let var_node = parser.alloc_node(Node::VariableName, var_s, var_e)?;
    let for_node = parser.alloc_node(Node::ForStatement, start, var_e)?;
    parser.append_child(for_node, var_node, Field::Variable)?;
    let paused = parser.skip_ws_and_newlines_or_pause();
    let phase = if paused == Flag::Lowered && parser.eat_keyword(b"in", Token::KwIn) == Flag::Raised
    {
        ForPhase::Values
    } else {
        if paused == Flag::Lowered && parser.peek() == b';' {
            let semi_s = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            parser.emit_tok(Token::Semi, Field::None, semi_s, parser.pos_u32());
        }
        ForPhase::Body
    };
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::ForLoop {
            for_node,
            phase,
        }));
    if paused == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
    }
    Ok(Flag::Raised)
}

/// Consume `do` and push `DoGroup` body frames for `loop_node`.
pub(super) fn start_do_group(
    parser: &mut BashParser<'_, '_>,
    loop_node: u32,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
                while_node: loop_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek_keyword(b"do") == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::KwDo, Field::None, start, end);
    let do_node = parser.alloc_node(Node::DoGroup, start, end)?;
    parser.append_child(loop_node, do_node, Field::Body)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::FinishDoGroup {
            do_node,
            loop_node,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: do_node,
        stop: StmtStop::Done,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}

/// Expect `done` and finish the enclosing loop node.
pub(super) fn step_finish_do_group(
    parser: &mut BashParser<'_, '_>,
    do_node: u32,
    loop_node: u32,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::FinishDoGroup {
                do_node,
                loop_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.eat_keyword(b"done", Token::KwDone) == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    let end = parser.pos_u32();
    parser.set_end(do_node, end)?;
    parser.set_end(loop_node, end)?;
    parser.values.push(loop_node);
    Ok(())
}

/// Step `for` / `select` value list and body.
pub(super) fn step_for_loop(
    parser: &mut BashParser<'_, '_>,
    for_node: u32,
    phase: ForPhase,
) -> Result<(), ParseFailure> {
    match phase {
        ForPhase::Values => {
            parser.skip_hspace();
            match parser.peek() {
                b';' => {
                    let start = parser.pos_u32();
                    parser.pos = parser.pos.saturating_add(1_usize);
                    parser.emit_tok(Token::Semi, Field::None, start, parser.pos_u32());
                    start_do_group(parser, for_node)
                }
                b'\n' | b'#' => {
                    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                        parser
                            .frames
                            .push(ParseFrame::Compound(CompoundFrame::ForLoop {
                                for_node,
                                phase: ForPhase::Body,
                            }));
                        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                        return Ok(());
                    }
                    start_do_group(parser, for_node)
                }
                _ if parser.at_eof() == Flag::Raised => Err(parser.syntax_err_here()),
                _ => {
                    parser
                        .frames
                        .push(ParseFrame::Compound(CompoundFrame::ForAfterVal {
                            for_node,
                        }));
                    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                        context: WordContext::Normal,
                    }));
                    Ok(())
                }
            }
        }
        ForPhase::Body => {
            if parser.eat_keyword(b"in", Token::KwIn) == Flag::Raised {
                return step_for_loop(parser, for_node, ForPhase::Values);
            }
            if parser.peek() == b';' {
                let semi_s = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Semi, Field::None, semi_s, parser.pos_u32());
            }
            start_do_group(parser, for_node)
        }
    }
}

/// Attach one `for` value word and resume `ForLoop`.
pub(super) fn step_for_after_val(
    parser: &mut BashParser<'_, '_>,
    for_node: u32,
) -> Result<(), ParseFailure> {
    let val = parser.pop_value()?;
    let v_end = parser.node_end(val)?;
    parser.append_child(for_node, val, Field::Value)?;
    parser.set_end(for_node, v_end)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::ForLoop {
            for_node,
            phase: ForPhase::Values,
        }));
    Ok(())
}

/// Step C-style `for (( init; cond; update ))` phases.
pub(super) fn step_cfor_loop(
    parser: &mut BashParser<'_, '_>,
    for_node: u32,
    phase: CForPhase,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                for_node,
                phase,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    match phase {
        CForPhase::Init | CForPhase::Cond => {
            if parser.peek() == b';' {
                let start = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Semi, Field::None, start, parser.pos_u32());
                let next = if phase == CForPhase::Init {
                    CForPhase::Cond
                } else {
                    CForPhase::Update
                };
                parser
                    .frames
                    .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                        for_node,
                        phase: next,
                    }));
                return Ok(());
            }
            parser
                .frames
                .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                    for_node,
                    phase,
                }));
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::CForSemiOrClose,
                min_prec: 1_u8,
            }));
            Ok(())
        }
        CForPhase::Update => {
            if parser.starts_with(b"))") == Flag::Raised {
                return finish_cfor_header(parser, for_node);
            }
            parser
                .frames
                .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                    for_node,
                    phase,
                }));
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::CForSemiOrClose,
                min_prec: 1_u8,
            }));
            Ok(())
        }
        CForPhase::Body => Err(ParseFailure::Library),
    }
}

/// Consume `))` on a C-style `for` header and start its `do ... done` or `{ ...; }` body.
fn finish_cfor_header(parser: &mut BashParser<'_, '_>, for_node: u32) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::DoubleRParen, Field::None, start, end);
    parser.set_end(for_node, end)?;
    parser.skip_hspace();
    if parser.peek() == b';' {
        let semi_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Semi, Field::None, semi_s, parser.pos_u32());
    }
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
                while_node: for_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() == b'{' && is_kw_boundary(parser.peek_at(1_usize)) == Flag::Raised {
        let bs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let be = parser.pos_u32();
        parser.emit_tok(Token::LBrace, Field::None, bs, be);
        let grp = parser.alloc_node(Node::CompoundStatement, bs, be)?;
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                for_node,
                phase: CForPhase::Body,
            }));
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::FinishBraceGroup {
                node: grp,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: grp,
            stop: StmtStop::RBrace,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: 0_u32,
        }));
        return Ok(());
    }
    start_do_group(parser, for_node)
}

/// Attach completed C-style `for` expression or body and advance phase.
pub(super) fn step_cfor_after(
    parser: &mut BashParser<'_, '_>,
    for_node: u32,
    phase: CForPhase,
) -> Result<(), ParseFailure> {
    let part = parser.pop_value()?;
    let p_end = parser.node_end(part)?;
    let field = match phase {
        CForPhase::Init => Field::Initializer,
        CForPhase::Cond => Field::Condition,
        CForPhase::Update => Field::Update,
        CForPhase::Body => Field::Body,
    };
    parser.append_child(for_node, part, field)?;
    parser.set_end(for_node, p_end)?;
    if phase == CForPhase::Body {
        parser.values.push(for_node);
        return Ok(());
    }
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                for_node,
                phase,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() == b',' {
        let cs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Comma, Field::None, cs, parser.pos_u32());
    }
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::CForLoop {
            for_node,
            phase,
        }));
    Ok(())
}

/// Step `case word in ... esac`.
pub(super) fn step_case_loop(
    parser: &mut BashParser<'_, '_>,
    case_node: u32,
    phase: CasePhase,
) -> Result<(), ParseFailure> {
    match phase {
        CasePhase::ExpectIn => {
            let subj = parser.pop_value()?;
            parser.append_child(case_node, subj, Field::Value)?;
            step_case_loop(parser, case_node, CasePhase::ExpectInKeyword)
        }
        CasePhase::ExpectInKeyword => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                        case_node,
                        phase: CasePhase::ExpectInKeyword,
                    }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            if parser.eat_keyword(b"in", Token::KwIn) == Flag::Lowered {
                return Err(parser.syntax_err_here());
            }
            parser
                .frames
                .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                    case_node,
                    phase: CasePhase::Items,
                }));
            Ok(())
        }
        CasePhase::Items => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                        case_node,
                        phase: CasePhase::Items,
                    }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            if parser.eat_keyword(b"esac", Token::KwEsac) == Flag::Raised {
                parser.set_end(case_node, parser.pos_u32())?;
                parser.values.push(case_node);
                return Ok(());
            }
            if parser.at_eof() == Flag::Raised {
                return Err(parser.syntax_err_here());
            }
            let item_s = parser.pos_u32();
            if parser.peek() == b'(' {
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::LParen, Field::None, item_s, parser.pos_u32());
                parser.skip_hspace();
            }
            let item_node = parser.alloc_node(Node::CaseItem, item_s, parser.pos_u32())?;
            parser.append_child(case_node, item_node, Field::None)?;
            parser
                .frames
                .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterPat {
                    case_node,
                    item_node,
                }));
            parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                context: WordContext::CasePattern,
            }));
            Ok(())
        }
    }
}

/// Attach a completed `case` pattern and parse `|`-separated peers or body statements.
pub(super) fn step_case_item_after_pat(
    parser: &mut BashParser<'_, '_>,
    case_node: u32,
    item_node: u32,
) -> Result<(), ParseFailure> {
    let pat = parser.pop_value()?;
    let p_end = parser.node_end(pat)?;
    parser.append_child(item_node, pat, Field::Value)?;
    parser.set_end(item_node, p_end)?;
    parser.skip_hspace();
    if parser.peek() == b'|' {
        let ps = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Pipe, Field::None, ps, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterPat {
                case_node,
                item_node,
            }));
        parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::CasePattern,
        }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        return Ok(());
    }
    if parser.peek() != b')' {
        return Err(parser.syntax_err_here());
    }
    let rp_s = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let rp_e = parser.pos_u32();
    parser.emit_tok(Token::RParen, Field::None, rp_s, rp_e);
    parser.set_end(item_node, rp_e)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterBody {
            case_node,
            item_node,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: item_node,
        stop: StmtStop::CaseItemEnd,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}

/// Consume one `case_item` terminator (`;;`, `;&`, `;;&`, or implicit before `esac`).
pub(super) fn step_case_item_after_body(
    parser: &mut BashParser<'_, '_>,
    case_node: u32,
    item_node: u32,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterBody {
                case_node,
                item_node,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.starts_with(b";;&") == Flag::Raised {
        if parser.version == BashVersion::Bash3 {
            let err_s = parser.pos_u32();
            let err_e = schemas::to_offset(parser.pos.saturating_add(3_usize)).0;
            return Err(BashParser::syntax_err_span(err_s, err_e));
        }
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(3_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::DoubleSemiAmp, Field::Fallthrough, start, end);
        parser.set_end(item_node, end)?;
    } else if parser.starts_with(b";;") == Flag::Raised {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(2_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::DoubleSemi, Field::Termination, start, end);
        parser.set_end(item_node, end)?;
    } else if parser.starts_with(b";&") == Flag::Raised {
        if parser.version == BashVersion::Bash3 {
            let err_s = parser.pos_u32();
            let err_e = schemas::to_offset(parser.pos.saturating_add(2_usize)).0;
            return Err(BashParser::syntax_err_span(err_s, err_e));
        }
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(2_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::SemiAmp, Field::Fallthrough, start, end);
        parser.set_end(item_node, end)?;
    } else if parser.peek_keyword(b"esac") == Flag::Lowered {
        return Err(parser.syntax_err_here());
    } else {
        // Final case item without `;;` before `esac`.
    }
    let i_end = parser.node_end(item_node)?;
    parser.set_end(case_node, i_end)?;
    parser
        .frames
        .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
            case_node,
            phase: CasePhase::Items,
        }));
    Ok(())
}
