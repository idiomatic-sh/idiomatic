//! Iterative Go 1.24 `switch`, type-`switch`, and `select` statement parsing steps.

use crate::parser_frames::{
    GoExprFrame, GoParseFrame, GoStmtFrame, GoStmtListStop, GoSwitchBodyFlavor, GoSwitchFrame,
    GoSwitchGuardCtx, GoTypeFrame,
};
use crate::parser_state::GoParserState;
use crate::parser_stmt;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NO_NODE, ParseError};

/// Dispatch one `switch`/`select` [`GoSwitchFrame`] step.
pub(crate) fn step(
    parser: &mut GoParserState<'_, '_>,
    frame: GoSwitchFrame,
) -> Result<(), ParseError> {
    match frame {
        GoSwitchFrame::ExprAfterFirst {
            switch_node,
            saved_xnest,
        } => parser.step_expr_switch_after_first(switch_node, saved_xnest),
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
            let last = parser.append_child(switch_node, NO_NODE, init, GoField::Initializer);
            parser.expect_kind(GoLexKind::Semi)?;
            parser.start_type_switch_guard(switch_node, last, saved_xnest);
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
        } => parser.step_switch_case_next(switch_node, last_child, flavor),
        GoSwitchFrame::ExprCaseAfterVal { .. }
        | GoSwitchFrame::TypeCaseNextType { .. }
        | GoSwitchFrame::TypeCaseAfterType { .. } => parser.step_expr_or_type_case(frame),
        GoSwitchFrame::CommCaseAfterFirst {
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        } => parser.step_comm_case_after_first(
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        ),
        GoSwitchFrame::CommCaseAfterRhs { .. } | GoSwitchFrame::CaseFinishBody { .. } => {
            parser.step_comm_or_finish_case(frame)
        }
    }
}

/// Start parsing `switch` (disambiguating `ExpressionSwitchStatement` vs `TypeSwitchStatement`).
pub(crate) fn start_switch_stmt(parser: &mut GoParserState<'_, '_>) -> Result<(), ParseError> {
    let kw = parser.expect(GoLexKind::KwSwitch)?;
    let kw_start = u32::from(kw.start);
    let kw_end = u32::from(kw.end);
    if is_type_switch_header(parser) == GoFlag::Yes {
        let switch_node = parser.alloc_node(GoNodeKind::TypeSwitchStatement, kw_start, kw_end);
        let saved_xnest = parser.xnest;
        parser.xnest = -1_i32;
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
        parser.start_type_switch_guard(switch_node, NO_NODE, saved_xnest);
        return Ok(());
    }
    let switch_node = parser.alloc_node(GoNodeKind::ExpressionSwitchStatement, kw_start, kw_end);
    if parser.cur().kind == GoLexKind::Lbrace {
        parser.pos = parser.pos.saturating_add(1_usize);
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                switch_node,
                last_child: NO_NODE,
                flavor: GoSwitchBodyFlavor::ExprSwitch,
            }));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = -1_i32;
    if parser.cur().kind == GoLexKind::Semi {
        parser.pos = parser.pos.saturating_add(1_usize);
        if parser.cur().kind == GoLexKind::Lbrace {
            parser.xnest = saved_xnest;
            parser.pos = parser.pos.saturating_add(1_usize);
            parser
                .frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: NO_NODE,
                    flavor: GoSwitchBodyFlavor::ExprSwitch,
                }));
            return Ok(());
        }
        parser
            .frames
            .push(GoParseFrame::Switch(GoSwitchFrame::ExprAfterVal {
                switch_node,
                last_child: NO_NODE,
                saved_xnest,
            }));
        parser
            .frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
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
    let switch_node = parser.alloc_node(
        GoNodeKind::SelectStatement,
        u32::from(kw.start),
        u32::from(kw.end),
    );
    parser.expect_kind(GoLexKind::Lbrace)?;
    parser
        .frames
        .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
            switch_node,
            last_child: NO_NODE,
            flavor: GoSwitchBodyFlavor::Select,
        }));
    Ok(())
}

