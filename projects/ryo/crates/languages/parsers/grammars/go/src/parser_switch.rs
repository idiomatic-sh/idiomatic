//! Iterative Go 1.24 `switch`, type-`switch`, and `select` statement parsing steps.

use crate::constants::{GO_ERR_SELECT_RECV, GO_ERR_SWITCH_CASE_FRAME, GO_ERR_SWITCH_FRAME};
use crate::parser_frames::{GoParseFrame, GoTypeFrame};
use crate::parser_simple_stmt;
use crate::parser_state::GoParserState;
use crate::parser_stmt_frames::{
    GoExprFrame, GoStmtFrame, GoStmtListStop, GoSwitchBodyFlavor, GoSwitchFrame, GoSwitchGuardCtx,
};
use crate::schema::{ExprNest, GoDraftNodeId, GoPrec, GoSyntaxMsg, GoTokPos};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{ParseError, SourceOffset};

/// Dispatch one `switch`/`select` [`GoSwitchFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoSwitchFrame,
) -> Result<(), ParseError> {
    match frame {
        GoSwitchFrame::ExprAfterFirst {
            switch_node,
            saved_xnest,
        } => step_expr_switch_after_first(parser, switch_node, saved_xnest),
        GoSwitchFrame::ExprAfterVal {
            switch_node,
            last_child,
            saved_xnest,
        } => {
            let val = parser.pop_val()?;
            let next_last = parser.append_child(switch_node, last_child, val, GoField::Value);
            parser.xnest = saved_xnest;
            parser.expect_kind(GoLexKind::Lbrace)?;
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: next_last,
                    flavor: GoSwitchBodyFlavor::ExprSwitch,
                }));
            Ok(())
        }
        GoSwitchFrame::TypeAfterInit {
            switch_node,
            saved_xnest,
        } => {
            let init = parser.pop_val()?;
            let last =
                parser.append_child(switch_node, GoDraftNodeId::NONE, init, GoField::Initializer);
            parser.expect_kind(GoLexKind::Semi)?;
            start_type_switch_guard(parser, switch_node, last, saved_xnest);
            Ok(())
        }
        GoSwitchFrame::TypeAfterVal {
            switch_node,
            last_child,
            saved_xnest,
            saved_guard,
        } => {
            let val = parser.pop_val()?;
            parser.guard_ctx = saved_guard;
            let next_last = parser.append_child(switch_node, last_child, val, GoField::Value);
            parser.expect_kind(GoLexKind::Period)?;
            parser.expect_kind(GoLexKind::Lparen)?;
            parser.expect_kind(GoLexKind::KwType)?;
            parser.expect_kind(GoLexKind::Rparen)?;
            parser.xnest = saved_xnest;
            parser.expect_kind(GoLexKind::Lbrace)?;
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: next_last,
                    flavor: GoSwitchBodyFlavor::TypeSwitch,
                }));
            Ok(())
        }
        GoSwitchFrame::CaseNext {
            switch_node,
            last_child,
            flavor,
        } => step_switch_case_next(parser, switch_node, last_child, flavor),
        GoSwitchFrame::ExprCaseAfterVal { .. }
        | GoSwitchFrame::TypeCaseNextType { .. }
        | GoSwitchFrame::TypeCaseAfterType { .. } => step_expr_or_type_case(parser, frame),
        GoSwitchFrame::CommCaseAfterFirst {
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        } => step_comm_case_after_first(
            parser,
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        ),
        GoSwitchFrame::CommCaseAfterRhs { .. } | GoSwitchFrame::CaseFinishBody { .. } => {
            step_comm_or_finish_case(parser, frame)
        }
    }
}

