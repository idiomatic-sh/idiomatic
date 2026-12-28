//! Iterative parsing of `${ ... }` parameter expansions and `$(( ... ))` / `$[ ... ]` arithmetic expansions.

use super::super::schemas;
use super::super::types::{OpToken, ParseFailure};
use super::parser::{BashParser, is_ident_cont, is_ident_start, is_special_var};
use super::parser_assign;
use super::parser_frames::{
    ArithExpStyle, ArithFrame, ArithStop, CmdFrame, ExpandPhase, ParseFrame, WordContext, WordFrame,
};
use super::parser_word;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

/// Start `${ ... }` `Node::Expansion`, scanning optional prefix (`#`/`!`) and variable/subscript target.
pub(super) fn start_param_expansion(parser: &mut BashParser<'_, '_>) -> Result<(), ParseFailure> {
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let open_e = parser.pos_u32();
    parser.emit_tok(Token::DollarLBrace, Field::None, start, open_e);
    let exp_node = parser.alloc_node(Node::Expansion, start, open_e)?;
    if parser.peek() == b'#' && parser.peek_at(1_usize) != b'}' {
        let hs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Hash, Field::None, hs, parser.pos_u32());
    } else if parser.peek() == b'!' && parser.peek_at(1_usize) != b'}' {
        let bs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Bang, Field::None, bs, parser.pos_u32());
    } else {
        // No prefix operator.
    }
    if is_ident_start(parser.peek()) == Flag::Raised {
        return scan_expansion_ident_target(parser, exp_node);
    }
    if is_special_var(parser.peek()) == Flag::Raised {
        let vs = parser.pos_u32();
        if parser.peek().is_ascii_digit() {
            while parser.pos < parser.bytes.len() && parser.peek().is_ascii_digit() {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
        } else {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
        let ve = parser.pos_u32();
        let svar = parser.alloc_node(Node::SpecialVariableName, vs, ve)?;
        parser.append_child(exp_node, svar, Field::None)?;
    }
    parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
        exp_node,
        phase: ExpandPhase::AfterTarget,
    }));
    Ok(())
}

/// Scan an identifier or quote-aware `arr[idx]` target inside `${...}`.
fn scan_expansion_ident_target(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
) -> Result<(), ParseFailure> {
    let vs = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    while parser.pos < parser.bytes.len() && is_ident_cont(parser.peek()) == Flag::Raised {
        parser.pos = parser.pos.saturating_add(1_usize);
    }
    let ve = parser.pos_u32();
    let var = parser.alloc_node(Node::VariableName, vs, ve)?;
    if parser.peek() == b'[' {
        let lb_pos = parser.pos;
        let lb_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let lb_e = parser.pos_u32();
        parser.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
        let sub = parser.alloc_node(Node::Subscript, vs, lb_e)?;
        parser.append_child(sub, var, Field::Name)?;
        parser.append_child(exp_node, sub, Field::None)?;
        parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: ExpandPhase::AfterTarget,
        }));
        let frame_base = parser.frames.len();
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::FinishSubscript { sub_node: sub }));
        if parser_assign::push_subscript_index(parser, lb_pos)? == Flag::Lowered {
            parser.frames.truncate(frame_base);
            parser.skip_hspace();
            if parser.peek() != b']' {
                return Err(parser.syntax_err_here());
            }
            let rb_s = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let rb_e = parser.pos_u32();
            parser.emit_tok(Token::RBracket, Field::None, rb_s, rb_e);
            parser.set_end(sub, rb_e)?;
        }
        return Ok(());
    }
    parser.append_child(exp_node, var, Field::None)?;
    parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
        exp_node,
        phase: ExpandPhase::AfterTarget,
    }));
    Ok(())
}