/// Whether `{` at `idx` belongs to an embedded type/func/composite literal inside a `switch` header.
fn is_embedded_header_lbrace(parser: &GoParserState<'_, '_>, idx: usize) -> GoFlag {
    let prev = idx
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
    let after = parser.token_kind_at(close.saturating_add(1_usize));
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
fn is_type_switch_header(parser: &GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == GoLexKind::Eof {
            return GoFlag::No;
        }
        if tok.kind == GoLexKind::Lbrace {
            if is_embedded_header_lbrace(parser, idx) == GoFlag::Yes {
                let paired = parser.find_matching_delim(idx);
                idx = paired.max(idx).saturating_add(1_usize);
                continue;
            }
            return GoFlag::No;
        }
        if tok.kind == GoLexKind::Period
            && parser
                .tokens
                .get(idx.saturating_add(1_usize))
                .map(|item| item.kind)
                == Some(GoLexKind::Lparen)
            && parser
                .tokens
                .get(idx.saturating_add(2_usize))
                .map(|item| item.kind)
                == Some(GoLexKind::KwType)
            && parser
                .tokens
                .get(idx.saturating_add(3_usize))
                .map(|item| item.kind)
                == Some(GoLexKind::Rparen)
        {
            return GoFlag::Yes;
        }
        if matches!(tok.kind, GoLexKind::Lparen | GoLexKind::Lbrack) {
            let paired = parser.find_matching_delim(idx);
            idx = paired.max(idx).saturating_add(1_usize);
        } else {
            idx = idx.saturating_add(1_usize);
        }
    }
    GoFlag::No
}

/// Check whether a type-switch header contains a top-level `;` initializer before `{` using O(1) jumps.
fn type_switch_has_init(parser: &GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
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
                idx = paired.max(idx).saturating_add(1_usize);
                continue;
            }
            return GoFlag::No;
        }
        if matches!(tok.kind, GoLexKind::Lparen | GoLexKind::Lbrack) {
            let paired = parser.find_matching_delim(idx);
            idx = paired.max(idx).saturating_add(1_usize);
        } else {
            idx = idx.saturating_add(1_usize);
        }
    }
    GoFlag::No
}

