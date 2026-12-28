//! Iterative parsing of Bash variable assignments, array literals, and quote-aware subscripts.

use super::super::schemas;
use super::super::types::{OpToken, OptionalIdx, ParseFailure};
use super::parser::{BashParser, is_ident_cont, is_ident_start, is_kw_boundary};
use super::parser_frames::{
    ArithFrame, ArithStop, CmdFrame, ParseFrame, SimpleCmdKind, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Skip past a single-quoted `'...'` literal starting at `start`, returning the index after `'`.
fn skip_single_quoted(bytes: &[u8], start: usize) -> OptionalIdx {
    let mut scan = start.saturating_add(1_usize);
    while scan < bytes.len() {
        if bytes.get(scan) == Some(&b'\'') {
            return OptionalIdx::At(schemas::to_offset(scan.saturating_add(1_usize)).0);
        }
        scan = scan.saturating_add(1_usize);
    }
    OptionalIdx::Absent
}

/// Skip past a double-quoted `"..."` literal starting at `start`, returning the index after `"`.
fn skip_double_quoted(bytes: &[u8], start: usize) -> OptionalIdx {
    let mut scan = start.saturating_add(1_usize);
    while scan < bytes.len() {
        match bytes.get(scan).copied().unwrap_or(0_u8) {
            b'\\' => scan = scan.saturating_add(2_usize),
            b'"' => return OptionalIdx::At(schemas::to_offset(scan.saturating_add(1_usize)).0),
            _ => scan = scan.saturating_add(1_usize),
        }
    }
    OptionalIdx::Absent
}

/// Skip past a balanced delimited construct (`$(...)`, `${...}`, `` `...` ``) inside a subscript.
fn skip_balanced_subst(bytes: &[u8], start: usize, open: u8, close: u8) -> OptionalIdx {
    let mut scan = start;
    let mut depth = 1_usize;
    while scan < bytes.len() && depth > 0_usize {
        let byte = bytes.get(scan).copied().unwrap_or(0_u8);
        if byte == b'\\' {
            scan = scan.saturating_add(2_usize);
        } else if byte == b'\'' {
            let OptionalIdx::At(next) = skip_single_quoted(bytes, scan) else {
                return OptionalIdx::Absent;
            };
            scan = schemas::u32_to_usize(next);
        } else if byte == b'"' {
            let OptionalIdx::At(next) = skip_double_quoted(bytes, scan) else {
                return OptionalIdx::Absent;
            };
            scan = schemas::u32_to_usize(next);
        } else if byte == close {
            depth = depth.saturating_sub(1_usize);
            scan = scan.saturating_add(1_usize);
        } else if byte == open && open != close {
            depth = depth.saturating_add(1_usize);
            scan = scan.saturating_add(1_usize);
        } else {
            scan = scan.saturating_add(1_usize);
        }
    }
    if depth == 0_usize {
        OptionalIdx::At(schemas::to_offset(scan).0)
    } else {
        OptionalIdx::Absent
    }
}

/// Find the matching unquoted closing `]` for an opening `[` at `lbracket_pos`, respecting
/// single quotes, double quotes, backslash escapes, nested `[...]`, and `$` substitutions.
pub(super) fn find_subscript_close(bytes: &[u8], lbracket_pos: usize) -> OptionalIdx {
    let mut scan = lbracket_pos.saturating_add(1_usize);
    let mut depth = 1_usize;
    while scan < bytes.len() && depth > 0_usize {
        match bytes.get(scan).copied().unwrap_or(0_u8) {
            b'\\' => scan = scan.saturating_add(2_usize),
            b'\'' => {
                let OptionalIdx::At(next) = skip_single_quoted(bytes, scan) else {
                    return OptionalIdx::Absent;
                };
                scan = schemas::u32_to_usize(next);
            }
            b'"' => {
                let OptionalIdx::At(next) = skip_double_quoted(bytes, scan) else {
                    return OptionalIdx::Absent;
                };
                scan = schemas::u32_to_usize(next);
            }
            b'$' if bytes.get(scan.saturating_add(1_usize)) == Some(&b'\'') => {
                let mut inner = scan.saturating_add(2_usize);
                while inner < bytes.len() && bytes.get(inner) != Some(&b'\'') {
                    if bytes.get(inner) == Some(&b'\\') {
                        inner = inner.saturating_add(2_usize);
                    } else {
                        inner = inner.saturating_add(1_usize);
                    }
                }
                if bytes.get(inner) != Some(&b'\'') {
                    return OptionalIdx::Absent;
                }
                scan = inner.saturating_add(1_usize);
            }
            b'$' if bytes.get(scan.saturating_add(1_usize)) == Some(&b'(') => {
                let OptionalIdx::At(next) =
                    skip_balanced_subst(bytes, scan.saturating_add(2_usize), b'(', b')')
                else {
                    return OptionalIdx::Absent;
                };
                scan = schemas::u32_to_usize(next);
            }
            b'$' if bytes.get(scan.saturating_add(1_usize)) == Some(&b'{') => {
                let OptionalIdx::At(next) =
                    skip_balanced_subst(bytes, scan.saturating_add(2_usize), b'{', b'}')
                else {
                    return OptionalIdx::Absent;
                };
                scan = schemas::u32_to_usize(next);
            }
            b'`' => {
                let OptionalIdx::At(next) =
                    skip_balanced_subst(bytes, scan.saturating_add(1_usize), b'`', b'`')
                else {
                    return OptionalIdx::Absent;
                };
                scan = schemas::u32_to_usize(next);
            }
            b'[' => {
                depth = depth.saturating_add(1_usize);
                scan = scan.saturating_add(1_usize);
            }
            b']' => {
                depth = depth.saturating_sub(1_usize);
                if depth == 0_usize {
                    return OptionalIdx::At(schemas::to_offset(scan).0);
                }
                scan = scan.saturating_add(1_usize);
            }
            b'\n' => return OptionalIdx::Absent,
            _ => scan = scan.saturating_add(1_usize),
        }
    }
    OptionalIdx::Absent
}

/// Grammatical category of a subscript inner slice `[start..end]`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SubscriptKind {
    /// Empty `[]` subscript.
    Empty,
    /// Array wildcard `@` or `*`.
    Wildcard,
    /// Valid Bash arithmetic expression (including standalone `$idx`, `"..."`, `'...'`, `i + 1`).
    Arith,
    /// General associative-array key word or concatenation (`foo.bar`, `a$b`, `"a"b`, `hello world`).
    KeyWord,
}

