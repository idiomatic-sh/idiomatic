//! Exhaustive iterative lowering helpers for compound `OtherExpr` SQL expression variants.
//!
//! Every `sqlparser::ast::Expr` variant containing child `Expr` or `Query` subtrees schedules all
//! children onto `LowerDriver` with bottom-up span unioning so nested subqueries and expressions
//! are never swallowed and recursive `Spanned::span()` is never called.

use super::super::types::{
    DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlNode, SqlSlice, StackCount,
};
use super::builder::SqlLowerCtx;
use super::lower_expr_nodes;
use super::lower_state::{
    CaseSpec, ClauseStep, ExprStep, LowerStep, Lowerer, OptionalExpr, OptionalExprSlice,
    OrderByPresence, QueryStep, WindowOrigin,
};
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

/// Allocate an `OtherExpr` container initialized with `init_span` and schedule `EmitNode`.
pub(super) fn alloc_other_container(
    lo: &mut Lowerer<'_, '_, '_>,
    role: Role,
    init_span: ByteSpan,
) -> SqlNode {
    let node = lo.ctx.alloc_node(
        Node::OtherExpr,
        role,
        init_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    node
}

/// Schedule one child `Expr` to attach and union its span into `parent`.
pub(super) fn push_other_child<'a>(lo: &mut Lowerer<'a, '_, '_>, parent: SqlNode, child: &'a Expr) {
    lo.driver.push_step(LowerStep::AttachAndUnion { parent });
    lo.driver
        .push_step(LowerStep::Expr(ExprStep::EnterExpr(child, Role::None)));
}

/// Schedule an `OtherExpr` wrapping one child expression and optional trailing keywords.
pub(super) fn enter_other_unary<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    init_span: ByteSpan,
    child: &'a Expr,
    trailing_keywords: &'static [SqlLabel],
) {
    let node = alloc_other_container(lo, role, init_span);
    if !trailing_keywords.is_empty() {
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::ExtendKeywords {
                node,
                keywords: trailing_keywords,
            }));
    }
    push_other_child(lo, node, child);
}

/// Schedule an `OtherExpr` wrapping two child expressions in source order (`first`, then `second`).
pub(super) fn enter_other_binary<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    first: &'a Expr,
    second: &'a Expr,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    push_other_child(lo, node, second);
    push_other_child(lo, node, first);
}

/// Schedule an `OtherExpr` wrapping two required expressions plus one optional third expression.
pub(super) fn enter_other_ternary_opt<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    first: &'a Expr,
    second: &'a Expr,
    third: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    if let OptionalExpr::Present(expr) = third {
        push_other_child(lo, node, expr);
    }
    push_other_child(lo, node, second);
    push_other_child(lo, node, first);
}

/// Schedule an `OtherExpr` wrapping one required expression plus two optional expressions (`SUBSTRING`).
pub(super) fn enter_other_one_plus_two_opt<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    first: &'a Expr,
    second: OptionalExpr<'a>,
    third: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    if let OptionalExpr::Present(expr) = third {
        push_other_child(lo, node, expr);
    }
    if let OptionalExpr::Present(expr) = second {
        push_other_child(lo, node, expr);
    }
    push_other_child(lo, node, first);
}

/// Schedule an `OtherExpr` wrapping a slice of expressions in source order.
pub(super) fn enter_other_slice<'a>(lo: &mut Lowerer<'a, '_, '_>, role: Role, exprs: &'a [Expr]) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    for expr in exprs.iter().rev() {
        push_other_child(lo, node, expr);
    }
}

/// Schedule an `OtherExpr` wrapping grouped expression lists (`GROUPING SETS`, `CUBE`, `ROLLUP`).
pub(super) fn enter_other_nested_slices<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    groups: &'a [Vec<Expr>],
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    for expr in groups.iter().rev().flat_map(|group| group.iter().rev()) {
        push_other_child(lo, node, expr);
    }
}

