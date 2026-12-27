//! Iterative parsing of Bash words, concatenations, strings, `$` constructs, and substitutions.

use super::super::constants::NONE_NODE;
use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, is_ident_cont, is_ident_start, is_special_var};
use super::parser_expand;
use super::parser_frames::{
    ArithExpStyle, ArithFrame, ArithStop, CmdFrame, CmdSubstStyle, ParseFrame, StmtListReq,
    StmtStop, WordContext, WordFrame,
};
use super::parser_redir;
use super::parser_word_atoms::{self, BraceMatch};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Re-export `scan_raw_string` for `parser_arith`, `parser_cond`, and `parser_expand`.
pub(super) use parser_word_atoms::scan_raw_string;

/// Dispatch all word, string, parameter expansion, command/process substitution, heredoc, and arith-exp frames.
pub(super) fn step_word(
    parser: &mut BashParser<'_, '_>,
    frame: WordFrame,
) -> Result<(), ParseFailure> {
    match frame {
        WordFrame::ParseWord { context } => {
            parser.frames.push(ParseFrame::Word(WordFrame::WordLoop {
                first_part: NONE_NODE,
                concat_node: NONE_NODE,
                context,
            }));
            parse_one_word_part(parser, context)
        }
        WordFrame::WordLoop {
            first_part,
            concat_node,
            context,
        } => step_word_loop(parser, first_part, concat_node, context),
        WordFrame::DoubleStringLoop { str_node } => step_double_string(parser, str_node),
        WordFrame::DoubleStringAfterInterp { str_node } => {
            let interp = parser.pop_value()?;
            let i_end = parser.node_end(interp)?;
            parser.append_child(str_node, interp, Field::None)?;
            parser.set_end(str_node, i_end)?;
            parser
                .frames
                .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
            Ok(())
        }
        WordFrame::FinishWrappedChild { outer_node } => {
            let inner = parser.pop_value()?;
            let i_end = parser.node_end(inner)?;
            parser.append_child(outer_node, inner, Field::None)?;
            parser.set_end(outer_node, i_end)?;
            parser.values.push(outer_node);
            Ok(())
        }
        WordFrame::FinishCmdSubst { subst_node, style } => {
            step_finish_cmd_subst(parser, subst_node, style)
        }
        WordFrame::FinishProcSubst { proc_node } => {
            if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
                parser
                    .frames
                    .push(ParseFrame::Word(WordFrame::FinishProcSubst { proc_node }));
                parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                return Ok(());
            }
            if parser.peek() != b')' {
                return Err(parser.syntax_err_here());
            }
            let start = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let end = parser.pos_u32();
            parser.emit_tok(Token::RParen, Field::None, start, end);
            parser.set_end(proc_node, end)?;
            parser.values.push(proc_node);
            Ok(())
        }
        WordFrame::ExpandLoop { exp_node, phase } => {
            parser_expand::step_expand_loop(parser, exp_node, phase)
        }
        WordFrame::ArithExpLoop { exp_node, style } => {
            parser_expand::step_arith_exp_loop(parser, exp_node, style)
        }
        WordFrame::HeredocBodyLoop {
            body_node,
            body_end,
        } => parser_redir::step_heredoc_body_loop(parser, body_node, body_end),
        WordFrame::HeredocBodyAfterInterp {
            body_node,
            body_end,
        } => parser_redir::step_heredoc_body_after_interp(parser, body_node, body_end),
        WordFrame::FinishHeredocBody(state) => {
            parser_redir::step_finish_heredoc_body(parser, state)
        }
    }
}

/// Continue collecting adjacent word parts into a single part or `Node::Concatenation`.
fn step_word_loop(
    parser: &mut BashParser<'_, '_>,
    first_part: u32,
    concat_node: u32,
    context: WordContext,
) -> Result<(), ParseFailure> {
    let part = parser.pop_value()?;
    let (next_first, next_concat) = if first_part == NONE_NODE {
        (part, NONE_NODE)
    } else if concat_node == NONE_NODE {
        let f_start = parser.node_start(first_part)?;
        let p_end = parser.node_end(part)?;
        let concat = parser.alloc_node(Node::Concatenation, f_start, p_end)?;
        parser.append_child(concat, first_part, Field::None)?;
        parser.append_child(concat, part, Field::None)?;
        (first_part, concat)
    } else {
        let p_end = parser.node_end(part)?;
        parser.append_child(concat_node, part, Field::None)?;
        parser.set_end(concat_node, p_end)?;
        (first_part, concat_node)
    };
    if at_word_end(parser, context) == Flag::Raised {
        parser.values.push(if next_concat == NONE_NODE {
            next_first
        } else {
            next_concat
        });
        return Ok(());
    }
    parser.frames.push(ParseFrame::Word(WordFrame::WordLoop {
        first_part: next_first,
        concat_node: next_concat,
        context,
    }));
    parse_one_word_part(parser, context)
}

