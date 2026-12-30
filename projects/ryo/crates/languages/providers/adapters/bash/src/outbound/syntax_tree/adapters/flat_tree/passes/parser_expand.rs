//! Iterative parsing of `${ ... }` parameter expansions and `$(( ... ))` / `$[ ... ]` arithmetic expansions.

use super::super::constants::{
    TOK_DOUBLE_RPAREN, TOK_DOUBLE_SLASH, TOK_SLASH_HASH, TOK_SLASH_PERCENT,
};
use super::super::schemas;
use super::super::types::{
    BashAsciiByte, BashBytePos, ByteLen, NodeIdx, OpToken, ParseFailure, PrecLevel, SourcePos,
};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithExpStyle, ArithFrame, ArithStop, CmdFrame, ExpandPhase, ParseFrame, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

/// Active quote state for single-loop `${...}` pattern scanning.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PatScanMode {
    /// Unquoted pattern text.
    Normal,
    /// Inside single quotes `'...'`.
    Single,
    /// Inside double quotes `"..."`.
    Double,
}

impl BashParser<'_, '_> {
    /// Start `${ ... }` `Node::Expansion`, scanning optional prefix (`#`/`!`) and variable/subscript target.
    pub(super) fn start_param_expansion(&mut self) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let open_e = self.pos_byte();
        self.emit_tok(Token::DollarLBrace, Field::None, start, open_e);
        let exp_node = self.alloc_node(Node::Expansion, start, open_e)?;
        if self.peek().0 == b'#' && self.peek_at(ByteLen(1_usize)).0 != b'}' {
            let hs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Hash, Field::None, hs, self.pos_byte());
        } else if self.peek().0 == b'!' && self.peek_at(ByteLen(1_usize)).0 != b'}' {
            let bs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Bang, Field::None, bs, self.pos_byte());
        } else {
            // No prefix operator.
        }
        if parser_core::is_ident_start(self.peek()) == Flag::Raised {
            return self.scan_expansion_ident_target(exp_node);
        }
        if parser_core::is_special_var(self.peek()) == Flag::Raised {
            let vs = self.pos_byte();
            if self.peek().0.is_ascii_digit() {
                while self.pos.0 < self.bytes.0.len() && self.peek().0.is_ascii_digit() {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
            } else {
                self.pos.0 = self.pos.0.saturating_add(1_usize);
            }
            let ve = self.pos_byte();
            let svar = self.alloc_node(Node::SpecialVariableName, vs, ve)?;
            self.append_child(exp_node, svar, Field::None)?;
        }
        self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: ExpandPhase::AfterTarget,
        }));
        Ok(())
    }

    /// Scan an identifier or quote-aware `arr[idx]` target inside `${...}`.
    fn scan_expansion_ident_target(&mut self, exp_node: NodeIdx) -> Result<(), ParseFailure> {
        let vs = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        while self.pos.0 < self.bytes.0.len()
            && parser_core::is_ident_cont(self.peek()) == Flag::Raised
        {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let ve = self.pos_byte();
        let var = self.alloc_node(Node::VariableName, vs, ve)?;
        if self.peek().0 == b'[' {
            let lb_pos = self.pos;
            let lb_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let lb_e = self.pos_byte();
            self.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
            let sub = self.alloc_node(Node::Subscript, vs, lb_e)?;
            self.append_child(sub, var, Field::Name)?;
            self.append_child(exp_node, sub, Field::None)?;
            self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                exp_node,
                phase: ExpandPhase::AfterTarget,
            }));
            let frame_base = self.frames.len();
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::FinishSubscript { sub_node: sub }));
            if self.push_subscript_index(lb_pos)? == Flag::Lowered {
                self.frames.truncate(frame_base);
                self.skip_hspace();
                if self.peek().0 != b']' {
                    return Err(self.syntax_err_here());
                }
                let rb_s = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let rb_e = self.pos_byte();
                self.emit_tok(Token::RBracket, Field::None, rb_s, rb_e);
                self.set_end(sub, rb_e)?;
            }
            return Ok(());
        }
        self.append_child(exp_node, var, Field::None)?;
        self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: ExpandPhase::AfterTarget,
        }));
        Ok(())
    }

    /// Step `${ ... }` after target, operator, slash-pattern, or slice offset/length.
    pub(super) fn step_expand_loop(
        &mut self,
        exp_node: NodeIdx,
        phase: ExpandPhase,
    ) -> Result<(), ParseFailure> {
        match phase {
            ExpandPhase::AfterTarget => {
                if let Some(sub) = self.values.last().copied()
                    && self.draft_node(sub)?.kind == Node::Subscript
                    && self.draft_node(exp_node)?.last_child == sub
                {
                    let popped = self.pop_value()?;
                    let s_end = self.node_end(popped)?;
                    self.set_end(exp_node, s_end)?;
                }
                self.dispatch_expand_operator(exp_node)
            }
            ExpandPhase::AfterSlashPat => {
                if let Some(pat) = self.values.pop() {
                    self.append_child(exp_node, pat, Field::None)?;
                }
                if self.peek().0 == b'/' {
                    let ss = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::Slash, Field::Operator, ss, self.pos_byte());
                    if self.peek().0 == b'}' {
                        return self.close_expansion(exp_node);
                    }
                    self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                        exp_node,
                        phase: ExpandPhase::ExpectClose,
                    }));
                    self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                        context: WordContext::ExpansionRep,
                    }));
                    return Ok(());
                }
                self.close_expansion(exp_node)
            }
            ExpandPhase::AfterSliceOff => {
                if let Some(off) = self.values.pop() {
                    self.append_child(exp_node, off, Field::None)?;
                }
                self.skip_hspace();
                if self.peek().0 == b':' {
                    let cs = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::Colon, Field::Operator, cs, self.pos_byte());
                    self.skip_hspace();
                    self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                        exp_node,
                        phase: ExpandPhase::AfterSliceLen,
                    }));
                    if self.peek().0 != b'}' {
                        self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                            stop: ArithStop::ExpansionColonOrBrace,
                            min_prec: PrecLevel(1_u8),
                        }));
                    }
                    return Ok(());
                }
                self.close_expansion(exp_node)
            }
            ExpandPhase::AfterSliceLen | ExpandPhase::ExpectClose => {
                if let Some(val) = self.values.pop() {
                    self.append_child(exp_node, val, Field::None)?;
                }
                self.close_expansion(exp_node)
            }
        }
    }

    /// Dispatch the optional parameter expansion operator following the target variable/subscript.
    pub(super) fn dispatch_expand_operator(
        &mut self,
        exp_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        let ch = self.peek().0;
        if ch == b'}' {
            return self.close_expansion(exp_node);
        }
        let op_s = self.pos_byte();
        let next = self.peek_at(ByteLen(1_usize)).0;
        if (ch == b':' && matches!(next, b'-' | b'=' | b'?' | b'+'))
            || matches!(ch, b'-' | b'=' | b'?' | b'+')
        {
            return self.step_expand_default_op(exp_node, op_s, BashAsciiByte(ch));
        }
        if matches!(ch, b'#' | b'%' | b'^' | b',') {
            return self.step_expand_pattern_op(exp_node, op_s);
        }
        if ch == b'/' {
            return self.step_expand_slash_op(exp_node, op_s);
        }
        if ch == b':' {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let op_e = self.pos_byte();
            self.emit_tok(Token::Colon, Field::Operator, op_s, op_e);
            self.set_op(
                exp_node,
                OpToken::Tok {
                    kind: Token::Colon,
                    field: Field::Operator,
                    start: op_s,
                    end: op_e,
                },
            )?;
            self.skip_hspace();
            self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                exp_node,
                phase: ExpandPhase::AfterSliceOff,
            }));
            if !matches!(self.peek().0, b':' | b'}') {
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop: ArithStop::ExpansionColonOrBrace,
                    min_prec: PrecLevel(1_u8),
                }));
            }
            return Ok(());
        }
        if ch == b'@' {
            return self.step_expand_transform_op(exp_node, op_s);
        }
        if ch == b'*' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Star, Field::Operator, start, self.pos_byte());
            return self.close_expansion(exp_node);
        }
        Err(self.syntax_err_here())
    }

    /// Handle `:-`, `:=`, `:?`, `:+`, `-`, `=`, `?`, `+` inside `${...}`.
    fn step_expand_default_op(
        &mut self,
        exp_node: NodeIdx,
        op_s: BashBytePos,
        ch: BashAsciiByte,
    ) -> Result<(), ParseFailure> {
        let op_len = if ch.0 == b':' { 2_usize } else { 1_usize };
        let op_tok = if op_len == 2_usize {
            Token::ExpOp
        } else {
            match ch.0 {
                b'-' => Token::Minus,
                b'=' => Token::Eq,
                b'?' => Token::Question,
                b'+' => Token::Plus,
                _ => Token::ExpOp,
            }
        };
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_e = self.pos_byte();
        self.emit_tok(op_tok, Field::Operator, op_s, op_e);
        self.set_op(
            exp_node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        if self.peek().0 == b'}' {
            return self.close_expansion(exp_node);
        }
        self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: ExpandPhase::ExpectClose,
        }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::ExpansionVal,
        }));
        Ok(())
    }

    /// Handle `#`, `##`, `%`, `%%`, `^`, `^^`, `,`, `,,` inside `${...}`.
    fn step_expand_pattern_op(
        &mut self,
        exp_node: NodeIdx,
        op_s: BashBytePos,
    ) -> Result<(), ParseFailure> {
        let ch = self.peek().0;
        let doubled = self.peek_at(ByteLen(1_usize)).0 == ch;
        let op_len = if doubled { 2_usize } else { 1_usize };
        if matches!(ch, b'^' | b',') && self.version == BashVersion::Bash3 {
            let err_e = schemas::to_byte_pos(self.pos.0.saturating_add(op_len));
            return Err(Self::syntax_err_span(op_s, err_e));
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
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_e = self.pos_byte();
        self.emit_tok(op_tok, Field::Operator, op_s, op_e);
        self.set_op(
            exp_node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        self.scan_expansion_regex_until(exp_node, BashAsciiByte(b'}'), ExpandPhase::ExpectClose)
    }

    /// Handle `/`, `//`, `/#`, `/%` pattern substitution operator inside `${...}`.
    fn step_expand_slash_op(
        &mut self,
        exp_node: NodeIdx,
        op_s: BashBytePos,
    ) -> Result<(), ParseFailure> {
        let (op_tok, op_len) = if self.starts_with(TOK_DOUBLE_SLASH) == Flag::Raised {
            (Token::DoubleSlash, 2_usize)
        } else if self.starts_with(TOK_SLASH_HASH) == Flag::Raised
            || self.starts_with(TOK_SLASH_PERCENT) == Flag::Raised
        {
            (Token::ExpOp, 2_usize)
        } else {
            (Token::Slash, 1_usize)
        };
        self.pos.0 = self.pos.0.saturating_add(op_len);
        let op_e = self.pos_byte();
        self.emit_tok(op_tok, Field::Operator, op_s, op_e);
        self.set_op(
            exp_node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::Operator,
                start: op_s,
                end: op_e,
            },
        )?;
        self.scan_expansion_regex_until(exp_node, BashAsciiByte(b'/'), ExpandPhase::AfterSlashPat)
    }

    /// Handle `${var@Q|E|P|A|a|U|u|L|K|k}` parameter transformation operator with Bash version checks.
    fn step_expand_transform_op(
        &mut self,
        exp_node: NodeIdx,
        op_s: BashBytePos,
    ) -> Result<(), ParseFailure> {
        let next = self.peek_at(ByteLen(1_usize)).0;
        if next == b'}' {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::At, Field::Operator, op_s, self.pos_byte());
            return self.close_expansion(exp_node);
        }
        if self.version == BashVersion::Bash3 {
            let err_e =
                schemas::to_byte_pos(self.pos.0.saturating_add(2_usize).min(self.bytes.0.len()));
            return Err(Self::syntax_err_span(op_s, err_e));
        }
        let valid_for_version = match next {
            b'Q' | b'E' | b'P' | b'A' | b'a' => Flag::Raised,
            b'U' | b'u' | b'L' | b'K' | b'k' if self.version == BashVersion::Bash5 => Flag::Raised,
            _ => Flag::Lowered,
        };
        if valid_for_version == Flag::Lowered {
            let err_e =
                schemas::to_byte_pos(self.pos.0.saturating_add(2_usize).min(self.bytes.0.len()));
            return Err(Self::syntax_err_span(op_s, err_e));
        }
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let at_e = self.pos_byte();
        self.emit_tok(Token::At, Field::Operator, op_s, at_e);
        let cs = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        self.emit_tok(Token::PunctLex, Field::Operator, cs, self.pos_byte());
        self.close_expansion(exp_node)
    }

    /// Scan the pattern inside `${var#pat}`, `${var%pat}`, or `${var/pat/rep}` using a single flat loop.
    fn scan_expansion_regex_until(
        &mut self,
        exp_node: NodeIdx,
        stop_byte: BashAsciiByte,
        next_phase: ExpandPhase,
    ) -> Result<(), ParseFailure> {
        let first = self.peek().0;
        if first == b'}' || first == stop_byte.0 {
            self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                exp_node,
                phase: next_phase,
            }));
            return Ok(());
        }
        if first == b'"' || first == b'\'' {
            let mut scan = self.pos.0.saturating_add(1_usize);
            let mut only_quoted = Flag::Lowered;
            while scan < self.bytes.0.len() {
                let byte = self.byte_at(SourcePos(scan)).0;
                if first == b'"' && byte == b'\\' {
                    scan = scan.saturating_add(2_usize);
                    continue;
                }
                if byte == first {
                    let after = self.byte_at(SourcePos(scan.saturating_add(1_usize))).0;
                    if after == b'}' || after == stop_byte.0 {
                        only_quoted = Flag::Raised;
                    }
                    break;
                }
                scan = scan.saturating_add(1_usize);
            }
            if only_quoted == Flag::Raised {
                if first == b'"' {
                    self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                        exp_node,
                        phase: next_phase,
                    }));
                    return self.start_double_string();
                }
                let raw_str = self.scan_raw_string()?;
                self.append_child(exp_node, raw_str, Field::None)?;
                self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
                    exp_node,
                    phase: next_phase,
                }));
                return Ok(());
            }
        }
        let start = self.pos_byte();
        let mut brace_depth = 0_usize;
        let mut paren_depth = 0_usize;
        let mut mode = PatScanMode::Normal;
        while self.pos.0 < self.bytes.0.len() {
            let byte = self.peek().0;
            match mode {
                PatScanMode::Single => {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    if byte == b'\'' {
                        mode = PatScanMode::Normal;
                    }
                }
                PatScanMode::Double => {
                    if byte == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    } else {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        if byte == b'"' {
                            mode = PatScanMode::Normal;
                        }
                    }
                }
                PatScanMode::Normal => {
                    if byte == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    } else if byte == b'\'' {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = PatScanMode::Single;
                    } else if byte == b'"' {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        mode = PatScanMode::Double;
                    } else if byte == b'{' {
                        brace_depth = brace_depth.saturating_add(1_usize);
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else if byte == b'}' {
                        if brace_depth == 0_usize && paren_depth == 0_usize {
                            break;
                        }
                        brace_depth = brace_depth.saturating_sub(1_usize);
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else if byte == b'(' {
                        paren_depth = paren_depth.saturating_add(1_usize);
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else if byte == b')' && paren_depth > 0_usize {
                        paren_depth = paren_depth.saturating_sub(1_usize);
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else if brace_depth == 0_usize
                        && paren_depth == 0_usize
                        && byte == stop_byte.0
                    {
                        break;
                    } else {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    }
                }
            }
        }
        let end = self.pos_byte();
        if end > start {
            let reg = self.alloc_node(Node::Regex, start, end)?;
            self.append_child(exp_node, reg, Field::None)?;
        }
        self.frames.push(ParseFrame::Word(WordFrame::ExpandLoop {
            exp_node,
            phase: next_phase,
        }));
        Ok(())
    }

    /// Close `${ ... }` with `}` and push `exp_node` onto `self.values`.
    fn close_expansion(&mut self, exp_node: NodeIdx) -> Result<(), ParseFailure> {
        if self.peek().0 != b'}' {
            return Err(self.syntax_err_here());
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::RBrace, Field::None, start, end);
        self.set_end(exp_node, end)?;
        self.values.push(exp_node);
        Ok(())
    }

    /// Step `$(( expr, ... ))` or `$[ expr ]` arithmetic expansion.
    pub(super) fn step_arith_exp_loop(
        &mut self,
        exp_node: NodeIdx,
        style: ArithExpStyle,
    ) -> Result<(), ParseFailure> {
        if let Some(expr) = self.values.pop() {
            let e_end = self.node_end(expr)?;
            self.append_child(exp_node, expr, Field::None)?;
            self.set_end(exp_node, e_end)?;
        }
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames.push(ParseFrame::Word(WordFrame::ArithExpLoop {
                exp_node,
                style,
            }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if style == ArithExpStyle::LegacyBracket {
            if self.peek().0 != b']' {
                return Err(self.syntax_err_here());
            }
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::RBracket, Field::None, start, end);
            self.set_end(exp_node, end)?;
            self.values.push(exp_node);
            return Ok(());
        }
        if self.peek().0 == b',' {
            let cs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Comma, Field::None, cs, self.pos_byte());
            self.frames.push(ParseFrame::Word(WordFrame::ArithExpLoop {
                exp_node,
                style,
            }));
            self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                stop: ArithStop::DoubleRParen,
                min_prec: PrecLevel(1_u8),
            }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            return Ok(());
        }
        if self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::DoubleRParen, Field::None, start, end);
        self.set_end(exp_node, end)?;
        self.values.push(exp_node);
        Ok(())
    }
}