/// Schedule `Expr::CompoundFieldAccess` with its `root` and every access-chain subscript/dot expr.
pub(super) fn enter_compound_field_access<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    root: &'a Expr,
    access_chain: &'a [AccessExpr],
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    for access in access_chain.iter().rev() {
        match access {
            AccessExpr::Dot(expr) => push_other_child(lo, node, expr),
            AccessExpr::Subscript(Subscript::Index { index }) => {
                push_other_child(lo, node, index);
            }
            AccessExpr::Subscript(Subscript::Slice {
                lower_bound,
                upper_bound,
                stride,
            }) => {
                if let Some(expr) = stride.as_ref() {
                    push_other_child(lo, node, expr);
                }
                if let Some(expr) = upper_bound.as_ref() {
                    push_other_child(lo, node, expr);
                }
                if let Some(expr) = lower_bound.as_ref() {
                    push_other_child(lo, node, expr);
                }
            }
        }
    }
    push_other_child(lo, node, root);
}

/// Schedule `Expr::JsonAccess` with its `value` and every bracket expression in `path`.
pub(super) fn enter_json_access<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    value: &'a Expr,
    path: &'a JsonPath,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    for elem in path.path.iter().rev() {
        match elem {
            JsonPathElem::Dot { .. } => {}
            JsonPathElem::Bracket { key } | JsonPathElem::ColonBracket { key } => {
                push_other_child(lo, node, key);
            }
        }
    }
    push_other_child(lo, node, value);
}

/// Schedule `Expr::Trim` with its optional `trim_what`, primary `expr`, and optional `trim_characters`.
pub(super) fn enter_trim<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    trim_what: OptionalExpr<'a>,
    expr: &'a Expr,
    trim_characters: OptionalExprSlice<'a>,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    if let OptionalExprSlice::Present(chars) = trim_characters {
        for ch in chars.iter().rev() {
            push_other_child(lo, node, ch);
        }
    }
    push_other_child(lo, node, expr);
    if let OptionalExpr::Present(what) = trim_what {
        push_other_child(lo, node, what);
    }
}

/// Schedule `Expr::Overlay` with its target, placing, from, and optional for expressions.
pub(super) fn enter_overlay<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    role: Role,
    expr: &'a Expr,
    overlay_what: &'a Expr,
    overlay_from: &'a Expr,
    overlay_for: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    let node = alloc_other_container(lo, role, empty);
    if let OptionalExpr::Present(for_len) = overlay_for {
        push_other_child(lo, node, for_len);
    }
    push_other_child(lo, node, overlay_from);
    push_other_child(lo, node, overlay_what);
    push_other_child(lo, node, expr);
}

/// Dispatch the right-hand target of `Expr::In` after its target expression has been lowered.
pub(super) fn finish_in_target<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    in_target: &'a InTarget,
    role: Role,
) -> Result<(), LowerError> {
    let target_node = lo.driver.pop_node()?;
    match in_target {
        InTarget::List(list) => {
            let span = lo.ctx.node_span(target_node);
            let node = lo.ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            lo.ctx.attach_child(node, target_node);
            lo.driver.push_step(LowerStep::EmitNode(node));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::FinishRparen { node }));
            for item in list.iter().rev() {
                lo.driver
                    .push_step(LowerStep::AttachAndUnion { parent: node });
                lo.driver
                    .push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
            }
        }
        InTarget::Subquery(subquery) => {
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::FinishInSubquery {
                    target_node,
                    role,
                }));
            lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
        }
        InTarget::Unnest(inner) => {
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::FinishInUnnest {
                    target_node,
                    role,
                }));
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::None)));
        }
        InTarget::Table { name, .. } => {
            let span = SqlLowerCtx::union_spans(
                lo.ctx.node_span(target_node),
                lo.ctx.object_name_span(name),
            );
            let node = lo.ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            lo.ctx.attach_child(node, target_node);
            lo.driver.push_node(node);
        }
    }
    Ok(())
}

