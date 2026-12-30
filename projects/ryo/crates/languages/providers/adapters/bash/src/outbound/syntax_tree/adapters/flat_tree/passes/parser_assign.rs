//! Iterative parsing of Bash variable assignments, array literals, and subscript frame dispatch.

use super::super::constants::TOK_PLUS_EQ;
use super::super::schemas;
use super::super::types::{
    BashBytePos, NodeIdx, OpToken, OptionalIdx, ParseFailure, PrecLevel, SourcePos,
};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithFrame, ArithStop, AssignSubscriptIndex, CmdFrame, ParseFrame, SimpleCmdKind, WordContext,
    WordFrame,
};
use super::parser_subscript::SubscriptKind;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Allocated LHS variable and assignment draft node pair before scheduling subscript/RHS frames.
#[derive(Clone, Copy)]
pub(super) struct AllocatedAssign {
    /// Draft index of `Node::VariableAssignment`.
    pub(super) assign_node: NodeIdx,
    /// Draft index of the LHS `Node::VariableName`.
    pub(super) var_node: NodeIdx,
    /// Byte start of the variable name.
    pub(super) start: BashBytePos,
}

/// Whether `parser` sits on a bare identifier word.
pub(super) enum IdentWord {
    /// Not a plain identifier word.
    NotPlain,
    /// Ends at byte offset `SourcePos`.
    Plain(SourcePos),
}