/// Skip a `$...` atom inside `classify_subscript_expr`, returning the index immediately after it.
fn skip_dollar_atom(bytes: &[u8], start: usize, end: usize) -> OptionalIdx {
    let next = bytes
        .get(start.saturating_add(1_usize))
        .copied()
        .unwrap_or(0_u8);
    if next == b'\'' {
        let mut scan = start.saturating_add(2_usize);
        while scan < end && bytes.get(scan) != Some(&b'\'') {
            if bytes.get(scan) == Some(&b'\\') {
                scan = scan.saturating_add(2_usize);
            } else {
                scan = scan.saturating_add(1_usize);
            }
        }
        return if scan < end && bytes.get(scan) == Some(&b'\'') {
            OptionalIdx::At(schemas::to_offset(scan.saturating_add(1_usize)).0)
        } else {
            OptionalIdx::Absent
        };
    }
    if next == b'"' {
        return skip_double_quoted(bytes, start.saturating_add(1_usize));
    }
    if next == b'(' {
        return skip_balanced_subst(bytes, start.saturating_add(2_usize), b'(', b')');
    }
    if next == b'{' {
        return skip_balanced_subst(bytes, start.saturating_add(2_usize), b'{', b'}');
    }
    if next == b'[' {
        return skip_balanced_subst(bytes, start.saturating_add(2_usize), b'[', b']');
    }
    if next == b'`' {
        return skip_balanced_subst(bytes, start.saturating_add(2_usize), b'`', b'`');
    }
    if is_ident_start(next) == Flag::Raised {
        let mut scan = start.saturating_add(2_usize);
        while scan < end && is_ident_cont(bytes.get(scan).copied().unwrap_or(0_u8)) == Flag::Raised
        {
            scan = scan.saturating_add(1_usize);
        }
        return OptionalIdx::At(schemas::to_offset(scan).0);
    }
    if matches!(
        next,
        b'?' | b'@' | b'*' | b'#' | b'-' | b'$' | b'!' | b'0'..=b'9'
    ) {
        return OptionalIdx::At(schemas::to_offset(start.saturating_add(2_usize)).0);
    }
    OptionalIdx::Absent
}