/// Allocate `Node::CaseExpr` and push its operand, `WHEN` branches, and `ELSE` branch onto `lo.driver`.
pub(super) fn enter_case<'a>(lo: &mut Lowerer<'a, '_, '_>, spec: &CaseSpec<'a>, role: Role) {
    let span = SqlLowerCtx::union_spans(spec.case_span, spec.end_span);
    let node = lo.ctx.alloc_node(
        Node::CaseExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let OptionalExpr::Present(else_expr) = spec.else_result {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::FinishElseBranch));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            else_expr,
            Role::Result,
        )));
    }
    for branch in spec.conditions.iter().rev() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::FinishWhenBranch));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.result,
            Role::Result,
        )));
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.condition,
            Role::Condition,
        )));
    }
    if let OptionalExpr::Present(op_expr) = spec.operand {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(op_expr, Role::Operand)));
    }
}

/// Schedule one `FunctionArgumentClause` inside a `FunctionArgumentList` onto `lo.driver`.
pub(super) fn push_function_arg_clause<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    func_node: SqlNode,
    clause: &'a FunctionArgumentClause,
) {
    match clause {
        FunctionArgumentClause::Where(expr) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Condition)));
        }
        FunctionArgumentClause::OrderBy(exprs) => {
            if !exprs.is_empty() {
                lo.driver
                    .push_step(LowerStep::AttachAndUnion { parent: func_node });
                lo.driver
                    .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(exprs)));
            }
        }
        FunctionArgumentClause::Limit(expr)
        | FunctionArgumentClause::Having(HavingBound(_, expr)) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
        }
        FunctionArgumentClause::OnOverflow(ListAggOnOverflow::Truncate {
            filler: Some(expr),
            ..
        }) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            lo.driver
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

/// Schedule one `FunctionArguments` group onto `lo.driver` attached to `func_node`.
pub(super) fn push_function_arguments<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    func_node: SqlNode,
    args: &'a FunctionArguments,
) {
    match args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => {
            lo.driver
                .push_step(LowerStep::AttachAndUnion { parent: func_node });
            lo.driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Argument,
            )));
        }
        FunctionArguments::List(list) => {
            let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
            let span = lo.ctx.node_span(func_node);
            if let SpanLookup::Found(open_paren) = lo.ctx.find_next_token(span.end, lparen) {
                lo.ctx
                    .set_span(func_node, SqlLowerCtx::union_spans(span, open_paren));
            }
            lo.driver
                .push_step(LowerStep::Expr(ExprStep::FinishRparen { node: func_node }));
            for clause in list.clauses.iter().rev() {
                push_function_arg_clause(lo, func_node, clause);
            }
            for arg in list.args.iter().rev() {
                lo.driver
                    .push_step(LowerStep::Expr(ExprStep::EnterFunctionArg {
                        func_node,
                        arg,
                    }));
            }
        }
    }
}

/// Allocate `Node::FunctionCall` and push its arguments, filter, within-group, and window onto `lo.driver`.
pub(super) fn enter_function<'a>(lo: &mut Lowerer<'a, '_, '_>, func: &'a Function, role: Role) {
    let span = lo.ctx.object_name_span(&func.name);
    let ObjectNames { simple, qualified } = lo.ctx.intern_object_name(&func.name);
    let node = lo.ctx.alloc_node(
        Node::FunctionCall,
        role,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    lo.driver.push_step(LowerStep::EmitNode(node));
    if let Some(window) = func.over.as_ref() {
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterWindow {
            func_node: node,
            window,
        }));
    }
    if let Some(filter) = func.filter.as_ref() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            filter,
            Role::Condition,
        )));
    }
    if !func.within_group.is_empty() {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: node });
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                &func.within_group,
            )));
    }
    push_function_arguments(lo, node, &func.args);
    push_function_arguments(lo, node, &func.parameters);
}