/// Step `${ ... }` after target, operator, slash-pattern, or slice offset/length.
pub(super) fn step_expand_loop(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    phase: ExpandPhase,
) -> Result<(), ParseFailure> {
    match phase {
        ExpandPhase::AfterTarget => {
            if let Some(sub) = parser.values.last().copied()
                && parser.draft_node(sub)?.kind == Node::Subscript
                && parser.draft_node(exp_node)?.last_child == sub
            {
                let popped = parser.pop_value()?;
                let s_end = parser.node_end(popped)?;
                parser.set_end(exp_node, s_end)?;
            }
            step_expand_after_target(parser, exp_node)
        }
        ExpandPhase::AfterSlashPat => {
            if let Some(pat) = parser.values.pop() {
                parser.append_child(exp_node, pat, Field::None)?;
            }
            if parser.peek() == b'/' {
                let ss = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Slash, Field::Operator, ss, parser.pos_u32());
                if parser.peek() == b'}' {
                    return close_expansion(parser, exp_node);
                }
                parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                    exp_node,
                    phase: ExpandPhase::ExpectClose,
                }));
                parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                    context: WordContext::ExpansionRep,
                }));
                return Ok(());
            }
            close_expansion(parser, exp_node)
        }
        ExpandPhase::AfterSliceOff => {
            if let Some(off) = parser.values.pop() {
                parser.append_child(exp_node, off, Field::None)?;
            }
            parser.skip_hspace();
            if parser.peek() == b':' {
                let cs = parser.pos_u32();
                parser.pos = parser.pos.saturating_add(1_usize);
                parser.emit_tok(Token::Colon, Field::Operator, cs, parser.pos_u32());
                parser.skip_hspace();
                parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                    exp_node,
                    phase: ExpandPhase::AfterSliceLen,
                }));
                if parser.peek() != b'}' {
                    parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                        stop: ArithStop::ExpansionColonOrBrace,
                        min_prec: 1_u8,
                    }));
                }
                return Ok(());
            }
            close_expansion(parser, exp_node)
        }
        ExpandPhase::AfterSliceLen | ExpandPhase::ExpectClose => {
            if let Some(val) = parser.values.pop() {
                parser.append_child(exp_node, val, Field::None)?;
            }
            close_expansion(parser, exp_node)
        }
    }
}

/// Dispatch the optional parameter expansion operator following the target variable/subscript.
fn step_expand_after_target(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
) -> Result<(), ParseFailure> {
    if parser.peek() == b'}' {
        return close_expansion(parser, exp_node);
    }
    let op_s = parser.pos_u32();
    if let ExpOpLen::Matched(len) = match_default_exp_op(parser) {
        return step_expand_default_op(parser, exp_node, op_s, len);
    }
    if matches!(parser.peek(), b'#' | b'%' | b'^' | b',') {
        return step_expand_pattern_op(parser, exp_node, op_s);
    }
    if parser.peek() == b'/' {
        let (op_tok, op_len) = if parser.starts_with(b"//") == Flag::Raised {
            (Token::DoubleSlash, 2_usize)
        } else if parser.starts_with(b"/#") == Flag::Raised
            || parser.starts_with(b"/%") == Flag::Raised
        {
            (Token::ExpOp, 2_usize)
        } else {
            (Token::Slash, 1_usize)
        };
        parser.pos = parser.pos.saturating_add(op_len);
        let op_e = parser.pos_u32();
        parser.emit_tok(op_tok, Field::Operator, op_s, op_e);
        parser.set_op(
            exp_node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        return scan_expansion_regex_until(parser, exp_node, b'/', ExpandPhase::AfterSlashPat);
    }
    if parser.peek() == b':' {
        parser.pos = parser.pos.saturating_add(1_usize);
        let op_e = parser.pos_u32();
        parser.emit_tok(Token::Colon, Field::Operator, op_s, op_e);
        parser.set_op(
            exp_node,
            OpToken::Tok {
                kind: Token::Colon,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        parser.skip_hspace();
        parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: ExpandPhase::AfterSliceOff,
        }));
        if !matches!(parser.peek(), b':' | b'}') {
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::ExpansionColonOrBrace,
                min_prec: 1_u8,
            }));
        }
        return Ok(());
    }
    if parser.peek() == b'@' {
        return step_expand_transform_op(parser, exp_node, op_s);
    }
    if parser.peek() == b'*' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Star, Field::Operator, start, parser.pos_u32());
        return close_expansion(parser, exp_node);
    }
    Err(parser.syntax_err_here())
}