impl BashParser<'_, '_> {
    /// Push the appropriate subscript index parsing frame for `[...]` starting immediately after `[`.
    pub(super) fn push_subscript_index(
        &mut self,
        lbracket_pos: SourcePos,
    ) -> Result<Flag, ParseFailure> {
        let OptionalIdx::At(close) = self.find_subscript_close(lbracket_pos) else {
            return Err(self.syntax_err_here());
        };
        let idx_end = SourcePos(schemas::u32_to_usize(close.0));
        match self.classify_subscript_expr(self.pos, idx_end) {
            SubscriptKind::Empty => Ok(Flag::Lowered),
            SubscriptKind::Wildcard => {
                self.skip_hspace();
                let ws = self.pos_byte();
                self.pos.0 = self.pos.0.saturating_add(1_usize);
                let we = self.pos_byte();
                let word = self.alloc_node(Node::Word, ws, we)?;
                self.values.push(word);
                Ok(Flag::Raised)
            }
            SubscriptKind::Arith => {
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop: ArithStop::RBracket,
                    min_prec: PrecLevel(1_u8),
                }));
                Ok(Flag::Raised)
            }
            SubscriptKind::KeyWord => {
                self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                    context: WordContext::SubscriptKey,
                }));
                Ok(Flag::Raised)
            }
        }
    }

    /// Test whether `self` starts a Bash variable assignment (`name=`, `name+=`, or `name[idx]=`/`+=`).
    pub(super) fn is_var_assignment_start(&self) -> Flag {
        if parser_core::is_ident_start(self.peek()) == Flag::Lowered {
            return Flag::Lowered;
        }
        let mut scan = self.pos.0.saturating_add(1_usize);
        while scan < self.bytes.0.len()
            && parser_core::is_ident_cont(self.byte_at(SourcePos(scan))) == Flag::Raised
        {
            scan = scan.saturating_add(1_usize);
        }
        match self.byte_at(SourcePos(scan)).0 {
            b'=' => Flag::Raised,
            b'+' if self.bytes.0.get(scan.saturating_add(1_usize)) == Some(&b'=') => Flag::Raised,
            b'[' => {
                let OptionalIdx::At(close) = self.find_subscript_close(SourcePos(scan)) else {
                    return Flag::Lowered;
                };
                let after_pos = schemas::u32_to_usize(close.0).saturating_add(1_usize);
                let after = self.byte_at(SourcePos(after_pos)).0;
                if after == b'='
                    || (after == b'+'
                        && self.bytes.0.get(after_pos.saturating_add(1_usize)) == Some(&b'='))
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            _ => Flag::Lowered,
        }
    }

    /// Scan the LHS identifier and allocate `VariableAssignment` attached to `parent_cmd`.
    pub(super) fn alloc_var_assignment_into(
        &mut self,
        parent_cmd: NodeIdx,
    ) -> Result<AllocatedAssign, ParseFailure> {
        let start = self.pos_byte();
        let mut end_ident = self.pos.0.saturating_add(1_usize);
        while end_ident < self.bytes.0.len()
            && parser_core::is_ident_cont(self.byte_at(SourcePos(end_ident))) == Flag::Raised
        {
            end_ident = end_ident.saturating_add(1_usize);
        }
        self.pos.0 = end_ident;
        let ident_end = self.pos_byte();
        let var_node = self.alloc_node(Node::VariableName, start, ident_end)?;
        let assign_node = self.alloc_node(Node::VariableAssignment, start, ident_end)?;
        self.append_child(parent_cmd, assign_node, Field::None)?;
        Ok(AllocatedAssign {
            assign_node,
            var_node,
            start,
        })
    }

    /// Schedule subscript (if `[` follows), `=`/`+=`, and RHS continuation frames on top of the stack.
    pub(super) fn schedule_var_assignment_tail(
        &mut self,
        alloc: AllocatedAssign,
    ) -> Result<(), ParseFailure> {
        if self.peek().0 == b'[' {
            let lb_pos = self.pos;
            let lb_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let lb_e = self.pos_byte();
            self.emit_tok(Token::LBracket, Field::None, lb_s, lb_e);
            let sub_node = self.alloc_node(Node::Subscript, alloc.start, lb_e)?;
            self.append_child(sub_node, alloc.var_node, Field::Name)?;
            self.append_child(alloc.assign_node, sub_node, Field::Name)?;
            let OptionalIdx::At(close) = self.find_subscript_close(lb_pos) else {
                return Err(self.syntax_err_here());
            };
            let idx_end = SourcePos(schemas::u32_to_usize(close.0));
            let index_state = match self.classify_subscript_expr(self.pos, idx_end) {
                SubscriptKind::Empty => AssignSubscriptIndex::Empty,
                SubscriptKind::Wildcard | SubscriptKind::Arith | SubscriptKind::KeyWord => {
                    AssignSubscriptIndex::Present
                }
            };
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::FinishAssignSubscript {
                    assign_node: alloc.assign_node,
                    sub_node,
                    index_state,
                }));
            let pushed = self.push_subscript_index(lb_pos)?;
            debug_assert_eq!(
                pushed == Flag::Raised,
                index_state == AssignSubscriptIndex::Present,
                "subscript index classification must match"
            );
            return Ok(());
        }
        self.append_child(alloc.assign_node, alloc.var_node, Field::Name)?;
        self.finish_assign_op_and_rhs(alloc.assign_node)
    }

    /// Complete an assignment LHS subscript `]`, consume `=`/`+=`, and schedule the RHS.
    pub(super) fn step_finish_assign_subscript(
        &mut self,
        assign_node: NodeIdx,
        sub_node: NodeIdx,
        index_state: AssignSubscriptIndex,
    ) -> Result<(), ParseFailure> {
        if index_state == AssignSubscriptIndex::Present {
            let idx = self.pop_value()?;
            self.append_child(sub_node, idx, Field::Index)?;
        }
        self.skip_hspace();
        if self.peek().0 != b']' {
            return Err(self.syntax_err_here());
        }
        let rb_s = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let rb_e = self.pos_byte();
        self.emit_tok(Token::RBracket, Field::None, rb_s, rb_e);
        self.set_end(sub_node, rb_e)?;
        self.set_end(assign_node, rb_e)?;
        self.finish_assign_op_and_rhs(assign_node)
    }

    /// Consume `=` or `+=` on `assign_node` and schedule its optional RHS word or array literal.
    fn finish_assign_op_and_rhs(&mut self, assign_node: NodeIdx) -> Result<(), ParseFailure> {
        let op_start = self.pos_byte();
        let op_tok = if self.starts_with(TOK_PLUS_EQ) == Flag::Raised {
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            Token::PlusEq
        } else if self.peek().0 == b'=' {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            Token::Eq
        } else {
            return Err(self.syntax_err_here());
        };
        let op_end = self.pos_byte();
        self.emit_tok(op_tok, Field::None, op_start, op_end);
        self.set_op(
            assign_node,
            OpToken::Tok {
                kind: op_tok,
                field: Field::None,
                start: op_start,
                end: op_end,
            },
        )?;
        self.set_end(assign_node, op_end)?;
        self.continue_var_assignment_rhs(assign_node)
    }

    /// Parse optional RHS of a `VariableAssignment` (`(array)`, word, or empty value).
    pub(super) fn continue_var_assignment_rhs(
        &mut self,
        assign_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        if self.at_eof() == Flag::Raised {
            return Ok(());
        }
        let byte = self.peek().0;
        if matches!(
            byte,
            b' ' | b'\t' | b'\n' | b'\r' | b';' | b'&' | b'|' | b')' | b'<' | b'>' | b'#'
        ) {
            return Ok(());
        }
        if byte == b'(' {
            let lp_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let lp_e = self.pos_byte();
            self.emit_tok(Token::LParen, Field::None, lp_s, lp_e);
            let arr = self.alloc_node(Node::Array, lp_s, lp_e)?;
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::FinishAssign { assign_node }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node: arr }));
            return Ok(());
        }
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::FinishAssign { assign_node }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::AssignRhs,
        }));
        Ok(())
    }

    /// Step an `Array` literal `( elem1 elem2 ... )` iteratively.
    pub(super) fn step_array_loop(&mut self, arr_node: NodeIdx) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek().0 == b')' {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::RParen, Field::None, start, end);
            self.set_end(arr_node, end)?;
            self.values.push(arr_node);
            return Ok(());
        }
        if self.at_eof() == Flag::Raised {
            return Err(self.syntax_err_here());
        }
        if self.peek().0 == b'[' {
            return self.step_array_keyed_elem(arr_node);
        }
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ArrayAfterElem { arr_node }));
        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
            context: WordContext::ArrayElem,
        }));
        Ok(())
    }

    /// Scan an associative/indexed `[key]=val` array literal element with quote-aware brackets.
    fn step_array_keyed_elem(&mut self, arr_node: NodeIdx) -> Result<(), ParseFailure> {
        let lb_pos = self.pos;
        let elem_s = self.pos_byte();
        let OptionalIdx::At(close) = self.find_subscript_close(lb_pos) else {
            return Err(self.syntax_err_here());
        };
        let close_u = schemas::u32_to_usize(close.0);
        self.pos.0 = close_u.saturating_add(1_usize);
        if self.peek().0 == b'=' || self.starts_with(TOK_PLUS_EQ) == Flag::Raised {
            let op_len = if self.peek().0 == b'+' {
                2_usize
            } else {
                1_usize
            };
            self.pos.0 = self.pos.0.saturating_add(op_len);
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::ArrayAfterElem { arr_node }));
            if matches!(self.peek().0, b' ' | b'\t' | b'\n' | b')') {
                let word = self.alloc_node(Node::Word, elem_s, self.pos_byte())?;
                self.values.push(word);
                return Ok(());
            }
            self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                context: WordContext::ArrayElem,
            }));
            return Ok(());
        }
        let word = self.alloc_node(Node::Word, elem_s, self.pos_byte())?;
        self.append_child(arr_node, word, Field::None)?;
        self.set_end(arr_node, self.pos_byte())?;
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::ArrayLoop { arr_node }));
        Ok(())
    }

    /// Peek whether the next token is a plain `[A-Za-z_][A-Za-z0-9_]*` followed by whitespace/delimiter.
    pub(super) fn peek_bare_ident_word(&self, kind: SimpleCmdKind) -> IdentWord {
        if parser_core::is_ident_start(self.peek()) == Flag::Lowered {
            return IdentWord::NotPlain;
        }
        let mut scan = self.pos.0.saturating_add(1_usize);
        while scan < self.bytes.0.len()
            && parser_core::is_ident_cont(self.byte_at(SourcePos(scan))) == Flag::Raised
        {
            scan = scan.saturating_add(1_usize);
        }
        let next = self.byte_at(SourcePos(scan));
        if next.0 == 0_u8
            || parser_core::is_kw_boundary(next) == Flag::Raised
            || (kind == SimpleCmdKind::Unset && next.0 == b'[')
        {
            IdentWord::Plain(SourcePos(scan))
        } else {
            IdentWord::NotPlain
        }
    }
}