/// Advance past a single arithmetic atom (quoted string, `$`, backtick, number, or identifier)
/// within `bytes[scan..hi]`, returning the next index or `OptionalIdx::Absent` if non-arithmetic.
fn skip_subscript_arith_atom(bytes: &[u8], scan: usize, hi: usize, byte: u8) -> OptionalIdx {
    let next = match byte {
        b'\'' => skip_single_quoted(bytes, scan),
        b'"' => skip_double_quoted(bytes, scan),
        b'$' => skip_dollar_atom(bytes, scan, hi),
        b'`' => skip_balanced_subst(bytes, scan.saturating_add(1_usize), b'`', b'`'),
        _ if byte.is_ascii_digit() => {
            let mut pos = scan;
            while pos < hi
                && (bytes
                    .get(pos)
                    .copied()
                    .unwrap_or(0_u8)
                    .is_ascii_alphanumeric()
                    || matches!(bytes.get(pos), Some(b'#' | b'_' | b'@')))
            {
                pos = pos.saturating_add(1_usize);
            }
            OptionalIdx::At(schemas::to_offset(pos).0)
        }
        _ if is_ident_start(byte) == Flag::Raised => {
            let mut pos = scan.saturating_add(1_usize);
            while pos < hi && is_ident_cont(bytes.get(pos).copied().unwrap_or(0_u8)) == Flag::Raised
            {
                pos = pos.saturating_add(1_usize);
            }
            OptionalIdx::At(schemas::to_offset(pos).0)
        }
        _ => OptionalIdx::Absent,
    };
    let OptionalIdx::At(pos_u32) = next else {
        return OptionalIdx::Absent;
    };
    if schemas::u32_to_usize(pos_u32) > hi {
        OptionalIdx::Absent
    } else {
        OptionalIdx::At(pos_u32)
    }
}

/// Deterministically classify `bytes[start..end]` as empty, wildcard, arithmetic, or key word.
pub(super) fn classify_subscript_expr(bytes: &[u8], start: usize, end: usize) -> SubscriptKind {
    let mut lo = start;
    while lo < end && matches!(bytes.get(lo), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        lo = lo.saturating_add(1_usize);
    }
    let mut hi = end;
    while hi > lo
        && matches!(
            bytes.get(hi.saturating_sub(1_usize)),
            Some(b' ' | b'\t' | b'\r' | b'\n')
        )
    {
        hi = hi.saturating_sub(1_usize);
    }
    if lo >= hi {
        return SubscriptKind::Empty;
    }
    if hi.saturating_sub(lo) == 1_usize && matches!(bytes.get(lo), Some(b'@' | b'*')) {
        return SubscriptKind::Wildcard;
    }

    let mut scan = lo;
    let mut last_was_atom = Flag::Lowered;
    let mut saw_space = Flag::Lowered;
    while scan < hi {
        let byte = bytes.get(scan).copied().unwrap_or(0_u8);
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' => {
                if last_was_atom == Flag::Raised {
                    saw_space = Flag::Raised;
                }
                scan = scan.saturating_add(1_usize);
            }
            b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>' | b'=' | b'!' | b'~' | b'&' | b'|'
            | b'^' | b'?' | b':' | b',' => {
                last_was_atom = Flag::Lowered;
                saw_space = Flag::Lowered;
                scan = scan.saturating_add(1_usize);
            }
            b'(' => {
                if last_was_atom == Flag::Raised {
                    return SubscriptKind::KeyWord;
                }
                last_was_atom = Flag::Lowered;
                saw_space = Flag::Lowered;
                scan = scan.saturating_add(1_usize);
            }
            b')' => {
                last_was_atom = Flag::Raised;
                saw_space = Flag::Lowered;
                scan = scan.saturating_add(1_usize);
            }
            b'[' => {
                if last_was_atom == Flag::Lowered || saw_space == Flag::Raised {
                    return SubscriptKind::KeyWord;
                }
                let OptionalIdx::At(close) = find_subscript_close(bytes, scan) else {
                    return SubscriptKind::KeyWord;
                };
                let close_u = schemas::u32_to_usize(close);
                if close_u >= hi {
                    return SubscriptKind::KeyWord;
                }
                scan = close_u.saturating_add(1_usize);
                last_was_atom = Flag::Raised;
                saw_space = Flag::Lowered;
            }
            _ => {
                if last_was_atom == Flag::Raised {
                    return SubscriptKind::KeyWord;
                }
                let OptionalIdx::At(next) = skip_subscript_arith_atom(bytes, scan, hi, byte) else {
                    return SubscriptKind::KeyWord;
                };
                scan = schemas::u32_to_usize(next);
                last_was_atom = Flag::Raised;
                saw_space = Flag::Lowered;
            }
        }
    }
    SubscriptKind::Arith
}