/// Start parsing `switch` (disambiguating `ExpressionSwitchStatement` vs `TypeSwitchStatement`).
pub(crate) fn start_switch_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwSwitch)?;
    if is_type_switch_header(parser) == GoFlag::Yes {
        let switch_node = parser.alloc_node(GoNodeKind::TypeSwitchStatement, kw.start, kw.end);
        let saved_xnest = parser.xnest;
        parser.xnest = ExprNest::HEADER;
        if type_switch_has_init(parser) == GoFlag::Yes {
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::TypeAfterInit {
                    switch_node,
                    saved_xnest,
                }));
            parser
                .frames
                .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
            return Ok(());
        }
        start_type_switch_guard(parser, switch_node, GoDraftNodeId::NONE, saved_xnest);
        return Ok(());
    }
    let switch_node = parser.alloc_node(GoNodeKind::ExpressionSwitchStatement, kw.start, kw.end);
    if parser.cur().kind == GoLexKind::Lbrace {
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                switch_node,
                last_child: GoDraftNodeId::NONE,
                flavor: GoSwitchBodyFlavor::ExprSwitch,
            }));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = ExprNest::HEADER;
    if parser.cur().kind == GoLexKind::Semi {
        parser.advance();
        if parser.cur().kind == GoLexKind::Lbrace {
            parser.xnest = saved_xnest;
            parser.advance();
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: GoDraftNodeId::NONE,
                    flavor: GoSwitchBodyFlavor::ExprSwitch,
                }));
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::ExprAfterVal {
                switch_node,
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
        .push(GoParseFrame::Switch(GoSwitchFrame::ExprAfterFirst {
            switch_node,
            saved_xnest,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::ParseSimpleStmt));
    Ok(())
}

/// Start parsing `select { ... }`.
pub(crate) fn start_select_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwSelect)?;
    let switch_node = parser.alloc_node(GoNodeKind::SelectStatement, kw.start, kw.end);
    parser.expect_kind(GoLexKind::Lbrace)?;
    parser
        .frames
        .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
            switch_node,
            last_child: GoDraftNodeId::NONE,
            flavor: GoSwitchBodyFlavor::Select,
        }));
    Ok(())
}

/// Whether `{` at `idx` belongs to an embedded type/func/composite literal inside a `switch` header.
pub(super) fn is_embedded_header_lbrace(
    parser: &mut GoParserState<'_, '_>,
    idx: GoTokPos,
) -> GoFlag {
    let prev = idx
        .0
        .checked_sub(1_usize)
        .and_then(|pos| parser.tokens.get(pos))
        .map(|tok| tok.kind);
    if !matches!(
        prev,
        Some(GoLexKind::KwStruct | GoLexKind::KwInterface | GoLexKind::Rparen | GoLexKind::Rbrack)
    ) {
        return GoFlag::No;
    }
    let close = parser.find_matching_delim(idx);
    let after = parser.token_kind_at(close.add_one());
    if matches!(
        after,
        GoLexKind::Semi | GoLexKind::AsiSemi | GoLexKind::Rbrace | GoLexKind::Eof
    ) {
        GoFlag::No
    } else {
        GoFlag::Yes
    }
}

/// Scan current `switch` header up to top-level `{` to check for `.(type)` using O(1) delimiter jumps.
pub(super) fn is_type_switch_header(parser: &mut GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx.0) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == GoLexKind::Eof {
            return GoFlag::No;
        }
        if tok.kind == GoLexKind::Lbrace {
            if is_embedded_header_lbrace(parser, idx) == GoFlag::Yes {
                let paired = parser.find_matching_delim(idx);
                idx = GoTokPos(paired.0.max(idx.0)).add_one();
                continue;
            }
            return GoFlag::No;
        }
        if tok.kind == GoLexKind::Period
            && parser.tokens.get(idx.add_one().0).map(|item| item.kind) == Some(GoLexKind::Lparen)
            && parser.tokens.get(idx.add_two().0).map(|item| item.kind) == Some(GoLexKind::KwType)
            && parser.tokens.get(idx.add_three().0).map(|item| item.kind) == Some(GoLexKind::Rparen)
        {
            return GoFlag::Yes;
        }
        if matches!(tok.kind, GoLexKind::Lparen | GoLexKind::Lbrack) {
            let paired = parser.find_matching_delim(idx);
            idx = GoTokPos(paired.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    GoFlag::No
}

/// Check whether a type-switch header contains a top-level `;` initializer before `{` using O(1) jumps.
pub(super) fn type_switch_has_init(parser: &mut GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx.0) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == GoLexKind::Eof {
            return GoFlag::No;
        }
        if tok.kind == GoLexKind::Semi {
            return GoFlag::Yes;
        }
        if tok.kind == GoLexKind::Lbrace {
            if is_embedded_header_lbrace(parser, idx) == GoFlag::Yes {
                let paired = parser.find_matching_delim(idx);
                idx = GoTokPos(paired.0.max(idx.0)).add_one();
                continue;
            }
            return GoFlag::No;
        }
        if matches!(tok.kind, GoLexKind::Lparen | GoLexKind::Lbrack) {
            let paired = parser.find_matching_delim(idx);
            idx = GoTokPos(paired.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    GoFlag::No
}

/// Dispatch `ExpressionCase` and `TypeCase` [`GoSwitchFrame`] variants.
pub(super) fn step_expr_or_type_case(
    parser: &mut GoParserState<'_, '_>,
    frame: GoSwitchFrame,
) -> Result<(), ParseError> {
    match frame {
        GoSwitchFrame::ExprCaseAfterVal {
            case_node,
            switch_node,
            switch_last,
        } => {
            let vals = parser.pop_val()?;
            let clast = parser.append_child(case_node, GoDraftNodeId::NONE, vals, GoField::Value);
            let colon = parser.expect(GoLexKind::Colon)?;
            parser.set_end(case_node, colon.end);
            start_case_body(
                parser,
                case_node,
                clast,
                switch_node,
                switch_last,
                GoSwitchBodyFlavor::ExprSwitch,
            );
            Ok(())
        }
        GoSwitchFrame::TypeCaseNextType {
            case_node,
            last_child,
            switch_node,
            switch_last,
        } => {
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseAfterType {
                    case_node,
                    last_child,
                    switch_node,
                    switch_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Type(GoTypeFrame::ParseType));
            Ok(())
        }
        GoSwitchFrame::TypeCaseAfterType {
            case_node,
            last_child,
            switch_node,
            switch_last,
        } => {
            let ty = parser.pop_val()?;
            let next_last = parser.append_child(case_node, last_child, ty, GoField::Type);
            if parser.cur().kind == GoLexKind::Comma {
                parser.advance();
                parser
                    .frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseNextType {
                        case_node,
                        last_child: next_last,
                        switch_node,
                        switch_last,
                    }));
                return Ok(());
            }
            let colon = parser.expect(GoLexKind::Colon)?;
            parser.set_end(case_node, colon.end);
            start_case_body(
                parser,
                case_node,
                next_last,
                switch_node,
                switch_last,
                GoSwitchBodyFlavor::TypeSwitch,
            );
            Ok(())
        }
        GoSwitchFrame::ExprAfterFirst { .. }
        | GoSwitchFrame::ExprAfterVal { .. }
        | GoSwitchFrame::TypeAfterInit { .. }
        | GoSwitchFrame::TypeAfterVal { .. }
        | GoSwitchFrame::CaseNext { .. }
        | GoSwitchFrame::CommCaseAfterFirst { .. }
        | GoSwitchFrame::CommCaseAfterRhs { .. }
        | GoSwitchFrame::CaseFinishBody { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_SWITCH_FRAME)))
        }
    }
}