/// Finish a `CommandSubstitution` expecting closing `)` or `` ` ``.
fn step_finish_cmd_subst(
    parser: &mut BashParser<'_, '_>,
    subst_node: u32,
    style: CmdSubstStyle,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
                subst_node,
                style,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    match style {
        CmdSubstStyle::DollarParen => {
            if parser.peek() != b')' {
                return Err(parser.syntax_err_here());
            }
            let start = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let end = parser.pos_u32();
            parser.emit_tok(Token::RParen, Field::None, start, end);
            parser.set_end(subst_node, end)?;
        }
        CmdSubstStyle::Backtick | CmdSubstStyle::DollarBacktick => {
            if parser.peek() != b'`' {
                return Err(parser.syntax_err_here());
            }
            parser.backtick_depth = parser.backtick_depth.saturating_sub(1_u32);
            let start = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let end = parser.pos_u32();
            parser.emit_tok(Token::Backtick, Field::None, start, end);
            parser.set_end(subst_node, end)?;
        }
    }
    parser.values.push(subst_node);
    Ok(())
}

/// Whether `parser.pos` terminates an unquoted Bash word in `context`.
pub(super) fn at_word_end(parser: &BashParser<'_, '_>, context: WordContext) -> Flag {
    if parser.at_eof() == Flag::Raised {
        return Flag::Raised;
    }
    let byte = parser.peek();
    if parser.backtick_depth > 0_u32 && byte == b'`' {
        return Flag::Raised;
    }
    if context == WordContext::SubscriptKey {
        return if byte == b']' {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if matches!(
        context,
        WordContext::ExpansionVal | WordContext::ExpansionRep
    ) {
        return if byte == b'}' {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
        return Flag::Raised;
    }
    match context {
        WordContext::ExpansionVal | WordContext::ExpansionRep | WordContext::SubscriptKey => {
            Flag::Lowered
        }
        WordContext::CasePattern => {
            if matches!(byte, b')' | b'|' | b';' | b'&') {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        WordContext::SingleTest => {
            if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>') {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        WordContext::DoubleTest => {
            if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>')
                || parser.starts_with(b"]]") == Flag::Raised
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        WordContext::ArrayElem => {
            if matches!(byte, b')' | b';' | b'&' | b'|' | b'<' | b'>') {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        WordContext::Normal | WordContext::AssignRhs => {
            if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>') {
                if (byte == b'<' || byte == b'>') && parser.peek_at(1_usize) == b'(' {
                    return Flag::Lowered;
                }
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
    }
}

/// Parse one contiguous part of a Bash word.
fn parse_one_word_part(
    parser: &mut BashParser<'_, '_>,
    context: WordContext,
) -> Result<(), ParseFailure> {
    let byte = parser.peek();
    if byte == b'\'' {
        let node = scan_raw_string(parser)?;
        parser.values.push(node);
        return Ok(());
    }
    if byte == b'"' {
        return start_double_string(parser);
    }
    if byte == b'$' {
        return start_dollar_construct(parser);
    }
    if byte == b'`' {
        return start_backtick(parser);
    }
    if context != WordContext::SubscriptKey
        && (byte == b'<' || byte == b'>')
        && parser.peek_at(1_usize) == b'('
    {
        let start = parser.pos_u32();
        let op_tok = if byte == b'<' {
            Token::ProcSubIn
        } else {
            Token::ProcSubOut
        };
        parser.pos = parser.pos.saturating_add(2_usize);
        let end = parser.pos_u32();
        parser.emit_tok(op_tok, Field::None, start, end);
        let pnode = parser.alloc_node(Node::ProcessSubstitution, start, end)?;
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::FinishProcSubst {
                proc_node: pnode,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: pnode,
            stop: StmtStop::RParen,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: 0_u32,
        }));
        return Ok(());
    }
    if context != WordContext::SubscriptKey
        && byte == b'{'
        && let BraceMatch::Matched(bnode) = parser_word_atoms::try_scan_brace_range(parser)?
    {
        parser.values.push(bnode);
        return Ok(());
    }
    if context != WordContext::SubscriptKey
        && matches!(byte, b'@' | b'!' | b'?' | b'+' | b'*')
        && parser.peek_at(1_usize) == b'('
    {
        let extglob = parser_word_atoms::scan_extglob(parser)?;
        parser.values.push(extglob);
        return Ok(());
    }
    let node = parser_word_atoms::scan_plain_word_chunk(parser, context)?;
    parser.values.push(node);
    Ok(())
}

/// Start a double-quoted `"..."` `Node::String`.
pub(super) fn start_double_string(parser: &mut BashParser<'_, '_>) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::DoubleQuote, Field::None, start, end);
    let str_node = parser.alloc_node(Node::String, start, end)?;
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
    Ok(())
}

/// Step a double-quoted `"..."` string iteratively, scanning `StringContent` and interpolations.
fn step_double_string(parser: &mut BashParser<'_, '_>, str_node: u32) -> Result<(), ParseFailure> {
    if parser.at_eof() == Flag::Raised {
        return Err(parser.syntax_err_here());
    }
    if parser.peek() == b'"' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::DoubleQuote, Field::None, start, end);
        parser.set_end(str_node, end)?;
        parser.values.push(str_node);
        return Ok(());
    }
    if parser.peek() == b'$' && starts_double_string_interp(parser.peek_at(1_usize)) == Flag::Raised
    {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::DoubleStringAfterInterp {
                str_node,
            }));
        return start_dollar_construct(parser);
    }
    if parser.peek() == b'`' {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::DoubleStringAfterInterp {
                str_node,
            }));
        return start_backtick(parser);
    }
    let chunk_s = parser.pos_u32();
    while parser.pos < parser.bytes.len() {
        let byte = parser.peek();
        if byte == b'"' || byte == b'`' {
            break;
        }
        if byte == b'$' {
            if starts_double_string_interp(parser.peek_at(1_usize)) == Flag::Raised {
                break;
            }
            parser.pos = parser.pos.saturating_add(1_usize);
            continue;
        }
        if byte == b'\\' {
            if parser.pos.saturating_add(1_usize) < parser.bytes.len() {
                parser.pos = parser.pos.saturating_add(2_usize);
            } else {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            continue;
        }
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let chunk_e = parser.pos_u32();
    if chunk_e > chunk_s {
        let content = parser.alloc_node(Node::StringContent, chunk_s, chunk_e)?;
        parser.append_child(str_node, content, Field::None)?;
        parser.set_end(str_node, chunk_e)?;
    }
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::DoubleStringLoop { str_node }));
    Ok(())
}

