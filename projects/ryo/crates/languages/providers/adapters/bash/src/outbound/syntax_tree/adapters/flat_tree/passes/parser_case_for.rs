//! Iterative parsing of Bash `for`, `select`, C-style `for (( ... ))`, `do ... done`, and `case ... esac`.

use super::super::constants::{
    KW_DO, KW_DONE, KW_ESAC, KW_IN, TOK_DOUBLE_LPAREN, TOK_DOUBLE_RPAREN, TOK_DOUBLE_SEMI,
    TOK_DOUBLE_SEMI_AMP, TOK_SEMI_AMP,
};
use super::super::schemas;
use super::super::types::{ByteLen, ItemCount, NodeIdx, ParseFailure, PrecLevel};
use super::parser_core::{self, BashParser};
use super::parser_frames::{
    ArithFrame, ArithStop, CForPhase, CasePhase, CmdFrame, CompoundFrame, ForPhase, ParseFrame,
    StmtListReq, StmtStop, WordContext, WordFrame,
};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::Flag;

impl BashParser<'_, '_> {
    /// Start either `for (( init; cond; update ))` or `for`/`select` loop.
    pub(super) fn start_for_or_select(&mut self, stop: StmtStop) -> Result<Flag, ParseFailure> {
        let is_select = self.peek().0 == b's';
        let (kw_len, kw_tok) = if is_select {
            (6_usize, Token::KwSelect)
        } else {
            (3_usize, Token::KwFor)
        };
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(kw_len);
        let end = self.pos_byte();
        self.emit_tok(kw_tok, Field::None, start, end);
        self.skip_hspace();
        if !is_select && self.starts_with(TOK_DOUBLE_LPAREN) == Flag::Raised {
            let dp_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let dp_e = self.pos_byte();
            self.emit_tok(Token::DoubleLParen, Field::None, dp_s, dp_e);
            let cfor = self.alloc_node(Node::CStyleForStatement, start, dp_e)?;
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                    for_node: cfor,
                    phase: CForPhase::Init,
                }));
            return Ok(Flag::Raised);
        }
        let var_s = self.pos_byte();
        if parser_core::is_ident_start(self.peek()) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        while self.pos.0 < self.bytes.0.len()
            && parser_core::is_ident_cont(self.peek()) == Flag::Raised
        {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let var_e = self.pos_byte();
        let var_node = self.alloc_node(Node::VariableName, var_s, var_e)?;
        let for_node = self.alloc_node(Node::ForStatement, start, var_e)?;
        self.append_child(for_node, var_node, Field::Variable)?;
        let paused = self.skip_ws_and_newlines_or_pause();
        let phase =
            if paused == Flag::Lowered && self.eat_keyword(KW_IN, Token::KwIn) == Flag::Raised {
                ForPhase::Values
            } else {
                if paused == Flag::Lowered && self.peek().0 == b';' {
                    let semi_s = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::Semi, Field::None, semi_s, self.pos_byte());
                }
                ForPhase::Body
            };
        self.frames
            .push(ParseFrame::Cmd(CmdFrame::MaybeTrailingRedirects { stop }));
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::ForLoop {
                for_node,
                phase,
            }));
        if paused == Flag::Raised {
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        }
        Ok(Flag::Raised)
    }

    /// Consume `do` and push `DoGroup` body frames for `loop_node`.
    pub(super) fn start_do_group(&mut self, loop_node: NodeIdx) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
                    while_node: loop_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek_keyword(KW_DO) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::KwDo, Field::None, start, end);
        let do_node = self.alloc_node(Node::DoGroup, start, end)?;
        self.append_child(loop_node, do_node, Field::Body)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::FinishDoGroup {
                do_node,
                loop_node,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: do_node,
            stop: StmtStop::Done,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }

    /// Expect `done` and finish the enclosing loop node.
    pub(super) fn step_finish_do_group(
        &mut self,
        do_node: NodeIdx,
        loop_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::FinishDoGroup {
                    do_node,
                    loop_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.eat_keyword(KW_DONE, Token::KwDone) == Flag::Lowered {
            return Err(self.syntax_err_here());
        }
        let end = self.pos_byte();
        self.set_end(do_node, end)?;
        self.set_end(loop_node, end)?;
        self.values.push(loop_node);
        Ok(())
    }

    /// Step `for` / `select` value list and body.
    pub(super) fn step_for_loop(
        &mut self,
        for_node: NodeIdx,
        phase: ForPhase,
    ) -> Result<(), ParseFailure> {
        match phase {
            ForPhase::Values => {
                self.skip_hspace();
                match self.peek().0 {
                    b';' => {
                        let start = self.pos_byte();
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        self.emit_tok(Token::Semi, Field::None, start, self.pos_byte());
                        self.start_do_group(for_node)
                    }
                    b'\n' | b'#' => {
                        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                            self.frames
                                .push(ParseFrame::Compound(CompoundFrame::ForLoop {
                                    for_node,
                                    phase: ForPhase::Body,
                                }));
                            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                            return Ok(());
                        }
                        self.start_do_group(for_node)
                    }
                    _ if self.at_eof() == Flag::Raised => Err(self.syntax_err_here()),
                    _ => {
                        self.frames
                            .push(ParseFrame::Compound(CompoundFrame::ForAfterVal {
                                for_node,
                            }));
                        self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                            context: WordContext::Normal,
                        }));
                        Ok(())
                    }
                }
            }
            ForPhase::Body => {
                if self.eat_keyword(KW_IN, Token::KwIn) == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Compound(CompoundFrame::ForLoop {
                            for_node,
                            phase: ForPhase::Values,
                        }));
                    return Ok(());
                }
                if self.peek().0 == b';' {
                    let semi_s = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::Semi, Field::None, semi_s, self.pos_byte());
                }
                self.start_do_group(for_node)
            }
        }
    }

    /// Attach one `for` value word and resume `ForLoop`.
    pub(super) fn step_for_after_val(&mut self, for_node: NodeIdx) -> Result<(), ParseFailure> {
        let val = self.pop_value()?;
        let v_end = self.node_end(val)?;
        self.append_child(for_node, val, Field::Value)?;
        self.set_end(for_node, v_end)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::ForLoop {
                for_node,
                phase: ForPhase::Values,
            }));
        Ok(())
    }

    /// Step C-style `for (( init; cond; update ))` phases.
    pub(super) fn step_cfor_loop(
        &mut self,
        for_node: NodeIdx,
        phase: CForPhase,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                    for_node,
                    phase,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        match phase {
            CForPhase::Init | CForPhase::Cond => {
                if self.peek().0 == b';' {
                    let start = self.pos_byte();
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::Semi, Field::None, start, self.pos_byte());
                    let next = if phase == CForPhase::Init {
                        CForPhase::Cond
                    } else {
                        CForPhase::Update
                    };
                    self.frames
                        .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                            for_node,
                            phase: next,
                        }));
                    return Ok(());
                }
                self.frames
                    .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                        for_node,
                        phase,
                    }));
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop: ArithStop::CForSemiOrClose,
                    min_prec: PrecLevel(1_u8),
                }));
                Ok(())
            }
            CForPhase::Update => {
                if self.starts_with(TOK_DOUBLE_RPAREN) == Flag::Raised {
                    return self.finish_cfor_header(for_node);
                }
                self.frames
                    .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                        for_node,
                        phase,
                    }));
                self.frames.push(ParseFrame::Arith(ArithFrame::Parse {
                    stop: ArithStop::CForSemiOrClose,
                    min_prec: PrecLevel(1_u8),
                }));
                Ok(())
            }
            CForPhase::Body => Err(ParseFailure::Library),
        }
    }

    /// Consume `))` on a C-style `for` header and start its `do ... done` or `{ ...; }` body.
    fn finish_cfor_header(&mut self, for_node: NodeIdx) -> Result<(), ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let end = self.pos_byte();
        self.emit_tok(Token::DoubleRParen, Field::None, start, end);
        self.set_end(for_node, end)?;
        self.skip_hspace();
        if self.peek().0 == b';' {
            let semi_s = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Semi, Field::None, semi_s, self.pos_byte());
        }
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::WhileAfterCond {
                    while_node: for_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek().0 == b'{'
            && parser_core::is_kw_boundary(self.peek_at(ByteLen(1_usize))) == Flag::Raised
        {
            let bs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            let be = self.pos_byte();
            self.emit_tok(Token::LBrace, Field::None, bs, be);
            let grp = self.alloc_node(Node::CompoundStatement, bs, be)?;
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CForAfterPart {
                    for_node,
                    phase: CForPhase::Body,
                }));
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::FinishBraceGroup {
                    node: grp,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
                parent: grp,
                stop: StmtStop::RBrace,
                field: Field::None,
                req: StmtListReq::AllowEmpty,
                count: ItemCount(0_u32),
            }));
            return Ok(());
        }
        self.start_do_group(for_node)
    }

    /// Attach completed C-style `for` expression or body and advance phase.
    pub(super) fn step_cfor_after(
        &mut self,
        for_node: NodeIdx,
        phase: CForPhase,
    ) -> Result<(), ParseFailure> {
        let part = self.pop_value()?;
        let p_end = self.node_end(part)?;
        let field = match phase {
            CForPhase::Init => Field::Initializer,
            CForPhase::Cond => Field::Condition,
            CForPhase::Update => Field::Update,
            CForPhase::Body => Field::Body,
        };
        self.append_child(for_node, part, field)?;
        self.set_end(for_node, p_end)?;
        if phase == CForPhase::Body {
            self.values.push(for_node);
            return Ok(());
        }
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                    for_node,
                    phase,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.peek().0 == b',' {
            let cs = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Comma, Field::None, cs, self.pos_byte());
        }
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::CForLoop {
                for_node,
                phase,
            }));
        Ok(())
    }

    /// Step `case word in ... esac`.
    pub(super) fn step_case_loop(
        &mut self,
        case_node: NodeIdx,
        phase: CasePhase,
    ) -> Result<(), ParseFailure> {
        match phase {
            CasePhase::ExpectIn => {
                let subj = self.pop_value()?;
                self.append_child(case_node, subj, Field::Value)?;
                self.frames
                    .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                        case_node,
                        phase: CasePhase::ExpectInKeyword,
                    }));
                Ok(())
            }
            CasePhase::ExpectInKeyword => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                            case_node,
                            phase: CasePhase::ExpectInKeyword,
                        }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                if self.eat_keyword(KW_IN, Token::KwIn) == Flag::Lowered {
                    return Err(self.syntax_err_here());
                }
                self.frames
                    .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                        case_node,
                        phase: CasePhase::Items,
                    }));
                Ok(())
            }
            CasePhase::Items => {
                if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
                    self.frames
                        .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                            case_node,
                            phase: CasePhase::Items,
                        }));
                    self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
                    return Ok(());
                }
                if self.eat_keyword(KW_ESAC, Token::KwEsac) == Flag::Raised {
                    self.set_end(case_node, self.pos_byte())?;
                    self.values.push(case_node);
                    return Ok(());
                }
                if self.at_eof() == Flag::Raised {
                    return Err(self.syntax_err_here());
                }
                let item_s = self.pos_byte();
                if self.peek().0 == b'(' {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                    self.emit_tok(Token::LParen, Field::None, item_s, self.pos_byte());
                    self.skip_hspace();
                }
                let item_node = self.alloc_node(Node::CaseItem, item_s, self.pos_byte())?;
                self.append_child(case_node, item_node, Field::None)?;
                self.frames
                    .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterPat {
                        case_node,
                        item_node,
                    }));
                self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                    context: WordContext::CasePattern,
                }));
                Ok(())
            }
        }
    }

    /// Attach a completed `case` pattern and parse `|`-separated peers or body statements.
    pub(super) fn step_case_item_after_pat(
        &mut self,
        case_node: NodeIdx,
        item_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        let pat = self.pop_value()?;
        let p_end = self.node_end(pat)?;
        self.append_child(item_node, pat, Field::Value)?;
        self.set_end(item_node, p_end)?;
        self.skip_hspace();
        if self.peek().0 == b'|' {
            let ps = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(1_usize);
            self.emit_tok(Token::Pipe, Field::None, ps, self.pos_byte());
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterPat {
                    case_node,
                    item_node,
                }));
            self.frames.push(ParseFrame::Word(WordFrame::ParseWord {
                context: WordContext::CasePattern,
            }));
            self.frames
                .push(ParseFrame::Cmd(CmdFrame::SkipWsAndNewlines));
            return Ok(());
        }
        if self.peek().0 != b')' {
            return Err(self.syntax_err_here());
        }
        let rp_s = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let rp_e = self.pos_byte();
        self.emit_tok(Token::RParen, Field::None, rp_s, rp_e);
        self.set_end(item_node, rp_e)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterBody {
                case_node,
                item_node,
            }));
        self.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: item_node,
            stop: StmtStop::CaseItemEnd,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: ItemCount(0_u32),
        }));
        Ok(())
    }

    /// Consume one `case_item` terminator (`;;`, `;&`, `;;&`, or implicit before `esac`).
    pub(super) fn step_case_item_after_body(
        &mut self,
        case_node: NodeIdx,
        item_node: NodeIdx,
    ) -> Result<(), ParseFailure> {
        if self.skip_ws_and_newlines_or_pause() == Flag::Raised {
            self.frames
                .push(ParseFrame::Compound(CompoundFrame::CaseItemAfterBody {
                    case_node,
                    item_node,
                }));
            self.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
            return Ok(());
        }
        if self.starts_with(TOK_DOUBLE_SEMI_AMP) == Flag::Raised {
            if self.version == BashVersion::Bash3 {
                let err_s = self.pos_byte();
                let err_e = schemas::to_byte_pos(self.pos.0.saturating_add(3_usize));
                return Err(Self::syntax_err_span(err_s, err_e));
            }
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(3_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::DoubleSemiAmp, Field::Fallthrough, start, end);
            self.set_end(item_node, end)?;
        } else if self.starts_with(TOK_DOUBLE_SEMI) == Flag::Raised {
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::DoubleSemi, Field::Termination, start, end);
            self.set_end(item_node, end)?;
        } else if self.starts_with(TOK_SEMI_AMP) == Flag::Raised {
            if self.version == BashVersion::Bash3 {
                let err_s = self.pos_byte();
                let err_e = schemas::to_byte_pos(self.pos.0.saturating_add(2_usize));
                return Err(Self::syntax_err_span(err_s, err_e));
            }
            let start = self.pos_byte();
            self.pos.0 = self.pos.0.saturating_add(2_usize);
            let end = self.pos_byte();
            self.emit_tok(Token::SemiAmp, Field::Fallthrough, start, end);
            self.set_end(item_node, end)?;
        } else if self.peek_keyword(KW_ESAC) == Flag::Lowered {
            return Err(self.syntax_err_here());
        } else {
            // Final case item without `;;` before `esac`.
        }
        let i_end = self.node_end(item_node)?;
        self.set_end(case_node, i_end)?;
        self.frames
            .push(ParseFrame::Compound(CompoundFrame::CaseLoop {
                case_node,
                phase: CasePhase::Items,
            }));
        Ok(())
    }
}