/// Dispatch `CommunicationCase` and `CaseFinishBody` [`GoSwitchFrame`] variants.
pub(super) fn step_comm_or_finish_case(
    parser: &mut GoParserState<'_, '_>,
    frame: GoSwitchFrame,
) -> Result<(), ParseError> {
    match frame {
        GoSwitchFrame::CommCaseAfterFirst {
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        } => step_comm_case_after_first(
            parser,
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        ),
        GoSwitchFrame::CommCaseAfterRhs {
            case_node,
            comm,
            comm_last,
            rhs_role,
            switch_node,
            switch_last,
        } => {
            let rhs = parser.pop_val()?;
            parser.append_final_child(comm, comm_last, rhs, rhs_role);
            let clast =
                parser.append_child(case_node, GoDraftNodeId::NONE, comm, GoField::Communication);
            let colon = parser.expect(GoLexKind::Colon)?;
            parser.set_end(case_node, colon.end);
            start_case_body(
                parser,
                case_node,
                clast,
                switch_node,
                switch_last,
                GoSwitchBodyFlavor::Select,
            );
            Ok(())
        }
        GoSwitchFrame::CaseFinishBody {
            case_node,
            last_child,
            stmt_list,
            switch_node,
            switch_last,
            flavor,
        } => {
            parser.append_final_child(case_node, last_child, stmt_list, GoField::None);
            let next_switch_last =
                parser.append_child(switch_node, switch_last, case_node, GoField::None);
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: next_switch_last,
                    flavor,
                }));
            Ok(())
        }
        GoSwitchFrame::ExprAfterFirst { .. }
        | GoSwitchFrame::ExprAfterVal { .. }
        | GoSwitchFrame::TypeAfterInit { .. }
        | GoSwitchFrame::TypeAfterVal { .. }
        | GoSwitchFrame::CaseNext { .. }
        | GoSwitchFrame::ExprCaseAfterVal { .. }
        | GoSwitchFrame::TypeCaseNextType { .. }
        | GoSwitchFrame::TypeCaseAfterType { .. } => {
            Err(parser.err_here(GoSyntaxMsg(GO_ERR_SWITCH_CASE_FRAME)))
        }
    }
}