/// Whether `next` following `$` inside `"..."` or an unquoted here-document initiates an expansion.
#[inline]
pub(super) const fn starts_double_string_interp(next: u8) -> Flag {
    if next == b'{'
        || next == b'('
        || next == b'['
        || next == b'`'
        || matches!(is_ident_start(next), Flag::Raised)
        || matches!(is_special_var(next), Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Dispatch `$...` constructs (`$'...'`, `$"..."`, `$((...))`, `$[...]`, `$(...)`, `${...}`, `` $`...` ``, `$var`).
pub(super) fn start_dollar_construct(parser: &mut BashParser<'_, '_>) -> Result<(), ParseFailure> {
    let next = parser.peek_at(1_usize);
    if next == b'\'' {
        let node = parser_word_atoms::scan_ansi_c_string(parser)?;
        parser.values.push(node);
        return Ok(());
    }
    if next == b'"' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::Dollar, Field::None, start, end);
        let trans = parser.alloc_node(Node::TranslatedString, start, end)?;
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::FinishWrappedChild {
                outer_node: trans,
            }));
        return start_double_string(parser);
    }
    if next == b'(' && parser.peek_at(2_usize) == b'(' {
        return start_arith_expansion(parser, ArithExpStyle::DoubleParen);
    }
    if next == b'[' {
        return start_arith_expansion(parser, ArithExpStyle::LegacyBracket);
    }
    if next == b'(' {
        return start_dollar_cmd_subst(parser, CmdSubstStyle::DollarParen);
    }
    if next == b'`' {
        return start_dollar_cmd_subst(parser, CmdSubstStyle::DollarBacktick);
    }
    if next == b'{' {
        return parser_expand::start_param_expansion(parser);
    }
    if is_ident_start(next) == Flag::Raised {
        return scan_simple_var_expansion(parser, SimpleVarKind::Named);
    }
    if is_special_var(next) == Flag::Raised {
        return scan_simple_var_expansion(parser, SimpleVarKind::Special);
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    let word = parser.alloc_node(Node::Word, start, end)?;
    parser.values.push(word);
    Ok(())
}

