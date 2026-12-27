//! Iterative Go 1.24 block, statement-list, simple-statement, and `if`-statement parsing steps.

use crate::parser_decl;
use crate::parser_for;
use crate::parser_frames::{GoExprFrame, GoParseFrame, GoStmtFrame, GoStmtListStop};
use crate::parser_state::{GoDraftArena, GoParserState};
use crate::parser_switch;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::{GoLexKind, GoOperator, GoTokenKind};
use ryo_parser::{NO_NODE, NodeIndex, ParseError, SiblingLink};

/// Whether `kind` is an assignment or compound-assignment operator (`=`, `+=`, `-=`, etc.).
#[inline]
fn assign_op_token(kind: GoLexKind) -> GoOperator {
    if kind == GoLexKind::Assign {
        GoOperator::Token(GoTokenKind::Assign)
    } else if kind == GoLexKind::AddAssign {
        GoOperator::Token(GoTokenKind::AddAssign)
    } else if kind == GoLexKind::SubAssign {
        GoOperator::Token(GoTokenKind::SubAssign)
    } else if kind == GoLexKind::MulAssign {
        GoOperator::Token(GoTokenKind::MulAssign)
    } else if kind == GoLexKind::QuoAssign {
        GoOperator::Token(GoTokenKind::QuoAssign)
    } else if kind == GoLexKind::RemAssign {
        GoOperator::Token(GoTokenKind::RemAssign)
    } else if kind == GoLexKind::AndAssign {
        GoOperator::Token(GoTokenKind::AndAssign)
    } else if kind == GoLexKind::OrAssign {
        GoOperator::Token(GoTokenKind::OrAssign)
    } else if kind == GoLexKind::XorAssign {
        GoOperator::Token(GoTokenKind::XorAssign)
    } else if kind == GoLexKind::ShlAssign {
        GoOperator::Token(GoTokenKind::ShlAssign)
    } else if kind == GoLexKind::ShrAssign {
        GoOperator::Token(GoTokenKind::ShrAssign)
    } else if kind == GoLexKind::AndNotAssign {
        GoOperator::Token(GoTokenKind::AndNotAssign)
    } else {
        GoOperator::None
    }
}

/// Unwrap an `ExpressionStatement` into its inner expression node, or error if not an expression statement.
pub(crate) fn unwrap_expr_stmt(
    parser: &mut GoParserState<'_, '_>,
    stmt: u32,
) -> Result<u32, ParseError> {
    let Ok(stmt_idx) = NodeIndex::try_from(stmt) else {
        return Err(parser.err_here("expected expression statement"));
    };
    let Ok(&node) = parser.draft.get(stmt_idx) else {
        return Err(parser.err_here("expected expression statement"));
    };
    if node.kind() == GoNodeKind::ExpressionStatement
        && let Ok(SiblingLink::Node(inner)) = parser.draft.detach_first_child(stmt_idx)
    {
        Ok(u32::from(inner))
    } else {
        Err(parser.err_here("expected expression in condition or switch header"))
    }
}

/// Whether `kind` stops the active `StatementList`.
#[inline]
pub(crate) fn is_stmt_list_stop(kind: GoLexKind, stop: GoStmtListStop) -> GoFlag {
    let matched = match stop {
        GoStmtListStop::Rbrace => matches!(kind, GoLexKind::Rbrace | GoLexKind::Eof),
        GoStmtListStop::CaseOrRbrace => matches!(
            kind,
            GoLexKind::KwCase | GoLexKind::KwDefault | GoLexKind::Rbrace | GoLexKind::Eof
        ),
    };
    if matched { GoFlag::Yes } else { GoFlag::No }
}

/// Whether `stmt` (or the trailing body of nested `LabeledStatement`s) ended in `EmptyStatement` (`;`).
fn ended_with_empty_stmt(draft: &GoDraftArena, mut stmt: u32) -> GoFlag {
    loop {
        let Ok(stmt_idx) = NodeIndex::try_from(stmt) else {
            return GoFlag::No;
        };
        let Ok(&node) = draft.get(stmt_idx) else {
            return GoFlag::No;
        };
        if node.kind() == GoNodeKind::EmptyStatement {
            return GoFlag::Yes;
        }
        if node.kind() == GoNodeKind::LabeledStatement {
            let SiblingLink::Node(label_idx) = node.first_child() else {
                return GoFlag::No;
            };
            let Ok(&label) = draft.get(label_idx) else {
                return GoFlag::No;
            };
            let SiblingLink::Node(body_idx) = label.next_sibling() else {
                return GoFlag::No;
            };
            stmt = u32::from(body_idx);
        } else {
            return GoFlag::No;
        }
    }
}