/// Start parsing the `TypeSwitchGuard` (`[id :=] expr.(type)`).
pub(super) fn start_type_switch_guard(
    parser: &mut GoParserState<'_, '_>,
    switch_node: GoDraftNodeId,
    mut last_child: GoDraftNodeId,
    saved_xnest: ExprNest,
) {
    if parser.cur().kind == GoLexKind::Ident
        && parser.peek(GoTokPos(1_usize)).kind == GoLexKind::Define
    {
        let id_tok = parser.bump();
        parser.advance();
        let expr_list = parser.alloc_node(GoNodeKind::ExpressionList, id_tok.start, id_tok.end);
        let id_node = parser.alloc_node(GoNodeKind::Identifier, id_tok.start, id_tok.end);
        parser.append_final_child(expr_list, GoDraftNodeId::NONE, id_node, GoField::None);
        last_child = parser.append_child(switch_node, last_child, expr_list, GoField::Alias);
    }
    let saved_guard = parser.guard_ctx;
    parser.guard_ctx = GoSwitchGuardCtx::TypeSwitchGuard;
    parser
        .frames
        .push(GoParseFrame::Switch(GoSwitchFrame::TypeAfterVal {
            switch_node,
            last_child,
            saved_xnest,
            saved_guard,
        }));
    parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
        min_prec: GoPrec::MIN,
    }));
}

/// Handle `ExpressionSwitchStatement` after its first simple statement.
pub(super) fn step_expr_switch_after_first(
    parser: &mut GoParserState<'_, '_>,
    switch_node: GoDraftNodeId,
    saved_xnest: ExprNest,
) -> Result<(), ParseError> {
    let first = parser.pop_val()?;
    if parser.cur().kind == GoLexKind::Semi {
        parser.advance();
        let last = parser.append_child(
            switch_node,
            GoDraftNodeId::NONE,
            first,
            GoField::Initializer,
        );
        if parser.cur().kind == GoLexKind::Lbrace {
            parser.xnest = saved_xnest;
            parser.advance();
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: last,
                    flavor: GoSwitchBodyFlavor::ExprSwitch,
                }));
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::ExprAfterVal {
                switch_node,
                last_child: last,
                saved_xnest,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    let val = parser_simple_stmt::unwrap_expr_stmt(parser, first)?;
    let last = parser.append_child(switch_node, GoDraftNodeId::NONE, val, GoField::Value);
    parser.xnest = saved_xnest;
    parser.expect_kind(GoLexKind::Lbrace)?;
    parser
        .frames
        .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
            switch_node,
            last_child: last,
            flavor: GoSwitchBodyFlavor::ExprSwitch,
        }));
    Ok(())
}

/// Parse next `case` or `default` clause inside `switch` or `select`.
pub(super) fn step_switch_case_next(
    parser: &mut GoParserState<'_, '_>,
    switch_node: GoDraftNodeId,
    switch_last: GoDraftNodeId,
    flavor: GoSwitchBodyFlavor,
) -> Result<(), ParseError> {
    parser.skip_asi_semis();
    if parser.cur().kind == GoLexKind::Rbrace {
        let rb = parser.bump();
        parser.set_end(switch_node, rb.end);
        parser.values.push(switch_node);
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::KwDefault {
        let kw = parser.bump();
        let colon = parser.expect(GoLexKind::Colon)?;
        let case_node = parser.alloc_node(GoNodeKind::DefaultCase, kw.start, colon.end);
        start_case_body(
            parser,
            case_node,
            GoDraftNodeId::NONE,
            switch_node,
            switch_last,
            flavor,
        );
        return Ok(());
    }
    let kw = parser.expect(GoLexKind::KwCase)?;
    match flavor {
        GoSwitchBodyFlavor::ExprSwitch => {
            let case_node = parser.alloc_node(GoNodeKind::ExpressionCase, kw.start, kw.end);
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::ExprCaseAfterVal {
                    case_node,
                    switch_node,
                    switch_last,
                }));
            parser
                .frames
                .push(GoParseFrame::Expr(GoExprFrame::ParseList));
            Ok(())
        }
        GoSwitchBodyFlavor::TypeSwitch => {
            let case_node = parser.alloc_node(GoNodeKind::TypeCase, kw.start, kw.end);
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseNextType {
                    case_node,
                    last_child: GoDraftNodeId::NONE,
                    switch_node,
                    switch_last,
                }));
            Ok(())
        }
        GoSwitchBodyFlavor::Select => {
            let case_node = parser.alloc_node(GoNodeKind::CommunicationCase, kw.start, kw.end);
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterFirst {
                    case_node,
                    lhs_list: GoDraftNodeId::NONE,
                    lhs_last: GoDraftNodeId::NONE,
                    switch_node,
                    switch_last,
                }));
            parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
                min_prec: GoPrec::MIN,
            }));
            Ok(())
        }
    }
}

