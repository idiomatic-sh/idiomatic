//! Exhaustive iterative lowering helpers for compound `OtherExpr` SQL expression variants.
//!
//! Every `sqlparser::ast::Expr` variant containing child `Expr` or `Query` subtrees schedules all
//! children onto `LowerDriver` with bottom-up span unioning so nested subqueries and expressions
//! are never swallowed and recursive `Spanned::span()` is never called.

use super::super::types::{
    DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlNode, SqlSlice,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr::{CaseSpec, ExprStep, OptionalExpr, OrderByPresence, WindowOrigin};
use super::lower_expr_nodes::ExprNodeLower;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    AccessExpr, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArgumentClause,
    FunctionArguments, HavingBound, InTarget, JsonPath, JsonPathElem, ListAggOnOverflow,
    NamedWindowDefinition, NamedWindowExpr, Subscript, WindowFrameBound, WindowSpec, WindowType,
};

/// Closed optional expression slice avoiding bare `Option` in production signatures.
#[derive(Clone, Copy)]
pub(super) enum OptionalExprSlice<'a> {
    /// Slice is omitted.
    Absent,
    /// Slice is present.
    Present(&'a [Expr]),
}

/// Module-local compound expression lowering cursor wrapping `Lowerer`.
pub(super) struct ExprOtherLower<'b, 'a, 'ctx, 'src>(pub(super) &'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> ExprOtherLower<'_, 'a, '_, '_> {
    /// Allocate an `OtherExpr` container initialized with `init_span` and schedule `EmitNode`.
    pub(super) fn alloc_other_container(&mut self, role: Role, init_span: ByteSpan) -> SqlNode {
        let node = self.0.ctx.alloc_node(
            Node::OtherExpr,
            role,
            init_span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        node
    }

    /// Schedule one child `Expr` to attach and union its span into `parent`.
    pub(super) fn push_other_child(&mut self, parent: SqlNode, child: &'a Expr) {
        self.0
            .driver
            .push_step(LowerStep::AttachAndUnion { parent });
        self.0
            .driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(child, Role::None)));
    }

    /// Schedule an `OtherExpr` wrapping one child expression and optional trailing keywords.
    pub(super) fn enter_other_unary(
        &mut self,
        role: Role,
        init_span: ByteSpan,
        child: &'a Expr,
        trailing_keywords: &'static [SqlLabel],
    ) {
        let node = self.alloc_other_container(role, init_span);
        if !trailing_keywords.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::ExtendKeywords {
                    node,
                    keywords: trailing_keywords,
                }));
        }
        self.push_other_child(node, child);
    }

    /// Schedule an `OtherExpr` wrapping two child expressions in source order (`first`, then `second`).
    pub(super) fn enter_other_binary(&mut self, role: Role, first: &'a Expr, second: &'a Expr) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        self.push_other_child(node, second);
        self.push_other_child(node, first);
    }

    /// Schedule an `OtherExpr` wrapping two required expressions plus one optional third expression.
    pub(super) fn enter_other_ternary_opt(
        &mut self,
        role: Role,
        first: &'a Expr,
        second: &'a Expr,
        third: OptionalExpr<'a>,
    ) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        if let OptionalExpr::Present(expr) = third {
            self.push_other_child(node, expr);
        }
        self.push_other_child(node, second);
        self.push_other_child(node, first);
    }

    /// Schedule an `OtherExpr` wrapping one required expression plus two optional expressions (`SUBSTRING`).
    pub(super) fn enter_other_one_plus_two_opt(
        &mut self,
        role: Role,
        first: &'a Expr,
        second: OptionalExpr<'a>,
        third: OptionalExpr<'a>,
    ) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        if let OptionalExpr::Present(expr) = third {
            self.push_other_child(node, expr);
        }
        if let OptionalExpr::Present(expr) = second {
            self.push_other_child(node, expr);
        }
        self.push_other_child(node, first);
    }

    /// Schedule an `OtherExpr` wrapping a slice of expressions in source order.
    pub(super) fn enter_other_slice(&mut self, role: Role, exprs: &'a [Expr]) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        for expr in exprs.iter().rev() {
            self.push_other_child(node, expr);
        }
    }

    /// Schedule an `OtherExpr` wrapping grouped expression lists (`GROUPING SETS`, `CUBE`, `ROLLUP`).
    pub(super) fn enter_other_nested_slices(&mut self, role: Role, groups: &'a [Vec<Expr>]) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        for expr in groups.iter().rev().flat_map(|group| group.iter().rev()) {
            self.push_other_child(node, expr);
        }
    }

    /// Schedule `Expr::CompoundFieldAccess` with its `root` and every access-chain subscript/dot expr.
    pub(super) fn enter_compound_field_access(
        &mut self,
        role: Role,
        root: &'a Expr,
        access_chain: &'a [AccessExpr],
    ) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        for access in access_chain.iter().rev() {
            match access {
                AccessExpr::Dot(expr) => self.push_other_child(node, expr),
                AccessExpr::Subscript(Subscript::Index { index }) => {
                    self.push_other_child(node, index);
                }
                AccessExpr::Subscript(Subscript::Slice {
                    lower_bound,
                    upper_bound,
                    stride,
                }) => {
                    if let Some(expr) = stride.as_ref() {
                        self.push_other_child(node, expr);
                    }
                    if let Some(expr) = upper_bound.as_ref() {
                        self.push_other_child(node, expr);
                    }
                    if let Some(expr) = lower_bound.as_ref() {
                        self.push_other_child(node, expr);
                    }
                }
            }
        }
        self.push_other_child(node, root);
    }

    /// Schedule `Expr::JsonAccess` with its `value` and every bracket expression in `path`.
    pub(super) fn enter_json_access(&mut self, role: Role, value: &'a Expr, path: &'a JsonPath) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        for elem in path.path.iter().rev() {
            match elem {
                JsonPathElem::Dot { .. } => {}
                JsonPathElem::Bracket { key } | JsonPathElem::ColonBracket { key } => {
                    self.push_other_child(node, key);
                }
            }
        }
        self.push_other_child(node, value);
    }

    /// Schedule `Expr::Trim` with its optional `trim_what`, primary `expr`, and optional `trim_characters`.
    pub(super) fn enter_trim(
        &mut self,
        role: Role,
        trim_what: OptionalExpr<'a>,
        expr: &'a Expr,
        trim_characters: OptionalExprSlice<'a>,
    ) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        if let OptionalExprSlice::Present(chars) = trim_characters {
            for ch in chars.iter().rev() {
                self.push_other_child(node, ch);
            }
        }
        self.push_other_child(node, expr);
        if let OptionalExpr::Present(what) = trim_what {
            self.push_other_child(node, what);
        }
    }

    /// Schedule `Expr::Overlay` with its target, placing, from, and optional for expressions.
    pub(super) fn enter_overlay(
        &mut self,
        role: Role,
        expr: &'a Expr,
        overlay_what: &'a Expr,
        overlay_from: &'a Expr,
        overlay_for: OptionalExpr<'a>,
    ) {
        let empty = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        let node = self.alloc_other_container(role, empty);
        if let OptionalExpr::Present(for_len) = overlay_for {
            self.push_other_child(node, for_len);
        }
        self.push_other_child(node, overlay_from);
        self.push_other_child(node, overlay_what);
        self.push_other_child(node, expr);
    }

    /// Dispatch the right-hand target of `Expr::In` after its target expression has been lowered.
    pub(super) fn finish_in_target(
        &mut self,
        in_target: &'a InTarget,
        role: Role,
    ) -> Result<(), LowerError> {
        let target_node = self.0.driver.pop_node()?;
        match in_target {
            InTarget::List(list) => {
                let span = self.0.ctx.node_span(target_node);
                let node = self.0.ctx.alloc_node(
                    Node::InListExpr,
                    role,
                    span,
                    NodeOperator::Absent,
                    DecodedRange::Absent,
                    DecodedRange::Absent,
                );
                self.0.ctx.attach_child(node, target_node);
                self.0.driver.push_step(LowerStep::EmitNode(node));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::FinishRparen { node }));
                for item in list.iter().rev() {
                    self.0
                        .driver
                        .push_step(LowerStep::AttachAndUnion { parent: node });
                    self.0
                        .driver
                        .push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
                }
            }
            InTarget::Subquery(subquery) => {
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::FinishInSubquery {
                        target_node,
                        role,
                    }));
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterQuery(
                        subquery,
                        Role::Body,
                    )));
            }
            InTarget::Unnest(inner) => {
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::FinishInUnnest {
                        target_node,
                        role,
                    }));
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::None)));
            }
            InTarget::Table { name, .. } => {
                let span = LowerCtx::union_spans(
                    self.0.ctx.node_span(target_node),
                    self.0.ctx.object_name_span(name),
                );
                let node = self.0.ctx.alloc_node(
                    Node::InListExpr,
                    role,
                    span,
                    NodeOperator::Absent,
                    DecodedRange::Absent,
                    DecodedRange::Absent,
                );
                self.0.ctx.attach_child(node, target_node);
                self.0.driver.push_node(node);
            }
        }
        Ok(())
    }

    /// Allocate `Node::CaseExpr` and push its operand, `WHEN` branches, and `ELSE` branch onto `self.0.driver`.
    pub(super) fn enter_case(&mut self, spec: &CaseSpec<'a>, role: Role) {
        let span = LowerCtx::union_spans(spec.case_span, spec.end_span);
        let node = self.0.ctx.alloc_node(
            Node::CaseExpr,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let OptionalExpr::Present(else_expr) = spec.else_result {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::FinishElseBranch));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                else_expr,
                Role::Result,
            )));
        }
        for branch in spec.conditions.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::FinishWhenBranch));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &branch.result,
                Role::Result,
            )));
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                &branch.condition,
                Role::Condition,
            )));
        }
        if let OptionalExpr::Present(op_expr) = spec.operand {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(op_expr, Role::Operand)));
        }
    }

    /// Schedule one `FunctionArgumentClause` inside a `FunctionArgumentList` onto `self.0.driver`.
    fn push_function_arg_clause(&mut self, func_node: SqlNode, clause: &'a FunctionArgumentClause) {
        match clause {
            FunctionArgumentClause::Where(expr) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: func_node });
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Condition)));
            }
            FunctionArgumentClause::OrderBy(exprs) => {
                if !exprs.is_empty() {
                    self.0
                        .driver
                        .push_step(LowerStep::AttachAndUnion { parent: func_node });
                    self.0
                        .driver
                        .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(exprs)));
                }
            }
            FunctionArgumentClause::Limit(expr)
            | FunctionArgumentClause::Having(HavingBound(_, expr)) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: func_node });
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
            }
            FunctionArgumentClause::OnOverflow(ListAggOnOverflow::Truncate {
                filler: Some(expr),
                ..
            }) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: func_node });
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
            }
            FunctionArgumentClause::OnOverflow(
                ListAggOnOverflow::Error | ListAggOnOverflow::Truncate { filler: None, .. },
            )
            | FunctionArgumentClause::IgnoreOrRespectNulls(_)
            | FunctionArgumentClause::Separator(_)
            | FunctionArgumentClause::JsonNullClause(_)
            | FunctionArgumentClause::JsonReturningClause(_) => {}
        }
    }

    /// Schedule one `FunctionArguments` group onto `self.0.driver` attached to `func_node`.
    fn push_function_arguments(&mut self, func_node: SqlNode, args: &'a FunctionArguments) {
        match args {
            FunctionArguments::None => {}
            FunctionArguments::Subquery(subquery) => {
                self.0
                    .driver
                    .push_step(LowerStep::AttachAndUnion { parent: func_node });
                self.0
                    .driver
                    .push_step(LowerStep::Query(QueryStep::EnterQuery(
                        subquery,
                        Role::Argument,
                    )));
            }
            FunctionArguments::List(list) => {
                let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
                let span = self.0.ctx.node_span(func_node);
                if let SpanLookup::Found(open_paren) = self.0.ctx.find_next_token(span.end, lparen)
                {
                    self.0
                        .ctx
                        .set_span(func_node, LowerCtx::union_spans(span, open_paren));
                }
                self.0
                    .driver
                    .push_step(LowerStep::Expr(ExprStep::FinishRparen { node: func_node }));
                for clause in list.clauses.iter().rev() {
                    self.push_function_arg_clause(func_node, clause);
                }
                for arg in list.args.iter().rev() {
                    self.0
                        .driver
                        .push_step(LowerStep::Expr(ExprStep::EnterFunctionArg {
                            func_node,
                            arg,
                        }));
                }
            }
        }
    }

    /// Allocate `Node::FunctionCall` and push its arguments, filter, within-group, and window onto `self.0.driver`.
    pub(super) fn enter_function(&mut self, func: &'a Function, role: Role) {
        let span = self.0.ctx.object_name_span(&func.name);
        let ObjectNames { simple, qualified } = self.0.ctx.intern_object_name(&func.name);
        let node = self.0.ctx.alloc_node(
            Node::FunctionCall,
            role,
            span,
            NodeOperator::Absent,
            simple,
            qualified,
        );
        self.0.driver.push_step(LowerStep::EmitNode(node));
        if let Some(window) = func.over.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterWindow {
                    func_node: node,
                    window,
                }));
        }
        if let Some(filter) = func.filter.as_ref() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
                filter,
                Role::Condition,
            )));
        }
        if !func.within_group.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: node });
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &func.within_group,
                )));
        }
        self.push_function_arguments(node, &func.args);
        self.push_function_arguments(node, &func.parameters);
    }

    /// Push an expression argument onto `self.0.driver` or lower a wildcard argument directly onto `func_node`.
    pub(super) fn enter_function_arg(&mut self, func_node: SqlNode, arg: &'a FunctionArg) {
        let (named_expr, arg_expr) = match arg {
            FunctionArg::Named { arg: inner, .. } | FunctionArg::Unnamed(inner) => {
                (OptionalExpr::Absent, inner)
            }
            FunctionArg::ExprNamed {
                name, arg: inner, ..
            } => (OptionalExpr::Present(name), inner),
        };
        if let FunctionArgExpr::Expr(expr) = arg_expr {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Argument)));
        } else {
            ExprNodeLower(self.0).lower_wildcard_arg(func_node, arg_expr);
        }
        if let OptionalExpr::Present(name_expr) = named_expr {
            self.0
                .driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(name_expr, Role::None)));
        }
    }

    /// Extract optional expression carried by one `WindowFrameBound`.
    const fn frame_bound_expr(bound: &'a WindowFrameBound) -> OptionalExpr<'a> {
        match bound {
            WindowFrameBound::Preceding(Some(expr)) | WindowFrameBound::Following(Some(expr)) => {
                OptionalExpr::Present(expr)
            }
            WindowFrameBound::CurrentRow
            | WindowFrameBound::Preceding(None)
            | WindowFrameBound::Following(None) => OptionalExpr::Absent,
        }
    }

    /// Push a `WindowSpec`'s partition, order, and frame-boundary expressions onto `self.0.driver`.
    fn enter_window_spec(
        &mut self,
        parent_node: SqlNode,
        origin: WindowOrigin,
        spec: &'a WindowSpec,
    ) {
        let order_by = if spec.order_by.is_empty() {
            OrderByPresence::Absent
        } else {
            OrderByPresence::Present
        };
        let (start_expr, end_expr) = match spec.window_frame.as_ref() {
            Some(frame) => {
                let start = Self::frame_bound_expr(&frame.start_bound);
                let end = frame
                    .end_bound
                    .as_ref()
                    .map_or(OptionalExpr::Absent, Self::frame_bound_expr);
                (start, end)
            }
            None => (OptionalExpr::Absent, OptionalExpr::Absent),
        };
        let frame_count = usize::from(matches!(start_expr, OptionalExpr::Present(_)))
            .saturating_add(usize::from(matches!(end_expr, OptionalExpr::Present(_))));
        self.0
            .driver
            .push_step(LowerStep::Expr(ExprStep::FinishWindowSpec {
                parent_node,
                origin,
                part_count: spec.partition_by.len(),
                order_by,
                frame_count,
            }));
        if let OptionalExpr::Present(expr) = end_expr {
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
        }
        if let OptionalExpr::Present(expr) = start_expr {
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
        }
        if !spec.order_by.is_empty() {
            self.0
                .driver
                .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &spec.order_by,
                )));
        }
        for part in spec.partition_by.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(part, Role::None)));
        }
    }

    /// Push a `WindowSpec`'s partition/order/frame expressions onto `self.0.driver` or lower a named window directly.
    pub(super) fn enter_window(&mut self, func_node: SqlNode, window: &'a WindowType) {
        match window {
            WindowType::WindowSpec(spec) => {
                let after = self.0.ctx.node_span(func_node).end;
                self.enter_window_spec(func_node, WindowOrigin::Over { after }, spec);
            }
            WindowType::NamedWindow(ident) => {
                ExprNodeLower(self.0).lower_named_window(func_node, ident);
            }
        }
    }

    /// Lower a `SELECT ... WINDOW w AS (...)` named window definition onto `select_node`.
    pub(super) fn enter_named_window(
        &mut self,
        select_node: SqlNode,
        def: &'a NamedWindowDefinition,
    ) {
        let name_span = self.0.ctx.raw_span(def.0.span);
        let name = self.0.ctx.intern_text(SqlSlice(def.0.value.as_str()));
        match &def.1 {
            NamedWindowExpr::WindowSpec(spec) => {
                self.enter_window_spec(select_node, WindowOrigin::Named { name_span, name }, spec);
            }
            NamedWindowExpr::NamedWindow(ref_ident) => {
                ExprNodeLower(self.0).lower_named_window_alias(
                    select_node,
                    name_span,
                    name,
                    ref_ident,
                );
            }
        }
    }
}