/// Dispatch one block, statement-list, simple-statement, or `if`-statement [`GoStmtFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoStmtFrame,
) -> Result<(), ParseError> {
    match frame {
        GoStmtFrame::ParseBlock => parser.start_block(),
        GoStmtFrame::FinishBlock { block, stmt_list } => {
            let rb = parser.expect(GoLexKind::Rbrace)?;
            parser.append_final_child(block, NO_NODE, stmt_list, GoField::None);
            parser.set_end(block, u32::from(rb.end));
            parser.values.push(block);
            Ok(())
        }
        GoStmtFrame::StmtListNext {
            list,
            last_child,
            stop,
        } => {
            parser.skip_asi_semis();
            if is_stmt_list_stop(parser.cur().kind, stop) == GoFlag::Yes {
                return Ok(());
            }
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::StmtListAfter {
                    list,
                    last_child,
                    stop,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseStmt));
            Ok(())
        }
        GoStmtFrame::StmtListAfter {
            list,
            last_child,
            stop,
        } => {
            let stmt = parser.pop_val()?;
            let is_empty_tail = ended_with_empty_stmt(parser.draft, stmt);
            let next_last = parser.append_child(list, last_child, stmt, GoField::None);
            if is_empty_tail == GoFlag::No
                && is_stmt_list_stop(parser.cur().kind, stop) == GoFlag::No
                && parser.eat_semi() == GoFlag::No
            {
                return Err(parser.err_here("expected semicolon between statements"));
            }
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::StmtListNext {
                    list,
                    last_child: next_last,
                    stop,
                }));
            Ok(())
        }
        GoStmtFrame::ParseStmt => parser.start_stmt(),
        GoStmtFrame::FinishLabeled {
            labeled,
            label_node,
        } => {
            let body = parser.pop_val()?;
            parser.append_final_child(labeled, label_node, body, GoField::None);
            parser.values.push(labeled);
            Ok(())
        }
        GoStmtFrame::FinishSingleChild { stmt } => {
            let child = parser.pop_val()?;
            parser.append_final_child(stmt, NO_NODE, child, GoField::None);
            parser.values.push(stmt);
            Ok(())
        }
        GoStmtFrame::ParseSimpleStmt => {
            parser.start_simple_stmt();
            Ok(())
        }
        GoStmtFrame::SimpleAfterFirst { lhs_list, lhs_last } => {
            step_simple_stmt_after_first(parser, lhs_list, lhs_last)
        }
        GoStmtFrame::FinishSend { send, channel } => {
            let val = parser.pop_val()?;
            parser.append_final_child(send, channel, val, GoField::Value);
            parser.values.push(send);
            Ok(())
        }
        GoStmtFrame::FinishAssign { stmt, lhs } => {
            let rhs = parser.pop_val()?;
            parser.append_final_child(stmt, lhs, rhs, GoField::Right);
            parser.values.push(stmt);
            Ok(())
        }
        GoStmtFrame::IfAfterFirst { .. }
        | GoStmtFrame::IfAfterCond { .. }
        | GoStmtFrame::IfAfterConsequence { .. }
        | GoStmtFrame::IfFinishAlternative { .. } => parser.step_if_frame(frame),
    }
}