/// Push the appropriate subscript index parsing frame for the `[...]` starting immediately after `[`.
///
/// Returns `Flag::Raised` when an index expression frame was pushed onto `parser.frames` (so the
/// closing frame must pop its value), or `Flag::Lowered` for an empty `[]` subscript.
pub(super) fn push_subscript_index(
    parser: &mut BashParser<'_, '_>,
    lbracket_pos: usize,
) -> Result<Flag, ParseFailure> {
    let OptionalIdx::At(close) = find_subscript_close(parser.bytes, lbracket_pos) else {
        return Err(parser.syntax_err_here());
    };
    let idx_end = schemas::u32_to_usize(close);
    match classify_subscript_expr(parser.bytes, parser.pos, idx_end) {
        SubscriptKind::Empty => Ok(Flag::Lowered),
        SubscriptKind::Wildcard => {
            parser.skip_hspace();
            let ws = parser.pos_u32();
            parser.pos = parser.pos.saturating_add(1_usize);
            let we = parser.pos_u32();
            let word = parser.alloc_node(Node::Word, ws, we)?;
            parser.values.push(word);
            Ok(Flag::Raised)
        }
        SubscriptKind::Arith => {
            parser.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::RBracket,
                min_prec: 1_u8,
            }));
            Ok(Flag::Raised)
        }
        SubscriptKind::KeyWord => {
            parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                context: WordContext::SubscriptKey,
            }));
            Ok(Flag::Raised)
        }
    }
}

/// Test whether `parser` starts a Bash variable assignment (`name=`, `name+=`, or `name[idx]=`/`+=`).
pub(super) fn is_var_assignment_start(parser: &BashParser<'_, '_>) -> Flag {
    if is_ident_start(parser.peek()) == Flag::Lowered {
        return Flag::Lowered;
    }
    let mut scan = parser.pos.saturating_add(1_usize);
    while scan < parser.bytes.len()
        && is_ident_cont(parser.bytes.get(scan).copied().unwrap_or(0_u8)) == Flag::Raised
    {
        scan = scan.saturating_add(1_usize);
    }
    match parser.bytes.get(scan).copied().unwrap_or(0_u8) {
        b'=' => Flag::Raised,
        b'+' if parser.bytes.get(scan.saturating_add(1_usize)) == Some(&b'=') => Flag::Raised,
        b'[' => {
            let OptionalIdx::At(close) = find_subscript_close(parser.bytes, scan) else {
                return Flag::Lowered;
            };
            let after_pos = schemas::u32_to_usize(close).saturating_add(1_usize);
            let after = parser.bytes.get(after_pos).copied().unwrap_or(0_u8);
            if after == b'='
                || (after == b'+'
                    && parser.bytes.get(after_pos.saturating_add(1_usize)) == Some(&b'='))
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        _ => Flag::Lowered,
    }
}

/// Allocated LHS variable and assignment draft node pair before scheduling subscript/RHS frames.
#[derive(Clone, Copy)]
pub(super) struct AllocatedAssign {
    /// Draft index of `Node::VariableAssignment`.
    pub(super) assign_node: u32,
    /// Draft index of the LHS `Node::VariableName`.
    pub(super) var_node: u32,
    /// Byte start of the variable name.
    pub(super) start: u32,
}

/// Scan the LHS identifier and allocate `VariableAssignment` attached to `parent_cmd`.
pub(super) fn alloc_var_assignment_into(
    parser: &mut BashParser<'_, '_>,
    parent_cmd: u32,
) -> Result<AllocatedAssign, ParseFailure> {
    let start = parser.pos_u32();
    let mut end_ident = parser.pos.saturating_add(1_usize);
    while end_ident < parser.bytes.len()
        && is_ident_cont(parser.bytes.get(end_ident).copied().unwrap_or(0_u8)) == Flag::Raised
    {
        end_ident = end_ident.saturating_add(1_usize);
    }
    parser.pos = end_ident;
    let ident_end = parser.pos_u32();
    let var_node = parser.alloc_node(Node::VariableName, start, ident_end)?;
    let assign_node = parser.alloc_node(Node::VariableAssignment, start, ident_end)?;
    parser.append_child(parent_cmd, assign_node, Field::None)?;
    Ok(AllocatedAssign {
        assign_node,
        var_node,
        start,
    })
}

/// Schedule subscript (if `[` follows), `=`/`+=`, and RHS continuation frames on top of the stack.
pub(super) fn schedule_var_assignment_tail(
    parser: &mut BashParser<'_, '_>,
    alloc: AllocatedAssign,
) -> Result<(), ParseFailure> {
    if parser.peek() == b'[' {
        let lb_pos = parser.pos;
        let lb_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let lb_e = parser.pos_u32();
        parser.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
        let sub_node = parser.alloc_node(Node::Subscript, alloc.start, lb_e)?;
        parser.append_child(sub_node, alloc.var_node, Field::Name)?;
        parser.append_child(alloc.assign_node, sub_node, Field::Name)?;
        let OptionalIdx::At(close) = find_subscript_close(parser.bytes, lb_pos) else {
            return Err(parser.syntax_err_here());
        };
        let idx_end = schemas::u32_to_usize(close);
        let has_index = match classify_subscript_expr(parser.bytes, parser.pos, idx_end) {
            SubscriptKind::Empty => Flag::Lowered,
            SubscriptKind::Wildcard | SubscriptKind::Arith | SubscriptKind::KeyWord => Flag::Raised,
        };
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::FinishAssignSubscript {
                assign_node: alloc.assign_node,
                sub_node,
                has_index,
            }));
        let pushed = push_subscript_index(parser, lb_pos)?;
        debug_assert_eq!(
            pushed, has_index,
            "subscript index classification must match"
        );
        return Ok(());
    }
    parser.append_child(alloc.assign_node, alloc.var_node, Field::Name)?;
    finish_assign_op_and_rhs(parser, alloc.assign_node)
}