/// Handle `${var@Q|E|P|A|a|U|u|L|K|k}` parameter transformation operator with Bash version checks.
fn step_expand_transform_op(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    op_s: u32,
) -> Result<(), ParseFailure> {
    let next = parser.peek_at(1_usize);
    if next == b'}' {
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::At, Field::Operator, op_s, parser.pos_u32());
        return close_expansion(parser, exp_node);
    }
    if parser.version == BashVersion::Bash3 {
        let err_e =
            schemas::to_offset(parser.pos.saturating_add(2_usize).min(parser.bytes.len())).0;
        return Err(BashParser::syntax_err_span(op_s, err_e));
    }
    let valid_for_version = match next {
        b'Q' | b'E' | b'P' | b'A' | b'a' => Flag::Raised,
        b'U' | b'u' | b'L' | b'K' | b'k' if parser.version == BashVersion::Bash5 => Flag::Raised,
        _ => Flag::Lowered,
    };
    if valid_for_version == Flag::Lowered {
        let err_e =
            schemas::to_offset(parser.pos.saturating_add(2_usize).min(parser.bytes.len())).0;
        return Err(BashParser::syntax_err_span(op_s, err_e));
    }
    parser.pos = parser.pos.saturating_add(1_usize);
    let at_e = parser.pos_u32();
    parser.emit_tok(Token::At, Field::Operator, op_s, at_e);
    let cs = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    parser.emit_tok(Token::PunctLex, Field::Operator, cs, parser.pos_u32());
    close_expansion(parser, exp_node)
}

/// Handle `:-`, `:=`, `:?`, `:+`, `-`, `=`, `?`, `+` inside `${...}`.
fn step_expand_default_op(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    op_s: u32,
    len: usize,
) -> Result<(), ParseFailure> {
    let op_tok = if len == 2_usize {
        Token::ExpOp
    } else {
        match parser.peek() {
            b'-' => Token::Minus,
            b'=' => Token::Eq,
            b'?' => Token::Question,
            b'+' => Token::Plus,
            _ => Token::ExpOp,
        }
    };
    parser.pos = parser.pos.saturating_add(len);
    let op_e = parser.pos_u32();
    parser.emit_tok(op_tok, Field::Operator, op_s, op_e);
    parser.set_op(
        exp_node,
        OpToken::Tok {
            kind: op_tok,
            field: Field::Operator,
            start: op_s,
            end: op_e,
        },
    )?;
    if parser.peek() == b'}' {
        return close_expansion(parser, exp_node);
    }
    parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
        exp_node,
        phase: ExpandPhase::ExpectClose,
    }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::ExpansionVal,
    }));
    Ok(())
}

/// Handle `#`, `##`, `%`, `%%`, `^`, `^^`, `,`, `,,` inside `${...}`.
fn step_expand_pattern_op(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    op_s: u32,
) -> Result<(), ParseFailure> {
    let ch = parser.peek();
    let doubled = parser.peek_at(1_usize) == ch;
    let op_len = if doubled { 2_usize } else { 1_usize };
    if matches!(ch, b'^' | b',') && parser.version == BashVersion::Bash3 {
        let err_e = schemas::to_offset(parser.pos.saturating_add(op_len)).0;
        return Err(BashParser::syntax_err_span(op_s, err_e));
    }
    let op_tok = match (ch, doubled) {
        (b'#', true) => Token::DoubleHash,
        (b'#', false) => Token::Hash,
        (b'%', true) => Token::DoublePercent,
        (b'%', false) => Token::Percent,
        (b'^' | b',', true) => Token::ExpOp,
        (b'^', false) => Token::Caret,
        _ => Token::Comma,
    };
    parser.pos = parser.pos.saturating_add(op_len);
    let op_e = parser.pos_u32();
    parser.emit_tok(op_tok, Field::Operator, op_s, op_e);
    parser.set_op(
        exp_node,
        OpToken::Tok {
            kind: op_tok,
            field: Field::Operator,
            start: op_s,
            end: op_e,
        },
    )?;
    scan_expansion_regex_until(parser, exp_node, b'}', ExpandPhase::ExpectClose)
}