/// Finish simple statement after an expression (handling `,`, `++`, `--`, `<-`, `:=`, `=`/`op=`).
pub(crate) fn step_simple_stmt_after_first(
    parser: &mut GoParserState<'_, '_>,
    mut lhs_list: u32,
    mut lhs_last: u32,
) -> Result<(), ParseError> {
    let expr = parser.pop_val()?;
    let (expr_start, expr_end) = parser.draft_span(expr);

    if parser.cur().kind == GoLexKind::Comma {
        parser.pos = parser.pos.saturating_add(1_usize);
        if lhs_list == NO_NODE {
            lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, expr_start, expr_end);
        }
        lhs_last = parser.append_child(lhs_list, lhs_last, expr, GoField::None);
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::SimpleAfterFirst {
                lhs_list,
                lhs_last,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }

    if lhs_list == NO_NODE {
        let next = parser.cur().kind;
        if next == GoLexKind::Inc || next == GoLexKind::Dec {
            let op_tok = parser.bump();
            let (node_kind, tok_kind) = if next == GoLexKind::Inc {
                (GoNodeKind::IncStatement, GoTokenKind::Inc)
            } else {
                (GoNodeKind::DecStatement, GoTokenKind::Dec)
            };
            let stmt = parser.alloc_node(node_kind, expr_start, u32::from(op_tok.end));
            parser.set_op(stmt, tok_kind);
            parser.append_final_child(stmt, NO_NODE, expr, GoField::None);
            parser.set_end(stmt, u32::from(op_tok.end));
            parser.values.push(stmt);
            return Ok(());
        }
        if next == GoLexKind::Arrow {
            parser.pos = parser.pos.saturating_add(1_usize);
            let send = parser.alloc_node(GoNodeKind::SendStatement, expr_start, expr_end);
            parser.set_op(send, GoTokenKind::Arrow);
            parser.append_final_child(send, NO_NODE, expr, GoField::Channel);
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::FinishSend {
                    send,
                    channel: expr,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
    }

    if parser.cur().kind == GoLexKind::Define {
        parser.finish_assign_or_define(
            lhs_list,
            lhs_last,
            expr,
            GoNodeKind::ShortVarDeclaration,
            GoTokenKind::Define,
        );
        return Ok(());
    }
    if let GoOperator::Token(op_tok) = assign_op_token(parser.cur().kind) {
        parser.finish_assign_or_define(
            lhs_list,
            lhs_last,
            expr,
            GoNodeKind::AssignmentStatement,
            op_tok,
        );
        return Ok(());
    }
    if lhs_list != NO_NODE {
        return Err(parser.err_here("expected assignment operator after expression list"));
    }
    let expr_stmt = parser.alloc_node(GoNodeKind::ExpressionStatement, expr_start, expr_end);
    parser.append_final_child(expr_stmt, NO_NODE, expr, GoField::None);
    parser.values.push(expr_stmt);
    Ok(())
}

/// Internal statement-parsing step operations implemented directly on [`GoParserState`].
trait GoStmtStep {
    /// Dispatch `if`-statement continuation frames.
    fn step_if_frame(&mut self, frame: GoStmtFrame) -> Result<(), ParseError>;
    /// Start parsing `{ [statement_list] }`.
    fn start_block(&mut self) -> Result<(), ParseError>;
    /// Dispatch one Go `_statement` starting at `self.pos`.
    fn start_stmt(&mut self) -> Result<(), ParseError>;
    /// Parse `return`, `go`, `defer`, `fallthrough`, `break`, `continue`, or `goto`.
    fn start_jump_or_call_stmt(&mut self, kind: GoLexKind) -> Result<(), ParseError>;
    /// Start parsing a simple statement (`expr`, `inc`, `dec`, `send`, `assign`, `short_var`).
    fn start_simple_stmt(&mut self);
    /// Start RHS `ExpressionList` for `AssignmentStatement` or `ShortVarDeclaration`.
    fn finish_assign_or_define(
        &mut self,
        lhs_list: u32,
        lhs_last: u32,
        expr: u32,
        stmt_kind: GoNodeKind,
        op_tok: GoTokenKind,
    );
    /// Start parsing `if [init;] cond { ... } [else ...]`.
    fn start_if_stmt(&mut self) -> Result<(), ParseError>;
    /// Decide whether `if`'s first simple statement is `initializer;` or `condition`.
    fn step_if_after_first(&mut self, if_node: u32, saved_xnest: i32) -> Result<(), ParseError>;
}

impl GoStmtStep for GoParserState<'_, '_> {
    fn step_if_frame(&mut self, frame: GoStmtFrame) -> Result<(), ParseError> {
        match frame {
            GoStmtFrame::IfAfterFirst {
                if_node,
                saved_xnest,
            } => self.step_if_after_first(if_node, saved_xnest),
            GoStmtFrame::IfAfterCond {
                if_node,
                last_child,
                saved_xnest,
            } => {
                let cond = self.pop_val()?;
                let next_last = self.append_child(if_node, last_child, cond, GoField::Condition);
                self.xnest = saved_xnest;
                self.frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterConsequence {
                        if_node,
                        last_child: next_last,
                    }));
                self.frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                Ok(())
            }
            GoStmtFrame::IfAfterConsequence {
                if_node,
                last_child,
            } => {
                let cons = self.pop_val()?;
                let next_last = self.append_child(if_node, last_child, cons, GoField::Consequence);
                if self.cur().kind == GoLexKind::KwElse {
                    self.pos = self.pos.saturating_add(1_usize);
                    self.frames
                        .push(GoParseFrame::Stmt(GoStmtFrame::IfFinishAlternative {
                            if_node,
                            last_child: next_last,
                        }));
                    if self.cur().kind == GoLexKind::KwIf {
                        return self.start_if_stmt();
                    }
                    if self.cur().kind == GoLexKind::Lbrace {
                        self.frames
                            .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                        return Ok(());
                    }
                    return Err(self.err_here("expected if or block after else"));
                }
                self.values.push(if_node);
                Ok(())
            }
            GoStmtFrame::IfFinishAlternative {
                if_node,
                last_child,
            } => {
                let alt = self.pop_val()?;
                self.append_final_child(if_node, last_child, alt, GoField::Alternative);
                self.values.push(if_node);
                Ok(())
            }
            GoStmtFrame::ParseBlock
            | GoStmtFrame::FinishBlock { .. }
            | GoStmtFrame::StmtListNext { .. }
            | GoStmtFrame::StmtListAfter { .. }
            | GoStmtFrame::ParseStmt
            | GoStmtFrame::FinishLabeled { .. }
            | GoStmtFrame::FinishSingleChild { .. }
            | GoStmtFrame::ParseSimpleStmt
            | GoStmtFrame::SimpleAfterFirst { .. }
            | GoStmtFrame::FinishSend { .. }
            | GoStmtFrame::FinishAssign { .. } => Err(self.err_here("unexpected statement frame")),
        }
    }

    fn start_block(&mut self) -> Result<(), ParseError> {
        let lb = self.expect(GoLexKind::Lbrace)?;
        let block = self.alloc_node(GoNodeKind::Block, u32::from(lb.start), u32::from(lb.end));
        self.skip_asi_semis();
        if self.cur().kind == GoLexKind::Rbrace {
            let rb = self.bump();
            self.set_end(block, u32::from(rb.end));
            self.values.push(block);
            return Ok(());
        }
        let first_start = u32::from(self.cur().start);
        let stmt_list = self.alloc_node(GoNodeKind::StatementList, first_start, first_start);
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishBlock {
                block,
                stmt_list,
            }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::StmtListNext {
                list: stmt_list,
                last_child: NO_NODE,
                stop: GoStmtListStop::Rbrace,
            }));
        Ok(())
    }

    fn start_stmt(&mut self) -> Result<(), ParseError> {
        let kind = self.cur().kind;
        if matches!(
            kind,
            GoLexKind::KwConst | GoLexKind::KwVar | GoLexKind::KwType
        ) {
            return parser_decl::start_decl(self);
        }
        if kind == GoLexKind::Lbrace {
            return self.start_block();
        }
        if kind == GoLexKind::Semi {
            let semi = self.bump();
            let node = self.alloc_node(
                GoNodeKind::EmptyStatement,
                u32::from(semi.start),
                u32::from(semi.end),
            );
            self.values.push(node);
            return Ok(());
        }
        if matches!(
            kind,
            GoLexKind::KwReturn
                | GoLexKind::KwGo
                | GoLexKind::KwDefer
                | GoLexKind::KwFallthrough
                | GoLexKind::KwBreak
                | GoLexKind::KwContinue
                | GoLexKind::KwGoto
        ) {
            return self.start_jump_or_call_stmt(kind);
        }
        if kind == GoLexKind::KwIf {
            return self.start_if_stmt();
        }
        if kind == GoLexKind::KwFor {
            return parser_for::start_for_stmt(self);
        }
        if kind == GoLexKind::KwSwitch {
            return parser_switch::start_switch_stmt(self);
        }
        if kind == GoLexKind::KwSelect {
            return parser_switch::start_select_stmt(self);
        }
        if kind == GoLexKind::Ident && self.peek(1_usize).kind == GoLexKind::Colon {
            let lbl_tok = self.bump();
            let colon = self.bump();
            let labeled = self.alloc_node(
                GoNodeKind::LabeledStatement,
                u32::from(lbl_tok.start),
                u32::from(colon.end),
            );
            let lbl = self.alloc_node(
                GoNodeKind::LabelName,
                u32::from(lbl_tok.start),
                u32::from(lbl_tok.end),
            );
            self.append_final_child(labeled, NO_NODE, lbl, GoField::Label);
            self.set_end(labeled, u32::from(colon.end));
            if matches!(
                self.cur().kind,
                GoLexKind::Rbrace | GoLexKind::KwCase | GoLexKind::KwDefault | GoLexKind::Eof
            ) {
                self.values.push(labeled);
                return Ok(());
            }
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::FinishLabeled {
                    labeled,
                    label_node: lbl,
                }));
            self.frames.push(GoParseFrame::Stmt(GoStmtFrame::ParseStmt));
            return Ok(());
        }
        self.start_simple_stmt();
        Ok(())
    }

    fn start_jump_or_call_stmt(&mut self, kind: GoLexKind) -> Result<(), ParseError> {
        let kw = self.bump();
        let kw_start = u32::from(kw.start);
        let kw_end = u32::from(kw.end);
        if kind == GoLexKind::KwReturn {
            let stmt = self.alloc_node(GoNodeKind::ReturnStatement, kw_start, kw_end);
            if matches!(
                self.cur().kind,
                GoLexKind::Semi
                    | GoLexKind::AsiSemi
                    | GoLexKind::Rbrace
                    | GoLexKind::KwCase
                    | GoLexKind::KwDefault
                    | GoLexKind::Eof
            ) {
                self.values.push(stmt);
                return Ok(());
            }
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild { stmt }));
            self.frames.push(GoParseFrame::Expr(GoExprFrame::ParseList));
            return Ok(());
        }
        if kind == GoLexKind::KwGo || kind == GoLexKind::KwDefer {
            let node_kind = if kind == GoLexKind::KwGo {
                GoNodeKind::GoStatement
            } else {
                GoNodeKind::DeferStatement
            };
            let stmt = self.alloc_node(node_kind, kw_start, kw_end);
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild { stmt }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if kind == GoLexKind::KwFallthrough {
            let stmt = self.alloc_node(GoNodeKind::FallthroughStatement, kw_start, kw_end);
            self.values.push(stmt);
            return Ok(());
        }
        if kind == GoLexKind::KwBreak || kind == GoLexKind::KwContinue {
            let node_kind = if kind == GoLexKind::KwBreak {
                GoNodeKind::BreakStatement
            } else {
                GoNodeKind::ContinueStatement
            };
            let stmt = self.alloc_node(node_kind, kw_start, kw_end);
            if self.cur().kind == GoLexKind::Ident {
                let lbl = self.bump();
                let name = self.alloc_node(
                    GoNodeKind::LabelName,
                    u32::from(lbl.start),
                    u32::from(lbl.end),
                );
                self.append_final_child(stmt, NO_NODE, name, GoField::None);
            }
            self.values.push(stmt);
            return Ok(());
        }
        let lbl = self.expect(GoLexKind::Ident)?;
        let stmt = self.alloc_node(GoNodeKind::GotoStatement, kw_start, u32::from(lbl.end));
        let name = self.alloc_node(
            GoNodeKind::LabelName,
            u32::from(lbl.start),
            u32::from(lbl.end),
        );
        self.append_final_child(stmt, NO_NODE, name, GoField::None);
        self.values.push(stmt);
        Ok(())
    }

    fn start_simple_stmt(&mut self) {
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::SimpleAfterFirst {
                lhs_list: NO_NODE,
                lhs_last: NO_NODE,
            }));
        self.frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    }

    fn finish_assign_or_define(
        &mut self,
        mut lhs_list: u32,
        lhs_last: u32,
        expr: u32,
        stmt_kind: GoNodeKind,
        op_tok: GoTokenKind,
    ) {
        let (expr_start, expr_end) = self.draft_span(expr);
        self.pos = self.pos.saturating_add(1_usize);
        if lhs_list == NO_NODE {
            lhs_list = self.alloc_node(GoNodeKind::ExpressionList, expr_start, expr_end);
        }
        self.append_final_child(lhs_list, lhs_last, expr, GoField::None);
        let list_start = self.draft_start_or(lhs_list, expr_start);
        let stmt = self.alloc_node(stmt_kind, list_start, expr_end);
        self.set_op(stmt, op_tok);
        self.append_final_child(stmt, NO_NODE, lhs_list, GoField::Left);
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishAssign {
                stmt,
                lhs: lhs_list,
            }));
        self.frames.push(GoParseFrame::Expr(GoExprFrame::ParseList));
    }

    fn start_if_stmt(&mut self) -> Result<(), ParseError> {
        let kw = self.expect(GoLexKind::KwIf)?;
        let if_node = self.alloc_node(
            GoNodeKind::IfStatement,
            u32::from(kw.start),
            u32::from(kw.end),
        );
        let saved_xnest = self.xnest;
        self.xnest = -1_i32;
        if self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterCond {
                    if_node,
                    last_child: NO_NODE,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterFirst {
                if_node,
                saved_xnest,
            }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
        Ok(())
    }

    fn step_if_after_first(&mut self, if_node: u32, saved_xnest: i32) -> Result<(), ParseError> {
        let first = self.pop_val()?;
        if self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            let last = self.append_child(if_node, NO_NODE, first, GoField::Initializer);
            self.frames
                .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterCond {
                    if_node,
                    last_child: last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        let cond = unwrap_expr_stmt(self, first)?;
        let last = self.append_child(if_node, NO_NODE, cond, GoField::Condition);
        self.xnest = saved_xnest;
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterConsequence {
                if_node,
                last_child: last,
            }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
        Ok(())
    }
}
