//! Iterative Go 1.24 block, statement-list, simple-statement, and `if`-statement parsing steps.

use crate::constants::{GO_ERR_ELSE_TARGET, GO_ERR_STMT_FRAME, GO_ERR_STMT_SEMI};
use crate::parser_decl;
use crate::parser_for;
use crate::parser_frames::GoParseFrame;
use crate::parser_simple_stmt;
use crate::parser_state::{GoDraftArena, GoParserState};
use crate::parser_stmt_frames::{GoExprFrame, GoStmtFrame, GoStmtListStop};
use crate::parser_switch;
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg, GoTokPos};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::LexKind;
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::SiblingLink;

/// Whether `stmt` (or the trailing body of nested `LabeledStatement`s) ended in `EmptyStatement` (`;`).
fn ended_with_empty_stmt(draft: &GoDraftArena, mut stmt: GoDraftNodeId) -> LexFlag {
    loop {
        let Ok(stmt_idx) = NodeIndex::try_from(stmt.0) else {
            return LexFlag::No;
        };
        let Ok(&node) = draft.get(stmt_idx) else {
            return LexFlag::No;
        };
        if node.kind() == NodeKind::EmptyStatement {
            return LexFlag::Yes;
        }
        if node.kind() == NodeKind::LabeledStatement {
            let SiblingLink::Node(label_idx) = node.first_child() else {
                return LexFlag::No;
            };
            let Ok(&label) = draft.get(label_idx) else {
                return LexFlag::No;
            };
            let SiblingLink::Node(body_idx) = label.next_sibling() else {
                return LexFlag::No;
            };
            stmt = GoDraftNodeId(u32::from(body_idx));
        } else {
            return LexFlag::No;
        }
    }
}

/// Dispatch one block, statement-list, simple-statement, or `if`-statement [`GoStmtFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoStmtFrame,
) -> Result<(), ParseError> {
    match frame {
        GoStmtFrame::ParseBlock => start_block(parser),
        GoStmtFrame::FinishBlock { block, stmt_list } => {
            let rb = parser.expect(LexKind::Rbrace)?;
            parser.append_final_child(block, GoDraftNodeId::NONE, stmt_list, Field::None);
            parser.set_end(block, rb.end);
            parser.values.push(block);
            Ok(())
        }
        GoStmtFrame::StmtListNext {
            list,
            last_child,
            stop,
        } => {
            parser.skip_asi_semis();
            if parser_simple_stmt::is_stmt_list_stop(parser.cur().kind, stop) == LexFlag::Yes {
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
            let next_last = parser.append_child(list, last_child, stmt, Field::None);
            if is_empty_tail == LexFlag::No
                && parser_simple_stmt::is_stmt_list_stop(parser.cur().kind, stop) == LexFlag::No
                && parser.eat_semi() == LexFlag::No
            {
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_STMT_SEMI)));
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
        GoStmtFrame::ParseStmt => start_stmt(parser),
        GoStmtFrame::FinishLabeled {
            labeled,
            label_node,
        } => {
            let body = parser.pop_val()?;
            parser.append_final_child(labeled, label_node, body, Field::None);
            parser.values.push(labeled);
            Ok(())
        }
        GoStmtFrame::FinishSingleChild { stmt } => {
            let child = parser.pop_val()?;
            parser.append_final_child(stmt, GoDraftNodeId::NONE, child, Field::None);
            parser.values.push(stmt);
            Ok(())
        }
        GoStmtFrame::ParseSimpleStmt => {
            start_simple_stmt(parser);
            Ok(())
        }
        GoStmtFrame::SimpleAfterFirst { lhs_list, lhs_last } => {
            parser_simple_stmt::step_simple_stmt_after_first(parser, lhs_list, lhs_last)
        }
        GoStmtFrame::FinishSend { send, channel } => {
            let val = parser.pop_val()?;
            parser.append_final_child(send, channel, val, Field::Value);
            parser.values.push(send);
            Ok(())
        }
        GoStmtFrame::FinishAssign { stmt, lhs } => {
            let rhs = parser.pop_val()?;
            parser.append_final_child(stmt, lhs, rhs, Field::Right);
            parser.values.push(stmt);
            Ok(())
        }
        GoStmtFrame::IfAfterFirst { .. }
        | GoStmtFrame::IfAfterCond { .. }
        | GoStmtFrame::IfAfterConsequence { .. }
        | GoStmtFrame::IfFinishAlternative { .. } => step_if_frame(parser, frame),
    }
}

