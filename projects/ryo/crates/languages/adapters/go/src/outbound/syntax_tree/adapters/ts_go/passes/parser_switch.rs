//! Iterative Go 1.24 `switch`, type-`switch`, and `select` statement parsing steps.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::LexKind;
use super::parser::GoParser;
use super::parser_frames::{
    ExprFrame, ParseFrame, StmtFrame, StmtListStop, SwitchBodyFlavor, SwitchFrame, SwitchGuardCtx,
};
use super::parser_stmt;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::{ByteSpan, Flag};

/// Dispatch one `switch`/`select` [`SwitchFrame`] step.
pub(super) fn step(parser: &mut GoParser<'_, '_>, frame: SwitchFrame) -> Result<(), ByteSpan> {
    match frame {
        SwitchFrame::ExprAfterFirst {
            switch_node,
            saved_xnest,
        } => SwitchPass(parser).step_expr_switch_after_first(switch_node, saved_xnest),
        SwitchFrame::ExprAfterVal {
            switch_node,
            mut last_child,
            saved_xnest,
        } => {
            let val = parser.pop_val()?;
            parser.append_child(switch_node, &mut last_child, val, Role::Value);
            parser.xnest = saved_xnest;
            parser.expect_kind(LexKind::Lbrace)?;
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                    switch_node,
                    last_child,
                    flavor: SwitchBodyFlavor::ExprSwitch,
                }));
            Ok(())
        }
        SwitchFrame::TypeAfterInit {
            switch_node,
            saved_xnest,
        } => {
            let init = parser.pop_val()?;
            let mut last = NONE_NODE;
            parser.append_child(switch_node, &mut last, init, Role::Initializer);
            parser.expect_kind(LexKind::Semi)?;
            SwitchPass(parser).start_type_switch_guard(switch_node, last, saved_xnest);
            Ok(())
        }
        SwitchFrame::TypeAfterVal {
            switch_node,
            mut last_child,
            saved_xnest,
            saved_guard,
        } => {
            let val = parser.pop_val()?;
            parser.guard_ctx = saved_guard;
            parser.append_child(switch_node, &mut last_child, val, Role::Value);
            parser.expect_kind(LexKind::Period)?;
            parser.expect_kind(LexKind::Lparen)?;
            parser.expect_kind(LexKind::KwType)?;
            parser.expect_kind(LexKind::Rparen)?;
            parser.xnest = saved_xnest;
            parser.expect_kind(LexKind::Lbrace)?;
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                    switch_node,
                    last_child,
                    flavor: SwitchBodyFlavor::TypeSwitch,
                }));
            Ok(())
        }
        SwitchFrame::CaseNext {
            switch_node,
            last_child,
            flavor,
        } => SwitchPass(parser).step_switch_case_next(switch_node, last_child, flavor),
        SwitchFrame::ExprCaseAfterVal { .. }
        | SwitchFrame::TypeCaseNextType { .. }
        | SwitchFrame::TypeCaseAfterType { .. } => SwitchPass(parser).step_expr_or_type_case(frame),
        SwitchFrame::CommCaseAfterFirst {
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        } => SwitchPass(parser).step_comm_case_after_first(
            case_node,
            lhs_list,
            lhs_last,
            switch_node,
            switch_last,
        ),
        SwitchFrame::CommCaseAfterRhs { .. } | SwitchFrame::CaseFinishBody { .. } => {
            SwitchPass(parser).step_comm_or_finish_case(frame)
        }
    }
}