/// Internal switch/select step operations implemented directly on [`GoParserState`].
trait GoSwitchStep {
    /// Dispatch `ExpressionCase` and `TypeCase` [`GoSwitchFrame`] variants.
    fn step_expr_or_type_case(&mut self, frame: GoSwitchFrame) -> Result<(), ParseError>;
    /// Dispatch `CommunicationCase` and `CaseFinishBody` [`GoSwitchFrame`] variants.
    fn step_comm_or_finish_case(&mut self, frame: GoSwitchFrame) -> Result<(), ParseError>;
    /// Start parsing the `TypeSwitchGuard` (`[id :=] expr.(type)`).
    fn start_type_switch_guard(&mut self, switch_node: u32, last_child: u32, saved_xnest: i32);
    /// Handle `ExpressionSwitchStatement` after its first simple statement.
    fn step_expr_switch_after_first(
        &mut self,
        switch_node: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError>;
    /// Parse next `case` or `default` clause inside `switch` or `select`.
    fn step_switch_case_next(
        &mut self,
        switch_node: u32,
        switch_last: u32,
        flavor: GoSwitchBodyFlavor,
    ) -> Result<(), ParseError>;
    /// Handle `CommunicationCase` after its first expression.
    fn step_comm_case_after_first(
        &mut self,
        case_node: u32,
        lhs_list: u32,
        lhs_last: u32,
        switch_node: u32,
        switch_last: u32,
    ) -> Result<(), ParseError>;
    /// Start optional `StatementList` inside a `case` or `default` clause (omitted when empty).
    fn start_case_body(
        &mut self,
        case_node: u32,
        last_child: u32,
        switch_node: u32,
        switch_last: u32,
        flavor: GoSwitchBodyFlavor,
    );
}

impl GoSwitchStep for GoParserState<'_, '_> {
    fn step_expr_or_type_case(&mut self, frame: GoSwitchFrame) -> Result<(), ParseError> {
        match frame {
            GoSwitchFrame::ExprCaseAfterVal {
                case_node,
                switch_node,
                switch_last,
            } => {
                let vals = self.pop_val()?;
                let clast = self.append_child(case_node, NO_NODE, vals, GoField::Value);
                let colon = self.expect(GoLexKind::Colon)?;
                self.set_end(case_node, u32::from(colon.end));
                self.start_case_body(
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
                self.frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseAfterType {
                        case_node,
                        last_child,
                        switch_node,
                        switch_last,
                    }));
                self.frames.push(GoParseFrame::Type(GoTypeFrame::ParseType));
                Ok(())
            }
            GoSwitchFrame::TypeCaseAfterType {
                case_node,
                last_child,
                switch_node,
                switch_last,
            } => {
                let ty = self.pop_val()?;
                let next_last = self.append_child(case_node, last_child, ty, GoField::Type);
                if self.cur().kind == GoLexKind::Comma {
                    self.pos = self.pos.saturating_add(1_usize);
                    self.frames
                        .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseNextType {
                            case_node,
                            last_child: next_last,
                            switch_node,
                            switch_last,
                        }));
                    return Ok(());
                }
                let colon = self.expect(GoLexKind::Colon)?;
                self.set_end(case_node, u32::from(colon.end));
                self.start_case_body(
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
            | GoSwitchFrame::CaseFinishBody { .. } => Err(self.err_here("unexpected switch frame")),
        }
    }