/// Push an expression argument onto `lo.driver` or lower a wildcard argument directly onto `func_node`.
pub(super) fn enter_function_arg<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    func_node: SqlNode,
    arg: &'a FunctionArg,
) {
    let (named_expr, arg_expr) = match arg {
        FunctionArg::Named { arg: inner, .. } | FunctionArg::Unnamed(inner) => {
            (OptionalExpr::Absent, inner)
        }
        FunctionArg::ExprNamed {
            name, arg: inner, ..
        } => (OptionalExpr::Present(name), inner),
    };
    if let FunctionArgExpr::Expr(expr) = arg_expr {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: func_node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Argument)));
    } else {
        lower_expr_nodes::lower_wildcard_arg(lo, func_node, arg_expr);
    }
    if let OptionalExpr::Present(name_expr) = named_expr {
        lo.driver
            .push_step(LowerStep::AttachAndUnion { parent: func_node });
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(name_expr, Role::None)));
    }
}

/// Extract optional expression carried by one `WindowFrameBound`.
const fn frame_bound_expr(bound: &WindowFrameBound) -> OptionalExpr<'_> {
    match bound {
        WindowFrameBound::Preceding(Some(expr)) | WindowFrameBound::Following(Some(expr)) => {
            OptionalExpr::Present(expr)
        }
        WindowFrameBound::CurrentRow
        | WindowFrameBound::Preceding(None)
        | WindowFrameBound::Following(None) => OptionalExpr::Absent,
    }
}

/// Push a `WindowSpec`'s partition, order, and frame-boundary expressions onto `lo.driver`.
pub(super) fn enter_window_spec<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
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
            let start = frame_bound_expr(&frame.start_bound);
            let end = frame
                .end_bound
                .as_ref()
                .map_or(OptionalExpr::Absent, frame_bound_expr);
            (start, end)
        }
        None => (OptionalExpr::Absent, OptionalExpr::Absent),
    };
    let frame_count = usize::from(matches!(start_expr, OptionalExpr::Present(_)))
        .saturating_add(usize::from(matches!(end_expr, OptionalExpr::Present(_))));
    lo.driver
        .push_step(LowerStep::Expr(ExprStep::FinishWindowSpec {
            parent_node,
            origin,
            part_count: StackCount(spec.partition_by.len()),
            order_by,
            frame_count: StackCount(frame_count),
        }));
    if let OptionalExpr::Present(expr) = end_expr {
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
    }
    if let OptionalExpr::Present(expr) = start_expr {
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::None)));
    }
    if !spec.order_by.is_empty() {
        lo.driver
            .push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                &spec.order_by,
            )));
    }
    for part in spec.partition_by.iter().rev() {
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(part, Role::None)));
    }
}

/// Push a `WindowSpec`'s partition/order/frame expressions onto `lo.driver` or lower a named window directly.
pub(super) fn enter_window<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    func_node: SqlNode,
    window: &'a WindowType,
) {
    match window {
        WindowType::WindowSpec(spec) => {
            let after = lo.ctx.node_span(func_node).end;
            enter_window_spec(lo, func_node, WindowOrigin::Over { after }, spec);
        }
        WindowType::NamedWindow(ident) => {
            lower_expr_nodes::lower_named_window(lo, func_node, ident);
        }
    }
}

/// Lower a `SELECT ... WINDOW w AS (...)` named window definition onto `select_node`.
pub(super) fn enter_named_window<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    select_node: SqlNode,
    def: &'a NamedWindowDefinition,
) {
    let name_span = lo.ctx.raw_span(def.0.span);
    let name = lo.ctx.intern_text(SqlSlice(def.0.value.as_str()));
    match &def.1 {
        NamedWindowExpr::WindowSpec(spec) => {
            enter_window_spec(
                lo,
                select_node,
                WindowOrigin::Named { name_span, name },
                spec,
            );
        }
        NamedWindowExpr::NamedWindow(ref_ident) => {
            lower_expr_nodes::lower_named_window_alias(lo, select_node, name_span, name, ref_ident);
        }
    }
}