/// Kind of `$name` vs `$?`/`$1` simple variable expansion.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SimpleVarKind {
    /// Named identifier (`$foo`).
    Named,
    /// Single-byte special/positional variable (`$?`, `$@`, `$1`).
    Special,
}

/// Start `$(( ... ))` or `$[ ... ]` arithmetic expansion.
fn start_arith_expansion(
    parser: &mut BashParser<'_, '_>,
    style: ArithExpStyle,
) -> Result<(), ParseFailure> {
    let (len, tok, stop) = match style {
        ArithExpStyle::LegacyBracket => (2_usize, Token::DollarLBracket, ArithStop::RBracket),
        ArithExpStyle::DoubleParen => (3_usize, Token::DollarDoubleLParen, ArithStop::DoubleRParen),
    };
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(len);
    let end = parser.pos_u32();
    parser.emit_tok(tok, Field::None, start, end);
    let exp = parser.alloc_node(Node::ArithmeticExpansion, start, end)?;
    parser.set_op(
        exp,
        OpToken::Tok {
            kind: tok,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::ArithExpLoop {
            exp_node: exp,
            style,
        }));
    let paused = parser.skip_ws_and_newlines_or_pause();
    let is_empty = paused == Flag::Lowered
        && match style {
            ArithExpStyle::LegacyBracket => parser.peek() == b']',
            ArithExpStyle::DoubleParen => parser.starts_with(b"))") == Flag::Raised,
        };
    if !is_empty {
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop,
            min_prec: 1_u8,
        }));
        if paused == Flag::Raised {
            parser
                .frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        }
    }
    Ok(())
}

/// Start `$( ... )` or `` $` ... ` `` command substitution.
fn start_dollar_cmd_subst(
    parser: &mut BashParser<'_, '_>,
    style: CmdSubstStyle,
) -> Result<(), ParseFailure> {
    let (tok, stop) = match style {
        CmdSubstStyle::DollarParen => (Token::DollarLParen, StmtStop::RParen),
        CmdSubstStyle::DollarBacktick | CmdSubstStyle::Backtick => {
            parser.backtick_depth = parser.backtick_depth.saturating_add(1_u32);
            (Token::DollarBacktick, StmtStop::Backtick)
        }
    };
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(tok, Field::None, start, end);
    let subst = parser.alloc_node(Node::CommandSubstitution, start, end)?;
    parser.set_op(
        subst,
        OpToken::Tok {
            kind: tok,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
            subst_node: subst,
            style,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: subst,
        stop,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}

/// Scan `$name` or `$?`/`$1`/`$@` into `Node::SimpleExpansion`.
fn scan_simple_var_expansion(
    parser: &mut BashParser<'_, '_>,
    kind: SimpleVarKind,
) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let d_end = parser.pos_u32();
    parser.emit_tok(Token::Dollar, Field::None, start, d_end);
    let v_start = d_end;
    parser.pos = parser.pos.saturating_add(1_usize);
    let child_kind = match kind {
        SimpleVarKind::Special => Node::SpecialVariableName,
        SimpleVarKind::Named => {
            while parser.pos < parser.bytes.len() && is_ident_cont(parser.peek()) == Flag::Raised {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            Node::VariableName
        }
    };
    let v_end = parser.pos_u32();
    let child = parser.alloc_node(child_kind, v_start, v_end)?;
    let exp = parser.alloc_node(Node::SimpleExpansion, start, v_end)?;
    parser.append_child(exp, child, Field::None)?;
    parser.values.push(exp);
    Ok(())
}

/// Start a backtick command substitution `` `...` ``.
pub(super) fn start_backtick(parser: &mut BashParser<'_, '_>) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::Backtick, Field::None, start, end);
    parser.backtick_depth = parser.backtick_depth.saturating_add(1_u32);
    let subst = parser.alloc_node(Node::CommandSubstitution, start, end)?;
    parser.set_op(
        subst,
        OpToken::Tok {
            kind: Token::Backtick,
            field: Field::None,
            start,
            end,
        },
    )?;
    parser
        .frames
        .push(ParseFrame::Word(WordFrame::FinishCmdSubst {
            subst_node: subst,
            style: CmdSubstStyle::Backtick,
        }));
    parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
        parent: subst,
        stop: StmtStop::Backtick,
        field: Field::None,
        req: StmtListReq::AllowEmpty,
        count: 0_u32,
    }));
    Ok(())
}