/// Dispatch `if`-statement continuation frames.
pub(super) fn step_if_frame(
    parser: &mut GoParserState<'_, '_>,
    frame: GoStmtFrame,
) -> Result<(), ParseError> {
    match frame {
        GoStmtFrame::IfAfterFirst {
            if_node,
            saved_xnest,
        } => step_if_after_first(parser, if_node, saved_xnest),
        GoStmtFrame::IfAfterCond {
            if_node,
            last_child,
            saved_xnest,
        } => {
            let cond = parser.pop_val()?;
            let next_last = parser.append_child(if_node, last_child, cond, Field::Condition);
            parser.xnest = saved_xnest;
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterConsequence {
                    if_node,
                    last_child: next_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
            Ok(())
        }
        GoStmtFrame::IfAfterConsequence {
            if_node,
            last_child,
        } => {
            let cons = parser.pop_val()?;
            let next_last = parser.append_child(if_node, last_child, cons, Field::Consequence);
            if parser.cur().kind == LexKind::KwElse {
                parser.advance();
                parser
                    .frames
                    .push(GoParseFrame::Stmt(GoStmtFrame::IfFinishAlternative {
                        if_node,
                        last_child: next_last,
                    }));
                if parser.cur().kind == LexKind::KwIf {
                    return start_if_stmt(parser);
                }
                if parser.cur().kind == LexKind::Lbrace {
                    parser
                        .frames
                        .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
                    return Ok(());
                }
                return Err(parser.err_here(GoSyntaxMsg(GO_ERR_ELSE_TARGET)));
            }
            parser.values.push(if_node);
            Ok(())
        }
        GoStmtFrame::IfFinishAlternative {
            if_node,
            last_child,
        } => {
            let alt = parser.pop_val()?;
            parser.append_final_child(if_node, last_child, alt, Field::Alternative);
            parser.values.push(if_node);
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
        | GoStmtFrame::FinishAssign { .. } => Err(parser.err_here(GoSyntaxMsg(GO_ERR_STMT_FRAME))),
    }
}

/// Start parsing `{ [statement_list] }`.
pub(super) fn start_block(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let lb = parser.expect(LexKind::Lbrace)?;
    let block = parser.alloc_node(NodeKind::Block, lb.start, lb.end);
    parser.skip_asi_semis();
    if parser.cur().kind == LexKind::Rbrace {
        let rb = parser.bump();
        parser.set_end(block, rb.end);
        parser.values.push(block);
        return Ok(());
    }
    let first_start = parser.cur().start;
    let stmt_list = parser.alloc_node(NodeKind::StatementList, first_start, first_start);
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::FinishBlock {
            block,
            stmt_list,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::StmtListNext {
            list: stmt_list,
            last_child: GoDraftNodeId::NONE,
            stop: GoStmtListStop::Rbrace,
        }));
    Ok(())
}

/// Dispatch one Go `_statement` starting at `parser.pos`.
pub(super) fn start_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kind = parser.cur().kind;
    if matches!(kind, LexKind::KwConst | LexKind::KwVar | LexKind::KwType) {
        return parser_decl::start_decl(parser);
    }
    if kind == LexKind::Lbrace {
        return start_block(parser);
    }
    if kind == LexKind::Semi {
        let semi = parser.bump();
        let node = parser.alloc_node(NodeKind::EmptyStatement, semi.start, semi.end);
        parser.values.push(node);
        return Ok(());
    }
    if matches!(
        kind,
        LexKind::KwReturn
            | LexKind::KwGo
            | LexKind::KwDefer
            | LexKind::KwFallthrough
            | LexKind::KwBreak
            | LexKind::KwContinue
            | LexKind::KwGoto
    ) {
        return start_jump_or_call_stmt(parser, kind);
    }
    if kind == LexKind::KwIf {
        return start_if_stmt(parser);
    }
    if kind == LexKind::KwFor {
        return parser_for::start_for_stmt(parser);
    }
    if kind == LexKind::KwSwitch {
        return parser_switch::start_switch_stmt(parser);
    }
    if kind == LexKind::KwSelect {
        return parser_switch::start_select_stmt(parser);
    }
    if kind == LexKind::Ident && parser.peek(GoTokPos(1_usize)).kind == LexKind::Colon {
        let lbl_tok = parser.bump();
        let colon = parser.bump();
        let labeled = parser.alloc_node(NodeKind::LabeledStatement, lbl_tok.start, colon.end);
        let lbl = parser.alloc_node(NodeKind::LabelName, lbl_tok.start, lbl_tok.end);
        parser.append_final_child(labeled, GoDraftNodeId::NONE, lbl, Field::Label);
        parser.set_end(labeled, colon.end);
        if matches!(
            parser.cur().kind,
            LexKind::Rbrace | LexKind::KwCase | LexKind::KwDefault | LexKind::Eof
        ) {
            parser.values.push(labeled);
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishLabeled {
                labeled,
                label_node: lbl,
            }));
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::ParseStmt));
        return Ok(());
    }
    start_simple_stmt(parser);
    Ok(())
}