/// Start parsing `switch` (disambiguating `ExpressionSwitchStatement` vs `TypeSwitchStatement`).
pub(super) fn start_switch_stmt(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kw = parser.expect(LexKind::KwSwitch)?;
    if is_type_switch_header(parser) == Flag::Raised {
        let switch_node = parser.alloc_node(Node::TypeSwitchStatement, kw.start, kw.end);
        let saved_xnest = parser.xnest;
        parser.xnest = -1_i32;
        if type_switch_has_init(parser) == Flag::Raised {
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::TypeAfterInit {
                    switch_node,
                    saved_xnest,
                }));
            parser
                .frames
                .push(ParseFrame::Stmt(StmtFrame::ParseSimpleStmt));
            return Ok(());
        }
        SwitchPass(parser).start_type_switch_guard(switch_node, NONE_NODE, saved_xnest);
        return Ok(());
    }
    let switch_node = parser.alloc_node(Node::ExpressionSwitchStatement, kw.start, kw.end);
    if parser.cur().kind == LexKind::Lbrace {
        parser.pos = parser.pos.saturating_add(1_usize);
        parser
            .frames
            .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                switch_node,
                last_child: NONE_NODE,
                flavor: SwitchBodyFlavor::ExprSwitch,
            }));
        return Ok(());
    }
    let saved_xnest = parser.xnest;
    parser.xnest = -1_i32;
    if parser.cur().kind == LexKind::Semi {
        parser.pos = parser.pos.saturating_add(1_usize);
        if parser.cur().kind == LexKind::Lbrace {
            parser.xnest = saved_xnest;
            parser.pos = parser.pos.saturating_add(1_usize);
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                    switch_node,
                    last_child: NONE_NODE,
                    flavor: SwitchBodyFlavor::ExprSwitch,
                }));
            return Ok(());
        }
        parser
            .frames
            .push(ParseFrame::Switch(SwitchFrame::ExprAfterVal {
                switch_node,
                last_child: NONE_NODE,
                saved_xnest,
            }));
        parser
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
        return Ok(());
    }
    parser
        .frames
        .push(ParseFrame::Switch(SwitchFrame::ExprAfterFirst {
            switch_node,
            saved_xnest,
        }));
    parser
        .frames
        .push(ParseFrame::Stmt(StmtFrame::ParseSimpleStmt));
    Ok(())
}

/// Start parsing `select { ... }`.
pub(super) fn start_select_stmt(parser: &mut GoParser<'_, '_>) -> Result<(), ByteSpan> {
    let kw = parser.expect(LexKind::KwSelect)?;
    let switch_node = parser.alloc_node(Node::SelectStatement, kw.start, kw.end);
    parser.expect_kind(LexKind::Lbrace)?;
    parser
        .frames
        .push(ParseFrame::Switch(SwitchFrame::CaseNext {
            switch_node,
            last_child: NONE_NODE,
            flavor: SwitchBodyFlavor::Select,
        }));
    Ok(())
}

/// Whether `{` at `idx` belongs to an embedded type/func/composite literal inside a `switch` header.
fn is_embedded_header_lbrace(parser: &GoParser<'_, '_>, idx: usize) -> Flag {
    let prev = idx
        .checked_sub(1_usize)
        .and_then(|pos| parser.tokens.get(pos))
        .map(|tok| tok.kind);
    if !matches!(
        prev,
        Some(LexKind::KwStruct | LexKind::KwInterface | LexKind::Rparen | LexKind::Rbrack)
    ) {
        return Flag::Lowered;
    }
    let close = parser.find_matching_delim(idx);
    let after = parser
        .tokens
        .get(close.saturating_add(1_usize))
        .map_or(LexKind::Eof, |tok| tok.kind);
    if matches!(
        after,
        LexKind::Semi | LexKind::AsiSemi | LexKind::Rbrace | LexKind::Eof
    ) {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Scan current `switch` header up to top-level `{` to check for `.(type)`.
fn is_type_switch_header(parser: &GoParser<'_, '_>) -> Flag {
    let mut depth = 0_usize;
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
        if tok.kind == LexKind::Eof {
            return Flag::Lowered;
        }
        if depth == 0_usize {
            if tok.kind == LexKind::Lbrace {
                if is_embedded_header_lbrace(parser, idx) == Flag::Raised {
                    depth = depth.saturating_add(1_usize);
                    idx = idx.saturating_add(1_usize);
                    continue;
                }
                return Flag::Lowered;
            }
            if tok.kind == LexKind::Period
                && parser
                    .tokens
                    .get(idx.saturating_add(1_usize))
                    .map(|item| item.kind)
                    == Some(LexKind::Lparen)
                && parser
                    .tokens
                    .get(idx.saturating_add(2_usize))
                    .map(|item| item.kind)
                    == Some(LexKind::KwType)
                && parser
                    .tokens
                    .get(idx.saturating_add(3_usize))
                    .map(|item| item.kind)
                    == Some(LexKind::Rparen)
            {
                return Flag::Raised;
            }
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            depth = depth.saturating_add(1_usize);
        } else if matches!(
            tok.kind,
            LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
        ) {
            depth = depth.saturating_sub(1_usize);
        } else {
            // Non-delimiter token.
        }
        idx = idx.saturating_add(1_usize);
    }
    Flag::Lowered
}

/// Check whether a type-switch header contains a top-level `;` initializer before `{`.
fn type_switch_has_init(parser: &GoParser<'_, '_>) -> Flag {
    let mut depth = 0_usize;
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
        if tok.kind == LexKind::Eof {
            return Flag::Lowered;
        }
        if depth == 0_usize {
            if tok.kind == LexKind::Semi {
                return Flag::Raised;
            }
            if tok.kind == LexKind::Lbrace {
                if is_embedded_header_lbrace(parser, idx) == Flag::Raised {
                    depth = depth.saturating_add(1_usize);
                    idx = idx.saturating_add(1_usize);
                    continue;
                }
                return Flag::Lowered;
            }
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            depth = depth.saturating_add(1_usize);
        } else if matches!(
            tok.kind,
            LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
        ) {
            depth = depth.saturating_sub(1_usize);
        } else {
            // Non-delimiter token.
        }
        idx = idx.saturating_add(1_usize);
    }
    Flag::Lowered
}