/// Complete an assignment LHS subscript `]`, consume `=`/`+=`, and schedule the RHS.
pub(super) fn step_finish_assign_subscript(
    parser: &mut BashParser<'_, '_>,
    assign_node: u32,
    sub_node: u32,
    has_index: Flag,
) -> Result<(), ParseFailure> {
    if has_index == Flag::Raised {
        let idx = parser.pop_value()?;
        parser.append_child(sub_node, idx, Field::Index)?;
    }
    parser.skip_hspace();
    if parser.peek() != b']' {
        return Err(parser.syntax_err_here());
    }
    let rb_s = parser.pos_u32();
    parser.pos = parser.pos.saturating_add(1_usize);
    let rb_e = parser.pos_u32();
    parser.emit_tok(Token::RBracket, Field::None, rb_s, rb_e);
    parser.set_end(sub_node, rb_e)?;
    parser.set_end(assign_node, rb_e)?;
    finish_assign_op_and_rhs(parser, assign_node)
}

/// Consume `=` or `+=` on `assign_node` and schedule its optional RHS word or array literal.
fn finish_assign_op_and_rhs(
    parser: &mut BashParser<'_, '_>,
    assign_node: u32,
) -> Result<(), ParseFailure> {
    let op_start = parser.pos_u32();
    let op_tok = if parser.starts_with(b"+=") == Flag::Raised {
        parser.pos = parser.pos.saturating_add(2_usize);
        Token::PlusEq
    } else if parser.peek() == b'=' {
        parser.pos = parser.pos.saturating_add(1_usize);
        Token::Eq
    } else {
        return Err(parser.syntax_err_here());
    };
    let op_end = parser.pos_u32();
    parser.emit_tok(op_tok, Field::None, op_start, op_end);
    parser.set_op(
        assign_node,
        OpToken::Tok {
            kind: op_tok,
            field: Field::None,
            start: op_start,
            end: op_end,
        },
    )?;
    parser.set_end(assign_node, op_end)?;
    continue_var_assignment_rhs(parser, assign_node)
}

