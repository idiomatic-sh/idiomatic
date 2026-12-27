//! Module names, qualified identifiers, infix operators, literals, and quasiquotes on `HsParserState`.

use crate::arena::{checked_u32, draft_node_mut};
use crate::fields::HaskellField;
use crate::lex_tokens::HaskellLexKind;
use crate::state::HsParserState;
use crate::syntax::{HaskellFlag, HaskellNodeKind};
use ryo_parser::ParseError;

/// Crate-private iterative step methods for `HsStateAtomStep`.
pub(crate) trait HsStateAtomStep {
    /// Parse a module name chain `Foo.Bar.Baz` into `HaskellNodeKind::Module` containing `HaskellNodeKind::ModuleId` children.
    fn parse_module_name(&mut self, field: HaskellField) -> Result<u32, ParseError>;
    /// Parse a qualified identifier `M.N.id` into `HaskellNodeKind::Qualified` (with `HaskellField::Module` and `HaskellField::Id`),
    /// assuming `count_qual_prefix_at(self.pos) > 0` and the final token is NOT `do`/`mdo`.
    fn parse_qualified_ident(&mut self, field: HaskellField) -> Result<u32, ParseError>;
    /// Check whether `self.pos` starts an infix operator (`VarSym`, `ConSym`, backtick `` `id` ``,
    /// qualified operator `M.+`, or overloaded symbol `-`, `.`, `$`, `!`, `~`).
    fn is_infix_op_here(&self) -> HaskellFlag;
    /// Return the token index immediately AFTER the infix operator starting at `self.pos`, or `self.pos` if none.
    fn infix_op_end_idx(&self) -> usize;
    /// Parse an infix operator (`+`, `:`, `` `f` ``, `M.+`) into a draft node (`Operator`, `ConstructorOperator`, `InfixId`, or `Qualified`).
    fn parse_infix_op(&mut self, field: HaskellField) -> Result<u32, ParseError>;
    /// Parse a literal token (`IntLit`, `FloatLit`, `CharLit`, `StringLit`) wrapped in `HaskellNodeKind::Literal`.
    fn parse_literal(&mut self, field: HaskellField) -> Result<u32, ParseError>;
    /// Parse a scanned quasiquote `[quoter|body|]` into `HaskellNodeKind::Quasiquote` (`HaskellField::Quoter`, `HaskellField::Body`).
    fn parse_quasiquote(&mut self, field: HaskellField) -> Result<u32, ParseError>;
    /// Parse a declared identifier (`foo`, `(+)`, or `ConId` for kind sig).
    fn parse_decl_ident_or_op(&mut self, field: HaskellField) -> Result<u32, ParseError>;
}