/// Handle `CommunicationCase` after its first expression.
pub(super) fn step_comm_case_after_first(
    parser: &mut GoParserState<'_, '_>,
    case_node: GoDraftNodeId,
    mut lhs_list: GoDraftNodeId,
    mut lhs_last: GoDraftNodeId,
    switch_node: GoDraftNodeId,
    switch_last: GoDraftNodeId,
) -> Result<(), ParseError> {
    let item = parser.pop_val()?;
    let item_start = parser.draft_start_or(item, SourceOffset::ZERO);
    if parser.cur().kind == GoLexKind::Comma {
        if lhs_list == GoDraftNodeId::NONE {
            lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, item_start, item_start);
        }
        lhs_last = parser.append_child(lhs_list, lhs_last, item, GoField::None);
        parser.advance();
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterFirst {
                case_node,
                lhs_list,
                lhs_last,
                switch_node,
                switch_last,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    if parser.cur().kind == GoLexKind::Arrow && lhs_list == GoDraftNodeId::NONE {
        parser.advance();
        let send = parser.alloc_node(GoNodeKind::SendStatement, item_start, item_start);
        let slast = parser.append_child(send, GoDraftNodeId::NONE, item, GoField::Channel);
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterRhs {
                case_node,
                comm: send,
                comm_last: slast,
                rhs_role: GoField::Value,
                switch_node,
                switch_last,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    if matches!(parser.cur().kind, GoLexKind::Assign | GoLexKind::Define) {
        parser.advance();
        if lhs_list == GoDraftNodeId::NONE {
            lhs_list = parser.alloc_node(GoNodeKind::ExpressionList, item_start, item_start);
        }
        parser.append_final_child(lhs_list, lhs_last, item, GoField::None);
        let recv_start = parser.draft_start_or(lhs_list, item_start);
        let recv = parser.alloc_node(GoNodeKind::ReceiveStatement, recv_start, recv_start);
        let rlast = parser.append_child(recv, GoDraftNodeId::NONE, lhs_list, GoField::Left);
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterRhs {
                case_node,
                comm: recv,
                comm_last: rlast,
                rhs_role: GoField::Right,
                switch_node,
                switch_last,
            }));
        parser.frames.push(GoParseFrame::Expr(GoExprFrame::Parse {
            min_prec: GoPrec::MIN,
        }));
        return Ok(());
    }
    if lhs_list != GoDraftNodeId::NONE {
        return Err(parser.err_here(GoSyntaxMsg(GO_ERR_SELECT_RECV)));
    }
    let item_end = parser.draft_end_or(item, item_start);
    let recv = parser.alloc_node(GoNodeKind::ReceiveStatement, item_start, item_end);
    parser.append_final_child(recv, GoDraftNodeId::NONE, item, GoField::Right);
    let clast = parser.append_child(case_node, GoDraftNodeId::NONE, recv, GoField::Communication);
    let colon = parser.expect(GoLexKind::Colon)?;
    parser.set_end(case_node, colon.end);
    start_case_body(
        parser,
        case_node,
        clast,
        switch_node,
        switch_last,
        GoSwitchBodyFlavor::Select,
    );
    Ok(())
}

/// Start optional `StatementList` inside a `case` or `default` clause (omitted when empty).
pub(super) fn start_case_body(
    parser: &mut GoParserState<'_, '_>,
    case_node: GoDraftNodeId,
    last_child: GoDraftNodeId,
    switch_node: GoDraftNodeId,
    switch_last: GoDraftNodeId,
    flavor: GoSwitchBodyFlavor,
) {
    parser.skip_asi_semis();
    if parser_simple_stmt::is_stmt_list_stop(parser.cur().kind, GoStmtListStop::CaseOrRbrace)
        == GoFlag::Yes
    {
        let next_switch_last =
            parser.append_child(switch_node, switch_last, case_node, GoField::None);
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                switch_node,
                last_child: next_switch_last,
                flavor,
            }));
        return;
    }
    let list_start = parser.cur().start;
    let stmt_list = parser.alloc_node(GoNodeKind::StatementList, list_start, list_start);
    parser
        .frames
        .push(GoParseFrame::Switch(GoSwitchFrame::CaseFinishBody {
            case_node,
            last_child,
            stmt_list,
            switch_node,
            switch_last,
            flavor,
        }));
    parser
        .frames
        .push(GoParseFrame::Stmt(GoStmtFrame::StmtListNext {
            list: stmt_list,
            last_child: GoDraftNodeId::NONE,
            stop: GoStmtListStop::CaseOrRbrace,
        }));
}