/// Parse optional RHS of a `VariableAssignment` (`(array)`, word, or empty value).
pub(super) fn continue_var_assignment_rhs(
    parser: &mut BashParser<'_, '_>,
    assign_node: u32,
) -> Result<(), ParseFailure> {
    if parser.at_eof() == Flag::Raised {
        return Ok(());
    }
    let byte = parser.peek();
    if matches!(
        byte,
        b' ' | b'\t' | b'\n' | b'\r' | b';' | b'&' | b'|' | b')' | b'<' | b'>' | b'#'
    ) {
        return Ok(());
    }
    if byte == b'(' {
        let lp_s = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let lp_e = parser.pos_u32();
        parser.emit_tok(Token::LParen, Field::None, lp_s, lp_e);
        let arr = parser.alloc_node(Node::Array, lp_s, lp_e)?;
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::FinishAssign { assign_node }));
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node: arr }));
        return Ok(());
    }
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::FinishAssign { assign_node }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::AssignRhs,
    }));
    Ok(())
}

/// Step an `Array` literal `( elem1 elem2 ... )` iteratively.
pub(super) fn step_array_loop(
    parser: &mut BashParser<'_, '_>,
    arr_node: u32,
) -> Result<(), ParseFailure> {
    if parser.skip_ws_and_newlines_or_pause() == Flag::Raised {
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        return Ok(());
    }
    if parser.peek() == b')' {
        let start = parser.pos_u32();
        parser.pos = parser.pos.saturating_add(1_usize);
        let end = parser.pos_u32();
        parser.emit_tok(Token::RParen, Field::None, start, end);
        parser.set_end(arr_node, end)?;
        parser.values.push(arr_node);
        return Ok(());
    }
    if parser.at_eof() == Flag::Raised {
        return Err(parser.syntax_err_here());
    }
    if parser.peek() == b'[' {
        return step_array_keyed_elem(parser, arr_node);
    }
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ArrayAfterElem { arr_node }));
    parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
        context: WordContext::ArrayElem,
    }));
    Ok(())
}

/// Scan an associative/indexed `[key]=val` array literal element with quote-aware brackets.
fn step_array_keyed_elem(
    parser: &mut BashParser<'_, '_>,
    arr_node: u32,
) -> Result<(), ParseFailure> {
    let lb_pos = parser.pos;
    let elem_s = parser.pos_u32();
    let OptionalIdx::At(close) = find_subscript_close(parser.bytes, lb_pos) else {
        return Err(parser.syntax_err_here());
    };
    let close_u = schemas::u32_to_usize(close);
    parser.pos = close_u.saturating_add(1_usize);
    if parser.peek() == b'=' || parser.starts_with(b"+=") == Flag::Raised {
        let op_len = if parser.peek() == b'+' {
            2_usize
        } else {
            1_usize
        };
        parser.pos = parser.pos.saturating_add(op_len);
        parser
            .frames
            .push(ParseFrame::Cmd(CmdFrame::ArrayAfterElem { arr_node }));
        if matches!(parser.peek(), b' ' | b'\t' | b'\n' | b')') {
            let word = parser.alloc_node(Node::Word, elem_s, parser.pos_u32())?;
            parser.values.push(word);
            return Ok(());
        }
        parser.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::ArrayElem,
        }));
        return Ok(());
    }
    let word = parser.alloc_node(Node::Word, elem_s, parser.pos_u32())?;
    parser.append_child(arr_node, word, Field::None)?;
    parser.set_end(arr_node, parser.pos_u32())?;
    parser
        .frames
        .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
    Ok(())
}

/// Whether `parser` sits on a bare identifier word.
pub(super) enum IdentWord {
    /// Not a plain identifier word.
    NotPlain,
    /// Ends at byte offset `usize`.
    Plain(usize),
}

/// Peek whether the next token is a plain `[A-Za-z_][A-Za-z0-9_]*` followed by whitespace/delimiter.
pub(super) fn peek_bare_ident_word(parser: &BashParser<'_, '_>, kind: SimpleCmdKind) -> IdentWord {
    if is_ident_start(parser.peek()) == Flag::Lowered {
        return IdentWord::NotPlain;
    }
    let mut scan = parser.pos.saturating_add(1_usize);
    while scan < parser.bytes.len()
        && is_ident_cont(parser.bytes.get(scan).copied().unwrap_or(0_u8)) == Flag::Raised
    {
        scan = scan.saturating_add(1_usize);
    }
    let next = parser.bytes.get(scan).copied().unwrap_or(0_u8);
    if next == 0_u8
        || is_kw_boundary(next) == Flag::Raised
        || (kind == SimpleCmdKind::Unset && next == b'[')
    {
        IdentWord::Plain(scan)
    } else {
        IdentWord::NotPlain
    }
}