/// Stateful pass wrapper for `parser_switch.rs` methods over [`GoParser`].
struct SwitchPass<'a, 'src, 'buf>(&'a mut GoParser<'src, 'buf>);

impl SwitchPass<'_, '_, '_> {
    /// Dispatch `ExpressionCase` and `TypeCase` [`SwitchFrame`] variants.
    fn step_expr_or_type_case(&mut self, frame: SwitchFrame) -> Result<(), ByteSpan> {
        match frame {
            SwitchFrame::ExprCaseAfterVal {
                case_node,
                switch_node,
                switch_last,
            } => {
                let vals = self.0.pop_val()?;
                let mut clast = NONE_NODE;
                self.0
                    .append_child(case_node, &mut clast, vals, Role::Value);
                let colon = self.0.expect(LexKind::Colon)?;
                self.0.set_end(case_node, colon.end);
                self.start_case_body(
                    case_node,
                    clast,
                    switch_node,
                    switch_last,
                    SwitchBodyFlavor::ExprSwitch,
                );
                Ok(())
            }
            SwitchFrame::TypeCaseNextType {
                case_node,
                last_child,
                switch_node,
                switch_last,
            } => {
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::TypeCaseAfterType {
                        case_node,
                        last_child,
                        switch_node,
                        switch_last,
                    }));
                self.0
                    .frames
                    .push(ParseFrame::Type(super::parser_frames::TypeFrame::ParseType));
                Ok(())
            }
            SwitchFrame::TypeCaseAfterType {
                case_node,
                mut last_child,
                switch_node,
                switch_last,
            } => {
                let ty = self.0.pop_val()?;
                self.0
                    .append_child(case_node, &mut last_child, ty, Role::Type);
                if self.0.cur().kind == LexKind::Comma {
                    self.0.pos = self.0.pos.saturating_add(1_usize);
                    self.0
                        .frames
                        .push(ParseFrame::Switch(SwitchFrame::TypeCaseNextType {
                            case_node,
                            last_child,
                            switch_node,
                            switch_last,
                        }));
                    return Ok(());
                }
                let colon = self.0.expect(LexKind::Colon)?;
                self.0.set_end(case_node, colon.end);
                self.start_case_body(
                    case_node,
                    last_child,
                    switch_node,
                    switch_last,
                    SwitchBodyFlavor::TypeSwitch,
                );
                Ok(())
            }
            SwitchFrame::ExprAfterFirst { .. }
            | SwitchFrame::ExprAfterVal { .. }
            | SwitchFrame::TypeAfterInit { .. }
            | SwitchFrame::TypeAfterVal { .. }
            | SwitchFrame::CaseNext { .. }
            | SwitchFrame::CommCaseAfterFirst { .. }
            | SwitchFrame::CommCaseAfterRhs { .. }
            | SwitchFrame::CaseFinishBody { .. } => Err(self.0.err_here()),
        }
    }

    /// Dispatch `CommunicationCase` and `CaseFinishBody` [`SwitchFrame`] variants.
    fn step_comm_or_finish_case(&mut self, frame: SwitchFrame) -> Result<(), ByteSpan> {
        match frame {
            SwitchFrame::CommCaseAfterFirst {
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
            SwitchFrame::CommCaseAfterRhs {
                case_node,
                comm,
                mut comm_last,
                rhs_role,
                switch_node,
                switch_last,
            } => {
                let rhs = self.0.pop_val()?;
                self.0.append_child(comm, &mut comm_last, rhs, rhs_role);
                let mut clast = NONE_NODE;
                self.0
                    .append_child(case_node, &mut clast, comm, Role::Communication);
                let colon = self.0.expect(LexKind::Colon)?;
                self.0.set_end(case_node, colon.end);
                self.start_case_body(
                    case_node,
                    clast,
                    switch_node,
                    switch_last,
                    SwitchBodyFlavor::Select,
                );
                Ok(())
            }
            SwitchFrame::CaseFinishBody {
                case_node,
                mut last_child,
                stmt_list,
                switch_node,
                mut switch_last,
                flavor,
            } => {
                self.0
                    .append_child(case_node, &mut last_child, stmt_list, Role::None);
                self.0
                    .append_child(switch_node, &mut switch_last, case_node, Role::None);
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                        switch_node,
                        last_child: switch_last,
                        flavor,
                    }));
                Ok(())
            }
            SwitchFrame::ExprAfterFirst { .. }
            | SwitchFrame::ExprAfterVal { .. }
            | SwitchFrame::TypeAfterInit { .. }
            | SwitchFrame::TypeAfterVal { .. }
            | SwitchFrame::CaseNext { .. }
            | SwitchFrame::ExprCaseAfterVal { .. }
            | SwitchFrame::TypeCaseNextType { .. }
            | SwitchFrame::TypeCaseAfterType { .. } => Err(self.0.err_here()),
        }
    }

    /// Start parsing the `TypeSwitchGuard` (`[id :=] expr.(type)`).
    fn start_type_switch_guard(&mut self, switch_node: u32, mut last_child: u32, saved_xnest: i32) {
        if self.0.cur().kind == LexKind::Ident && self.0.peek(1_usize).kind == LexKind::Define {
            let id_tok = self.0.bump();
            self.0.pos = self.0.pos.saturating_add(1_usize);
            let expr_list = self
                .0
                .alloc_node(Node::ExpressionList, id_tok.start, id_tok.end);
            let id_node = self
                .0
                .alloc_node(Node::Identifier, id_tok.start, id_tok.end);
            let mut elist_last = NONE_NODE;
            self.0
                .append_child(expr_list, &mut elist_last, id_node, Role::None);
            self.0
                .append_child(switch_node, &mut last_child, expr_list, Role::Alias);
        }
        let saved_guard = self.0.guard_ctx;
        self.0.guard_ctx = SwitchGuardCtx::TypeSwitchGuard;
        self.0
            .frames
            .push(ParseFrame::Switch(SwitchFrame::TypeAfterVal {
                switch_node,
                last_child,
                saved_xnest,
                saved_guard,
            }));
        self.0
            .frames
            .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
    }

    /// Handle `ExpressionSwitchStatement` after its first simple statement.
    fn step_expr_switch_after_first(
        &mut self,
        switch_node: u32,
        saved_xnest: i32,
    ) -> Result<(), ByteSpan> {
        let first = self.0.pop_val()?;
        let mut last = NONE_NODE;
        if self.0.cur().kind == LexKind::Semi {
            self.0.pos = self.0.pos.saturating_add(1_usize);
            self.0
                .append_child(switch_node, &mut last, first, Role::Initializer);
            if self.0.cur().kind == LexKind::Lbrace {
                self.0.xnest = saved_xnest;
                self.0.pos = self.0.pos.saturating_add(1_usize);
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                        switch_node,
                        last_child: last,
                        flavor: SwitchBodyFlavor::ExprSwitch,
                    }));
                return Ok(());
            }
            self.0
                .frames
                .push(ParseFrame::Switch(SwitchFrame::ExprAfterVal {
                    switch_node,
                    last_child: last,
                    saved_xnest,
                }));
            self.0
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        let val = parser_stmt::unwrap_expr_stmt(self.0, first)?;
        self.0
            .append_child(switch_node, &mut last, val, Role::Value);
        self.0.xnest = saved_xnest;
        self.0.expect_kind(LexKind::Lbrace)?;
        self.0
            .frames
            .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                switch_node,
                last_child: last,
                flavor: SwitchBodyFlavor::ExprSwitch,
            }));
        Ok(())
    }

    /// Parse next `case` or `default` clause inside `switch` or `select`.
    fn step_switch_case_next(
        &mut self,
        switch_node: u32,
        switch_last: u32,
        flavor: SwitchBodyFlavor,
    ) -> Result<(), ByteSpan> {
        self.0.skip_asi_semis();
        if self.0.cur().kind == LexKind::Rbrace {
            let rb = self.0.bump();
            self.0.set_end(switch_node, rb.end);
            self.0.values.push(switch_node);
            return Ok(());
        }
        if self.0.cur().kind == LexKind::KwDefault {
            let kw = self.0.bump();
            let colon = self.0.expect(LexKind::Colon)?;
            let case_node = self.0.alloc_node(Node::DefaultCase, kw.start, colon.end);
            self.start_case_body(case_node, NONE_NODE, switch_node, switch_last, flavor);
            return Ok(());
        }
        let kw = self.0.expect(LexKind::KwCase)?;
        match flavor {
            SwitchBodyFlavor::ExprSwitch => {
                let case_node = self.0.alloc_node(Node::ExpressionCase, kw.start, kw.end);
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::ExprCaseAfterVal {
                        case_node,
                        switch_node,
                        switch_last,
                    }));
                self.0.frames.push(ParseFrame::Expr(ExprFrame::ParseList));
                Ok(())
            }
            SwitchBodyFlavor::TypeSwitch => {
                let case_node = self.0.alloc_node(Node::TypeCase, kw.start, kw.end);
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::TypeCaseNextType {
                        case_node,
                        last_child: NONE_NODE,
                        switch_node,
                        switch_last,
                    }));
                Ok(())
            }
            SwitchBodyFlavor::Select => {
                let case_node = self.0.alloc_node(Node::CommunicationCase, kw.start, kw.end);
                self.0
                    .frames
                    .push(ParseFrame::Switch(SwitchFrame::CommCaseAfterFirst {
                        case_node,
                        lhs_list: NONE_NODE,
                        lhs_last: NONE_NODE,
                        switch_node,
                        switch_last,
                    }));
                self.0
                    .frames
                    .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
                Ok(())
            }
        }
    }

    /// Handle `CommunicationCase` after its first expression (`ch <- v`, `x := <-ch`, `x, ok = <-ch`, `<-ch`).
    fn step_comm_case_after_first(
        &mut self,
        case_node: u32,
        mut lhs_list: u32,
        mut lhs_last: u32,
        switch_node: u32,
        switch_last: u32,
    ) -> Result<(), ByteSpan> {
        let parser = &mut *self.0;
        let item = parser.pop_val()?;
        let item_start = parser
            .draft
            .get(schemas::u32_to_usize(item))
            .map_or(0_u32, |node| node.start);
        if parser.cur().kind == LexKind::Comma {
            if lhs_list == NONE_NODE {
                lhs_list = parser.alloc_node(Node::ExpressionList, item_start, item_start);
            }
            parser.append_child(lhs_list, &mut lhs_last, item, Role::None);
            parser.pos = parser.pos.saturating_add(1_usize);
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CommCaseAfterFirst {
                    case_node,
                    lhs_list,
                    lhs_last,
                    switch_node,
                    switch_last,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if parser.cur().kind == LexKind::Arrow && lhs_list == NONE_NODE {
            parser.pos = parser.pos.saturating_add(1_usize);
            let send = parser.alloc_node(Node::SendStatement, item_start, item_start);
            let mut slast = NONE_NODE;
            parser.append_child(send, &mut slast, item, Role::Channel);
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CommCaseAfterRhs {
                    case_node,
                    comm: send,
                    comm_last: slast,
                    rhs_role: Role::Value,
                    switch_node,
                    switch_last,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if matches!(parser.cur().kind, LexKind::Assign | LexKind::Define) {
            parser.pos = parser.pos.saturating_add(1_usize);
            if lhs_list == NONE_NODE {
                lhs_list = parser.alloc_node(Node::ExpressionList, item_start, item_start);
            }
            parser.append_child(lhs_list, &mut lhs_last, item, Role::None);
            let recv_start = parser
                .draft
                .get(schemas::u32_to_usize(lhs_list))
                .map_or(item_start, |node| node.start);
            let recv = parser.alloc_node(Node::ReceiveStatement, recv_start, recv_start);
            let mut rlast = NONE_NODE;
            parser.append_child(recv, &mut rlast, lhs_list, Role::Left);
            parser
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CommCaseAfterRhs {
                    case_node,
                    comm: recv,
                    comm_last: rlast,
                    rhs_role: Role::Right,
                    switch_node,
                    switch_last,
                }));
            parser
                .frames
                .push(ParseFrame::Expr(ExprFrame::Parse { min_prec: 1_u8 }));
            return Ok(());
        }
        if lhs_list != NONE_NODE {
            return Err(parser.err_here());
        }
        let item_end = parser
            .draft
            .get(schemas::u32_to_usize(item))
            .map_or(item_start, |node| node.end);
        let recv = parser.alloc_node(Node::ReceiveStatement, item_start, item_end);
        let mut rlast = NONE_NODE;
        parser.append_child(recv, &mut rlast, item, Role::Right);
        let mut clast = NONE_NODE;
        parser.append_child(case_node, &mut clast, recv, Role::Communication);
        let colon = parser.expect(LexKind::Colon)?;
        parser.set_end(case_node, colon.end);
        self.start_case_body(
            case_node,
            clast,
            switch_node,
            switch_last,
            SwitchBodyFlavor::Select,
        );
        Ok(())
    }

    /// Start optional `StatementList` inside a `case` or `default` clause (omitted when empty).
    fn start_case_body(
        &mut self,
        case_node: u32,
        last_child: u32,
        switch_node: u32,
        mut switch_last: u32,
        flavor: SwitchBodyFlavor,
    ) {
        self.0.skip_asi_semis();
        if parser_stmt::is_stmt_list_stop(self.0.cur().kind, StmtListStop::CaseOrRbrace)
            == Flag::Raised
        {
            self.0
                .append_child(switch_node, &mut switch_last, case_node, Role::None);
            self.0
                .frames
                .push(ParseFrame::Switch(SwitchFrame::CaseNext {
                    switch_node,
                    last_child: switch_last,
                    flavor,
                }));
            return;
        }
        let list_start = self.0.cur().start;
        let stmt_list = self
            .0
            .alloc_node(Node::StatementList, list_start, list_start);
        self.0
            .frames
            .push(ParseFrame::Switch(SwitchFrame::CaseFinishBody {
                case_node,
                last_child,
                stmt_list,
                switch_node,
                switch_last,
                flavor,
            }));
        self.0
            .frames
            .push(ParseFrame::Stmt(StmtFrame::StmtListNext {
                list: stmt_list,
                last_child: NONE_NODE,
                stop: StmtListStop::CaseOrRbrace,
            }));
    }
}