impl HsStateAtomStep for HsParserState<'_> {
    fn parse_module_name(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let first = self.expect(HaskellLexKind::ConId)?;
        let mod_node = self.alloc(
            HaskellNodeKind::Module,
            field,
            first.start_u32(),
            first.end_u32(),
        )?;
        let seg0 = self.alloc(
            HaskellNodeKind::ModuleId,
            HaskellField::None,
            first.start_u32(),
            first.end_u32(),
        )?;
        self.attach(mod_node, seg0, HaskellField::None)?;
        while self.cur().kind == HaskellLexKind::Dot
            && self.cur().no_space_before() == HaskellFlag::Yes
            && self.peek(1_usize).kind == HaskellLexKind::ConId
            && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
        {
            self.advance();
            let seg = self.bump();
            let seg_node = self.alloc(
                HaskellNodeKind::ModuleId,
                HaskellField::None,
                seg.start_u32(),
                seg.end_u32(),
            )?;
            self.attach(mod_node, seg_node, HaskellField::None)?;
        }
        Ok(mod_node)
    }

    fn parse_qualified_ident(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let start = self.cur().start_u32();
        let mod_node = self.alloc(HaskellNodeKind::Module, HaskellField::Module, start, start)?;
        loop {
            let seg = self.expect(HaskellLexKind::ConId)?;
            let seg_node = self.alloc(
                HaskellNodeKind::ModuleId,
                HaskellField::None,
                seg.start_u32(),
                seg.end_u32(),
            )?;
            self.attach(mod_node, seg_node, HaskellField::None)?;
            let dot = self.expect(HaskellLexKind::Dot)?;
            let mod_slot = draft_node_mut(self.draft, mod_node)?;
            mod_slot.set_end(dot.start);
            if self.cur().kind == HaskellLexKind::ConId
                && self.peek(1_usize).kind == HaskellLexKind::Dot
                && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
                && self.peek(2_usize).no_space_before() == HaskellFlag::Yes
                && matches!(
                    self.peek(2_usize).kind,
                    HaskellLexKind::ConId
                        | HaskellLexKind::VarId
                        | HaskellLexKind::VarSym
                        | HaskellLexKind::ConSym
                        | HaskellLexKind::Bang
                        | HaskellLexKind::Dot
                        | HaskellLexKind::Minus
                        | HaskellLexKind::Dollar
                        | HaskellLexKind::Tilde
                )
            {
                continue;
            }
            break;
        }
        let id_tok = self.bump();
        let id_kind = if id_tok.kind == HaskellLexKind::VarId {
            HaskellNodeKind::Variable
        } else if id_tok.kind == HaskellLexKind::ConId {
            HaskellNodeKind::Constructor
        } else if id_tok.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else {
            HaskellNodeKind::Operator
        };
        let id_node = self.alloc(
            id_kind,
            HaskellField::Id,
            id_tok.start_u32(),
            id_tok.end_u32(),
        )?;
        let qual = self.alloc(HaskellNodeKind::Qualified, field, start, id_tok.end_u32())?;
        self.attach(qual, mod_node, HaskellField::Module)?;
        self.attach(qual, id_node, HaskellField::Id)?;
        Ok(qual)
    }

    fn is_infix_op_here(&self) -> HaskellFlag {
        let tok = self.cur();
        if matches!(
            tok.kind,
            HaskellLexKind::VarSym
                | HaskellLexKind::ConSym
                | HaskellLexKind::Minus
                | HaskellLexKind::Dot
                | HaskellLexKind::Dollar
                | HaskellLexKind::Bang
                | HaskellLexKind::Tilde
                | HaskellLexKind::Backtick
        ) {
            if tok.kind == HaskellLexKind::Dot
                && tok.no_space_before() == HaskellFlag::Yes
                && self.peek(1_usize).kind == HaskellLexKind::VarId
                && self.peek(1_usize).no_space_before() == HaskellFlag::Yes
            {
                return HaskellFlag::No;
            }
            return HaskellFlag::Yes;
        }
        let qual_segs = self.count_qual_prefix_at(self.pos);
        if qual_segs > 0_usize {
            let final_tok = self.tok_at(self.pos.saturating_add(qual_segs.saturating_mul(2_usize)));
            if matches!(
                final_tok.kind,
                HaskellLexKind::VarSym
                    | HaskellLexKind::ConSym
                    | HaskellLexKind::Minus
                    | HaskellLexKind::Dot
                    | HaskellLexKind::Dollar
                    | HaskellLexKind::Bang
                    | HaskellLexKind::Tilde
            ) {
                return HaskellFlag::Yes;
            }
        }
        HaskellFlag::No
    }

    fn infix_op_end_idx(&self) -> usize {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::Backtick {
            let mut idx = self.pos.saturating_add(1_usize);
            while idx < self.tokens.len() {
                let kind = self.tok_at(idx).kind;
                if kind == HaskellLexKind::Backtick {
                    return idx.saturating_add(1_usize);
                }
                if matches!(kind, HaskellLexKind::Eof | HaskellLexKind::Semicolon) {
                    return self.pos;
                }
                idx = idx.saturating_add(1_usize);
            }
            return self.pos;
        }
        let qual_segs = self.count_qual_prefix_at(self.pos);
        if qual_segs > 0_usize {
            return self
                .pos
                .saturating_add(qual_segs.saturating_mul(2_usize))
                .saturating_add(1_usize);
        }
        self.pos.saturating_add(1_usize)
    }

    fn parse_infix_op(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::Backtick {
            let open = self.bump();
            let inner = if self.count_qual_prefix_at(self.pos) > 0_usize {
                self.parse_qualified_ident(HaskellField::None)?
            } else {
                let id = self.bump();
                let kind = if id.kind == HaskellLexKind::ConId {
                    HaskellNodeKind::Constructor
                } else if id.kind == HaskellLexKind::VarId {
                    HaskellNodeKind::Variable
                } else {
                    return Err(self.error_here());
                };
                self.alloc(kind, HaskellField::None, id.start_u32(), id.end_u32())?
            };
            let close = self.expect(HaskellLexKind::Backtick)?;
            let infix_id = self.alloc(
                HaskellNodeKind::InfixId,
                field,
                open.start_u32(),
                close.end_u32(),
            )?;
            self.attach(infix_id, inner, HaskellField::None)?;
            return Ok(infix_id);
        }
        if self.count_qual_prefix_at(self.pos) > 0_usize {
            return self.parse_qualified_ident(field);
        }
        let op = self.bump();
        let kind = if op.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else {
            HaskellNodeKind::Operator
        };
        self.alloc(kind, field, op.start_u32(), op.end_u32())
    }

    fn parse_literal(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let tok = self.bump();
        let inner_kind = if tok.kind == HaskellLexKind::IntLit {
            HaskellNodeKind::Integer
        } else if tok.kind == HaskellLexKind::FloatLit {
            HaskellNodeKind::Float
        } else if tok.kind == HaskellLexKind::CharLit {
            HaskellNodeKind::Char
        } else if tok.kind == HaskellLexKind::StringLit {
            HaskellNodeKind::String
        } else {
            return Err(self.error_here());
        };
        let lit = self.alloc(
            HaskellNodeKind::Literal,
            field,
            tok.start_u32(),
            tok.end_u32(),
        )?;
        let inner = self.alloc(
            inner_kind,
            HaskellField::None,
            tok.start_u32(),
            tok.end_u32(),
        )?;
        self.attach(lit, inner, HaskellField::None)?;
        Ok(lit)
    }

    fn parse_quasiquote(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let tok = self.bump();
        let text = self.tok_text(tok)?;
        let qq = self.alloc(
            HaskellNodeKind::Quasiquote,
            field,
            tok.start_u32(),
            tok.end_u32(),
        )?;
        if let Some(pipe_off) = text.find('|') {
            let q_start = tok.start_u32().saturating_add(1_u32);
            let pipe_u32 = checked_u32(pipe_off)?;
            let q_end = tok.start_u32().saturating_add(pipe_u32);
            if q_start < q_end {
                let quoter = self.alloc(
                    HaskellNodeKind::Quoter,
                    HaskellField::Quoter,
                    q_start,
                    q_end,
                )?;
                self.attach(qq, quoter, HaskellField::Quoter)?;
            }
            let b_start = q_end.saturating_add(1_u32);
            let b_end = tok.end_u32().saturating_sub(2_u32);
            if b_start <= b_end {
                let body = self.alloc(
                    HaskellNodeKind::QuasiquoteBody,
                    HaskellField::Body,
                    b_start,
                    b_end,
                )?;
                self.attach(qq, body, HaskellField::Body)?;
            }
        }
        Ok(qq)
    }

    fn parse_decl_ident_or_op(&mut self, field: HaskellField) -> Result<u32, ParseError> {
        let tok = self.cur();
        if tok.kind == HaskellLexKind::LParen {
            let open = self.bump();
            let op = self.parse_infix_op(HaskellField::None)?;
            let close = self.expect(HaskellLexKind::RParen)?;
            let pid = self.alloc(
                HaskellNodeKind::PrefixId,
                field,
                open.start_u32(),
                close.end_u32(),
            )?;
            self.attach(pid, op, HaskellField::None)?;
            return Ok(pid);
        }
        let id_tok = self.bump();
        let kind = if id_tok.kind == HaskellLexKind::ConId {
            HaskellNodeKind::Constructor
        } else if id_tok.kind == HaskellLexKind::ConSym {
            HaskellNodeKind::ConstructorOperator
        } else if id_tok.kind == HaskellLexKind::VarSym {
            HaskellNodeKind::Operator
        } else {
            HaskellNodeKind::Variable
        };
        self.alloc(kind, field, id_tok.start_u32(), id_tok.end_u32())
    }
}