    fn step_comm_or_finish_case(&mut self, frame: GoSwitchFrame) -> Result<(), ParseError> {
        match frame {
            GoSwitchFrame::CommCaseAfterFirst {
                case_node,
                lhs_list,
                lhs_last,
                switch_node,
                switch_last,
            } => self.step_comm_case_after_first(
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
                let rhs = self.pop_val()?;
                self.append_final_child(comm, comm_last, rhs, rhs_role);
                let clast = self.append_child(case_node, NO_NODE, comm, GoField::Communication);
                let colon = self.expect(GoLexKind::Colon)?;
                self.set_end(case_node, u32::from(colon.end));
                self.start_case_body(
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
                self.append_final_child(case_node, last_child, stmt_list, GoField::None);
                let next_switch_last =
                    self.append_child(switch_node, switch_last, case_node, GoField::None);
                self.frames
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
                Err(self.err_here("unexpected switch case frame"))
            }
        }
    }

    fn start_type_switch_guard(&mut self, switch_node: u32, mut last_child: u32, saved_xnest: i32) {
        if self.cur().kind == GoLexKind::Ident && self.peek(1_usize).kind == GoLexKind::Define {
            let id_tok = self.bump();
            self.pos = self.pos.saturating_add(1_usize);
            let expr_list = self.alloc_node(
                GoNodeKind::ExpressionList,
                u32::from(id_tok.start),
                u32::from(id_tok.end),
            );
            let id_node = self.alloc_node(
                GoNodeKind::Identifier,
                u32::from(id_tok.start),
                u32::from(id_tok.end),
            );
            self.append_final_child(expr_list, NO_NODE, id_node, GoField::None);
            last_child = self.append_child(switch_node, last_child, expr_list, GoField::Alias);
        }
        let saved_guard = self.guard_ctx;
        self.guard_ctx = GoSwitchGuardCtx::TypeSwitchGuard;
        self.frames
            .push(GoParseFrame::Switch(GoSwitchFrame::TypeAfterVal {
                switch_node,
                last_child,
                saved_xnest,
                saved_guard,
            }));
        self.frames
            .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
    }

    fn step_expr_switch_after_first(
        &mut self,
        switch_node: u32,
        saved_xnest: i32,
    ) -> Result<(), ParseError> {
        let first = self.pop_val()?;
        if self.cur().kind == GoLexKind::Semi {
            self.pos = self.pos.saturating_add(1_usize);
            let last = self.append_child(switch_node, NO_NODE, first, GoField::Initializer);
            if self.cur().kind == GoLexKind::Lbrace {
                self.xnest = saved_xnest;
                self.pos = self.pos.saturating_add(1_usize);
                self.frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                        switch_node,
                        last_child: last,
                        flavor: GoSwitchBodyFlavor::ExprSwitch,
                    }));
                return Ok(());
            }
            self.frames
                .push(GoParseFrame::Switch(GoSwitchFrame::ExprAfterVal {
                    switch_node,
                    last_child: last,
                    saved_xnest,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        let val = parser_stmt::unwrap_expr_stmt(self, first)?;
        let last = self.append_child(switch_node, NO_NODE, val, GoField::Value);
        self.xnest = saved_xnest;
        self.expect_kind(GoLexKind::Lbrace)?;
        self.frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                switch_node,
                last_child: last,
                flavor: GoSwitchBodyFlavor::ExprSwitch,
            }));
        Ok(())
    }

    fn step_switch_case_next(
        &mut self,
        switch_node: u32,
        switch_last: u32,
        flavor: GoSwitchBodyFlavor,
    ) -> Result<(), ParseError> {
        self.skip_asi_semis();
        if self.cur().kind == GoLexKind::Rbrace {
            let rb = self.bump();
            self.set_end(switch_node, u32::from(rb.end));
            self.values.push(switch_node);
            return Ok(());
        }
        if self.cur().kind == GoLexKind::KwDefault {
            let kw = self.bump();
            let colon = self.expect(GoLexKind::Colon)?;
            let case_node = self.alloc_node(
                GoNodeKind::DefaultCase,
                u32::from(kw.start),
                u32::from(colon.end),
            );
            self.start_case_body(case_node, NO_NODE, switch_node, switch_last, flavor);
            return Ok(());
        }
        let kw = self.expect(GoLexKind::KwCase)?;
        let kw_start = u32::from(kw.start);
        let kw_end = u32::from(kw.end);
        match flavor {
            GoSwitchBodyFlavor::ExprSwitch => {
                let case_node = self.alloc_node(GoNodeKind::ExpressionCase, kw_start, kw_end);
                self.frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::ExprCaseAfterVal {
                        case_node,
                        switch_node,
                        switch_last,
                    }));
                self.frames.push(GoParseFrame::Expr(GoExprFrame::ParseList));
                Ok(())
            }
            GoSwitchBodyFlavor::TypeSwitch => {
                let case_node = self.alloc_node(GoNodeKind::TypeCase, kw_start, kw_end);
                self.frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::TypeCaseNextType {
                        case_node,
                        last_child: NO_NODE,
                        switch_node,
                        switch_last,
                    }));
                Ok(())
            }
            GoSwitchBodyFlavor::Select => {
                let case_node = self.alloc_node(GoNodeKind::CommunicationCase, kw_start, kw_end);
                self.frames
                    .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterFirst {
                        case_node,
                        lhs_list: NO_NODE,
                        lhs_last: NO_NODE,
                        switch_node,
                        switch_last,
                    }));
                self.frames
                    .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
                Ok(())
            }
        }
    }

    fn step_comm_case_after_first(
        &mut self,
        case_node: u32,
        mut lhs_list: u32,
        mut lhs_last: u32,
        switch_node: u32,
        switch_last: u32,
    ) -> Result<(), ParseError> {
        let item = self.pop_val()?;
        let item_start = self.draft_start_or(item, 0_u32);
        if self.cur().kind == GoLexKind::Comma {
            if lhs_list == NO_NODE {
                lhs_list = self.alloc_node(GoNodeKind::ExpressionList, item_start, item_start);
            }
            lhs_last = self.append_child(lhs_list, lhs_last, item, GoField::None);
            self.pos = self.pos.saturating_add(1_usize);
            self.frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterFirst {
                    case_node,
                    lhs_list,
                    lhs_last,
                    switch_node,
                    switch_last,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if self.cur().kind == GoLexKind::Arrow && lhs_list == NO_NODE {
            self.pos = self.pos.saturating_add(1_usize);
            let send = self.alloc_node(GoNodeKind::SendStatement, item_start, item_start);
            let slast = self.append_child(send, NO_NODE, item, GoField::Channel);
            self.frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterRhs {
                    case_node,
                    comm: send,
                    comm_last: slast,
                    rhs_role: GoField::Value,
                    switch_node,
                    switch_last,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if matches!(self.cur().kind, GoLexKind::Assign | GoLexKind::Define) {
            self.pos = self.pos.saturating_add(1_usize);
            if lhs_list == NO_NODE {
                lhs_list = self.alloc_node(GoNodeKind::ExpressionList, item_start, item_start);
            }
            self.append_final_child(lhs_list, lhs_last, item, GoField::None);
            let recv_start = self.draft_start_or(lhs_list, item_start);
            let recv = self.alloc_node(GoNodeKind::ReceiveStatement, recv_start, recv_start);
            let rlast = self.append_child(recv, NO_NODE, lhs_list, GoField::Left);
            self.frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CommCaseAfterRhs {
                    case_node,
                    comm: recv,
                    comm_last: rlast,
                    rhs_role: GoField::Right,
                    switch_node,
                    switch_last,
                }));
            self.frames
                .push(GoParseFrame::Expr(GoExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if lhs_list != NO_NODE {
            return Err(self.err_here("expected receive assignment in select case"));
        }
        let item_end = self.draft_end_or(item, item_start);
        let recv = self.alloc_node(GoNodeKind::ReceiveStatement, item_start, item_end);
        self.append_final_child(recv, NO_NODE, item, GoField::Right);
        let clast = self.append_child(case_node, NO_NODE, recv, GoField::Communication);
        let colon = self.expect(GoLexKind::Colon)?;
        self.set_end(case_node, u32::from(colon.end));
        self.start_case_body(
            case_node,
            clast,
            switch_node,
            switch_last,
            GoSwitchBodyFlavor::Select,
        );
        Ok(())
    }

    fn start_case_body(
        &mut self,
        case_node: u32,
        last_child: u32,
        switch_node: u32,
        switch_last: u32,
        flavor: GoSwitchBodyFlavor,
    ) {
        self.skip_asi_semis();
        if parser_stmt::is_stmt_list_stop(self.cur().kind, GoStmtListStop::CaseOrRbrace)
            == GoFlag::Yes
        {
            let next_switch_last =
                self.append_child(switch_node, switch_last, case_node, GoField::None);
            self.frames
                .push(GoParseFrame::Switch(GoSwitchFrame::CaseNext {
                    switch_node,
                    last_child: next_switch_last,
                    flavor,
                }));
            return;
        }
        let list_start = u32::from(self.cur().start);
        let stmt_list = self.alloc_node(GoNodeKind::StatementList, list_start, list_start);
        self.frames
            .push(GoParseFrame::Switch(GoSwitchFrame::CaseFinishBody {
                case_node,
                last_child,
                stmt_list,
                switch_node,
                switch_last,
                flavor,
            }));
        self.frames
            .push(GoParseFrame::Stmt(GoStmtFrame::StmtListNext {
                list: stmt_list,
                last_child: NO_NODE,
                stop: GoStmtListStop::CaseOrRbrace,
            }));
    }
}