/// Length of a matched parameter expansion default/alt/assign/error operator.
enum ExpOpLen {
    /// No default/alt operator at cursor.
    Absent,
    /// Matched operator of `1` or `2` bytes.
    Matched(usize),
}

/// Match `:-`, `:=`, `:?`, `:+`, `-`, `=`, `?`, `+` at `parser.pos`.
fn match_default_exp_op(parser: &BashParser<'_, '_>) -> ExpOpLen {
    if parser.peek() == b':' && matches!(parser.peek_at(1_usize), b'-' | b'=' | b'?' | b'+') {
        ExpOpLen::Matched(2_usize)
    } else if matches!(parser.peek(), b'-' | b'=' | b'?' | b'+') {
        ExpOpLen::Matched(1_usize)
    } else {
        ExpOpLen::Absent
    }
}

/// Scan the pattern inside `${var#pat}`, `${var%pat}`, or `${var/pat/rep}`.
fn scan_expansion_regex_until(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    stop_byte: u8,
    next_phase: ExpandPhase,
) -> Result<(), ParseFailure> {
    if parser.peek() == b'}' || parser.peek() == stop_byte {
        parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: next_phase,
        }));
        return Ok(());
    }
    if parser.peek() == b'"' && is_only_quoted_until(parser, b'"', stop_byte) == Flag::Raised {
        parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: next_phase,
        }));
        return parser_word::start_double_string(parser);
    }
    if parser.peek() == b'\'' && is_only_quoted_until(parser, b'\'', stop_byte) == Flag::Raised {
        let raw_str = parser_word::scan_raw_string(parser)?;
        parser.append_child(exp_node, raw_str, Field::None)?;
        parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: next_phase,
        }));
        return Ok(());
    }
    let start = parser.pos_u32();
    advance_expansion_pattern(parser, stop_byte);
    let end = parser.pos_u32();
    if end > start {
        let reg = parser.alloc_node(Node::Regex, start, end)?;
        parser.append_child(exp_node, reg, Field::None)?;
    }
    parser.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
        exp_node,
        phase: next_phase,
    }));
    Ok(())
}

/// Advance `parser.pos` across an unquoted or mixed-quote pattern inside `${...}` until `}` or `stop_byte`.
fn advance_expansion_pattern(parser: &mut BashParser<'_, '_>, stop_byte: u8) {
    let mut brace_depth = 0_usize;
    let mut paren_depth = 0_usize;
    while parser.pos < parser.bytes.len() {
        let byte = parser.peek();
        if byte == b'\\' && parser.pos.saturating_add(1_usize) < parser.bytes.len() {
            parser.pos = parser.pos.saturating_add(2_usize);
        } else if byte == b'\'' {
            parser.pos = parser.pos.saturating_add(1_usize);
            while parser.pos < parser.bytes.len() && parser.peek() != b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
            if parser.peek() == b'\'' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
        } else if byte == b'"' {
            parser.pos = parser.pos.saturating_add(1_usize);
            while parser.pos < parser.bytes.len() && parser.peek() != b'"' {
                if parser.peek() == b'\\' && parser.pos.saturating_add(1_usize) < parser.bytes.len()
                {
                    parser.pos = parser.pos.saturating_add(2_usize);
                } else {
                    parser.pos = parser.pos.saturating_add(1_usize);
                }
            }
            if parser.peek() == b'"' {
                parser.pos = parser.pos.saturating_add(1_usize);
            }
        } else if byte == b'{' {
            brace_depth = brace_depth.saturating_add(1_usize);
            parser.pos = parser.pos.saturating_add(1_usize);
        } else if byte == b'}' {
            if brace_depth == 0_usize && paren_depth == 0_usize {
                break;
            }
            brace_depth = brace_depth.saturating_sub(1_usize);
            parser.pos = parser.pos.saturating_add(1_usize);
        } else if byte == b'(' {
            paren_depth = paren_depth.saturating_add(1_usize);
            parser.pos = parser.pos.saturating_add(1_usize);
        } else if byte == b')' && paren_depth > 0_usize {
            paren_depth = paren_depth.saturating_sub(1_usize);
            parser.pos = parser.pos.saturating_add(1_usize);
        } else if brace_depth == 0_usize && paren_depth == 0_usize && byte == stop_byte {
            break;
        } else {
            parser.pos = parser.pos.saturating_add(1_usize);
        }
    }
}