/// Parse `return`, `go`, `defer`, `fallthrough`, `break`, `continue`, or `goto`.
pub(super) fn start_jump_or_call_stmt(
    parser: &mut GoParserState<'_, '_>,
    kind: LexKind,
) -> Result<(), ParseError> {
    let kw = parser.bump();
    if kind == LexKind::KwReturn {
        let stmt = parser.alloc_node(NodeKind::ReturnStatement, kw.start, kw.end);
        if matches!(
            parser.cur().kind,
            LexKind::Semi
                | LexKind::AsiSemi
                | LexKind::Rbrace
                | LexKind::KwCase
                | LexKind::KwDefault
                | LexKind::Eof
        ) {
            parser.values.push(stmt);
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild { stmt }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::ParseList));
        return Ok(());
    }
    if kind == LexKind::KwGo || kind == LexKind::KwDefer {
        let node_kind = if kind == LexKind::KwGo {
            NodeKind::GoStatement
        } else {
            NodeKind::DeferStatement
        };
        let stmt = parser.alloc_node(node_kind, kw.start, kw.end);
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::FinishSingleChild { stmt }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    if kind == LexKind::KwFallthrough {
        let stmt = parser.alloc_node(NodeKind::FallthroughStatement, kw.start, kw.end);
        parser.values.push(stmt);
        return Ok(());
    }
    if kind == LexKind::KwBreak || kind == LexKind::KwContinue {
        let node_kind = if kind == LexKind::KwBreak {
            NodeKind::BreakStatement
        } else {
            NodeKind::ContinueStatement
        };
        let stmt = parser.alloc_node(node_kind, kw.start, kw.end);
        if parser.cur().kind == LexKind::Ident {
            let lbl = parser.bump();
            let name = parser.alloc_node(NodeKind::LabelName, lbl.start, lbl.end);
            parser.append_final_child(stmt, GoDraftNodeId::NONE, name, Field::None);
        }
        parser.values.push(stmt);
        return Ok(());
    }
    let lbl = parser.expect(LexKind::Ident)?;
    let stmt = parser.alloc_node(NodeKind::GotoStatement, kw.start, lbl.end);
    let name = parser.alloc_node(NodeKind::LabelName, lbl.start, lbl.end);
    parser.append_final_child(stmt, GoDraftNodeId::NONE, name, Field::None);
    parser.values.push(stmt);
    Ok(())
}

/// Start parsing a simple statement (`expr`, `inc`, `dec`, `send`, `assign`, `short_var`).
pub(super) fn start_simple_stmt(parser: &mut GoParserState<'_, '_>) {
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::SimpleAfterFirst {
            lhs_list: GoDraftNodeId::NONE,
            lhs_last: GoDraftNodeId::NONE,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
}

/// Start parsing `if [init;] cond { ... } [else ...]`.
pub(super) fn start_if_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(LexKind::KwIf)?;
    let if_node = parser.alloc_node(NodeKind::IfStatement, kw.start, kw.end);
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest::HEADER;
    if parser.cur().kind == LexKind::Semi {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterCond {
                if_node,
                last_child: GoDraftNodeId::NONE,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterFirst {
            if_node,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
    Ok(())
}

/// Decide whether `if`'s first simple statement is `initializer;` or `condition`.
pub(super) fn step_if_after_first(
    parser: &mut GoParserState<'_, '_>,
    if_node: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let first = parser.pop_val()?;
    if parser.cur().kind == LexKind::Semi {
        parser.advance();
        let last = parser.append_child(if_node, GoDraftNodeId::NONE, first, Field::Initializer);
        parser
            .frames
            .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterCond {
                if_node,
                last_child: last,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    let cond = parser_simple_stmt::unwrap_expr_stmt(parser, first)?;
    let last = parser.append_child(if_node, GoDraftNodeId::NONE, cond, Field::Condition);
    parser.xnest = saved_xnest;
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::IfAfterConsequence {
            if_node,
            last_child: last,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::ParseBlock));
    Ok(())
}