/// Check if a quoted segment starting with `quote` ends immediately before `}` or `stop_byte`.
fn is_only_quoted_until(parser: &BashParser<'_, '_>, quote: u8, stop_byte: u8) -> Flag {
    let mut scan = parser.pos.saturating_add(1_usize);
    while scan < parser.bytes.len() {
        let byte = parser.bytes.get(scan).copied().unwrap_or(0_u8);
        if quote == b'"' && byte == b'\\' {
            scan = scan.saturating_add(2_usize);
            continue;
        }
        if byte == quote {
            let after = parser
                .bytes
                .get(scan.saturating_add(1_usize))
                .copied()
                .unwrap_or(0_u8);
            return if after == b'}' || after == stop_byte {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        scan = scan.saturating_add(1_usize);
    }
    Flag::Lowered
}

/// Close `${ ... }` with `}` and push `exp_node` onto `parser.values`.
fn close_expansion(parser: &mut BashParser<'_, '_>, exp_node: u32) -> Result<(), ParseFailure> {
    if parser.peek() != b'}' {
        return Err(parser.syntax_err_here());
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::RBrace, Field::None, start, end);
    parser.set_end(exp_node, end)?;
    parser.values.push(exp_node);
    Ok(())
}

/// Step `$(( expr, ... ))` or `$[ expr ]` arithmetic expansion.
pub(super) fn step_arith_exp_loop(
    parser: &mut BashParser<'_, '_>,
    exp_node: u32,
    style: ArithExpStyle,
) -> Result<(), ParseFailure> {
    if let Some(expr) = parser.values.pop() {
        let e_end = parser.node_end(expr)?;
        parser.append_child(exp_node, expr, Field::None)?;
        parser.set_end(exp_node, e_end)?;
    }
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::ArithExpLoop {
                exp_node,
                style,
            }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if style == ArithExpStyle::LegacyBracket {
        if parser.peek() != b']' {
            return Err(parser.syntax_err_here());
        }
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::RBracket, Field::None, start, end);
        parser.set_end(exp_node, end)?;
        parser.values.push(exp_node);
        return Ok(());
    }
    if parser.peek() == b',' {
        let cs = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        parser.emit_tok(Token::Comma, Field::None, cs, parser.pos_u32());
        parser
            .frames
            .push(ParseFrame::Word(WordFrame::ArithExpLoop {
                exp_node,
                style,
            }));
        parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
            stop: ArithStop::DoubleRParen,
            min_prec: 1_u8,
        }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
        return Ok(());
    }
    if parser.starts_with(b"))") == Flag::Lowered {
        return Err(parser.syntax_err_here());
    }
    let start = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(2_usize);
    let end = parser.pos_u32();
    parser.emit_tok(Token::DoubleRParen, Field::None, start, end);
    parser.set_end(exp_node, end)?;
    parser.values.push(exp_node);
    Ok(())
}
