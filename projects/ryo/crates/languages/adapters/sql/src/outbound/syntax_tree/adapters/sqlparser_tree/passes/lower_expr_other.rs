//! Exhaustive iterative lowering helpers for compound `OtherExpr` SQL expression variants.
//!
//! Every `sqlparser::ast::Expr` variant containing child `Expr` or `Query` subtrees schedules all
//! children onto `LowerDriver` with bottom-up span unioning so nested subqueries and expressions
//! are never swallowed and recursive `Spanned::span()` is never called.

use super::super::types::{DecodedRange, LowerError, ObjectNames, SpanLookup, SqlLabel, SqlNode};
use super::builder::LowerCtx;
use super::lower_driver::{LowerDriver, LowerStep};
use super::lower_expr::{CaseSpec, ExprStep, OptionalExpr, OrderByPresence};
use super::lower_expr_nodes;
use super::lower_query::QueryStep;
use super::lower_query_clauses::ClauseStep;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::ByteSpan;
use ryo_language::walk::concepts::syntax_tree::schema::NodeOperator;
use sqlparser::ast::{
    AccessExpr, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArguments, InTarget,
    JsonPath, JsonPathElem, Subscript, WindowType,
};

/// Closed optional expression slice avoiding bare `Option` in production signatures.
#[derive(Clone, Copy)]
pub(super) enum OptionalExprSlice<'a> {
    /// Slice is omitted.
    Absent,
    /// Slice is present.
    Present(&'a [Expr]),
}

/// Allocate an `OtherExpr` container initialized with `init_span` and schedule `EmitNode`.
pub(super) fn alloc_other_container(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'_>,
    role: Role,
    init_span: ByteSpan,
) -> SqlNode {
    let node = ctx.alloc_node(
        Node::OtherExpr,
        role,
        init_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    node
}

/// Schedule one child `Expr` to attach and union its span into `parent`.
pub(super) fn push_other_child<'a>(driver: &mut LowerDriver<'a>, parent: SqlNode, child: &'a Expr) {
    driver.push_step(LowerStep::AttachAndUnion { parent });
    driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(child, Role::None)));
}

/// Schedule an `OtherExpr` wrapping one child expression and optional trailing keywords.
pub(super) fn enter_other_unary<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    init_span: ByteSpan,
    child: &'a Expr,
    trailing_keywords: &'static [SqlLabel],
) {
    let node = alloc_other_container(ctx, driver, role, init_span);
    if !trailing_keywords.is_empty() {
        driver.push_step(LowerStep::Expr(ExprStep::ExtendKeywords {
            node,
            keywords: trailing_keywords,
        }));
    }
    push_other_child(driver, node, child);
}

/// Schedule an `OtherExpr` wrapping two child expressions in source order (`first`, then `second`).
pub(super) fn enter_other_binary<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    first: &'a Expr,
    second: &'a Expr,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    push_other_child(driver, node, second);
    push_other_child(driver, node, first);
}

/// Schedule an `OtherExpr` wrapping two required expressions plus one optional third expression.
pub(super) fn enter_other_ternary_opt<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    first: &'a Expr,
    second: &'a Expr,
    third: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    if let OptionalExpr::Present(expr) = third {
        push_other_child(driver, node, expr);
    }
    push_other_child(driver, node, second);
    push_other_child(driver, node, first);
}

/// Schedule an `OtherExpr` wrapping one required expression plus two optional expressions (`SUBSTRING`).
pub(super) fn enter_other_one_plus_two_opt<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    first: &'a Expr,
    second: OptionalExpr<'a>,
    third: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    if let OptionalExpr::Present(expr) = third {
        push_other_child(driver, node, expr);
    }
    if let OptionalExpr::Present(expr) = second {
        push_other_child(driver, node, expr);
    }
    push_other_child(driver, node, first);
}

/// Schedule an `OtherExpr` wrapping a slice of expressions in source order.
pub(super) fn enter_other_slice<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    exprs: &'a [Expr],
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    for expr in exprs.iter().rev() {
        push_other_child(driver, node, expr);
    }
}

/// Schedule an `OtherExpr` wrapping grouped expression lists (`GROUPING SETS`, `CUBE`, `ROLLUP`).
pub(super) fn enter_other_nested_slices<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    groups: &'a [Vec<Expr>],
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    for expr in groups.iter().rev().flat_map(|group| group.iter().rev()) {
        push_other_child(driver, node, expr);
    }
}

/// Schedule `Expr::CompoundFieldAccess` with its `root` and every access-chain subscript/dot expr.
pub(super) fn enter_compound_field_access<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    root: &'a Expr,
    access_chain: &'a [AccessExpr],
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    for access in access_chain.iter().rev() {
        match access {
            AccessExpr::Dot(expr) => push_other_child(driver, node, expr),
            AccessExpr::Subscript(Subscript::Index { index }) => {
                push_other_child(driver, node, index);
            }
            AccessExpr::Subscript(Subscript::Slice {
                lower_bound,
                upper_bound,
                stride,
            }) => {
                if let Some(expr) = stride.as_ref() {
                    push_other_child(driver, node, expr);
                }
                if let Some(expr) = upper_bound.as_ref() {
                    push_other_child(driver, node, expr);
                }
                if let Some(expr) = lower_bound.as_ref() {
                    push_other_child(driver, node, expr);
                }
            }
        }
    }
    push_other_child(driver, node, root);
}

/// Schedule `Expr::JsonAccess` with its `value` and every bracket expression in `path`.
pub(super) fn enter_json_access<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    value: &'a Expr,
    path: &'a JsonPath,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    for elem in path.path.iter().rev() {
        match elem {
            JsonPathElem::Dot { .. } => {}
            JsonPathElem::Bracket { key } | JsonPathElem::ColonBracket { key } => {
                push_other_child(driver, node, key);
            }
        }
    }
    push_other_child(driver, node, value);
}

/// Schedule `Expr::Trim` with its optional `trim_what`, primary `expr`, and optional `trim_characters`.
pub(super) fn enter_trim<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    trim_what: OptionalExpr<'a>,
    expr: &'a Expr,
    trim_characters: OptionalExprSlice<'a>,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    if let OptionalExprSlice::Present(chars) = trim_characters {
        for ch in chars.iter().rev() {
            push_other_child(driver, node, ch);
        }
    }
    push_other_child(driver, node, expr);
    if let OptionalExpr::Present(what) = trim_what {
        push_other_child(driver, node, what);
    }
}

/// Schedule `Expr::Overlay` with its target, placing, from, and optional for expressions.
pub(super) fn enter_overlay<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    role: Role,
    expr: &'a Expr,
    overlay_what: &'a Expr,
    overlay_from: &'a Expr,
    overlay_for: OptionalExpr<'a>,
) {
    let empty = ByteSpan {
        start: ctx.bom,
        end: ctx.bom,
    };
    let node = alloc_other_container(ctx, driver, role, empty);
    if let OptionalExpr::Present(for_len) = overlay_for {
        push_other_child(driver, node, for_len);
    }
    push_other_child(driver, node, overlay_from);
    push_other_child(driver, node, overlay_what);
    push_other_child(driver, node, expr);
}

/// Dispatch the right-hand target of `Expr::In` after its target expression has been lowered.
pub(super) fn finish_in_target<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    in_target: &'a InTarget,
    role: Role,
) -> Result<(), LowerError> {
    let target_node = driver.pop_node()?;
    match in_target {
        InTarget::List(list) => {
            let span = ctx.node_span(target_node);
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            driver.push_step(LowerStep::EmitNode(node));
            driver.push_step(LowerStep::Expr(ExprStep::FinishRparen { node }));
            for item in list.iter().rev() {
                driver.push_step(LowerStep::AttachAndUnion { parent: node });
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(item, Role::None)));
            }
        }
        InTarget::Subquery(subquery) => {
            driver.push_step(LowerStep::Expr(ExprStep::FinishInSubquery {
                target_node,
                role,
            }));
            driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Body,
            )));
        }
        InTarget::Unnest(inner) => {
            driver.push_step(LowerStep::Expr(ExprStep::FinishInUnnest {
                target_node,
                role,
            }));
            driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(inner, Role::None)));
        }
        InTarget::Table { name, .. } => {
            let span =
                LowerCtx::union_spans(ctx.node_span(target_node), ctx.object_name_span(name));
            let node = ctx.alloc_node(
                Node::InListExpr,
                role,
                span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            ctx.attach_child(node, target_node);
            driver.push_node(node);
        }
    }
    Ok(())
}

/// Allocate `Node::CaseExpr` and push its operand, `WHEN` branches, and `ELSE` branch onto `driver`.
pub(super) fn enter_case<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    spec: &CaseSpec<'a>,
    role: Role,
) {
    let span = LowerCtx::union_spans(spec.case_span, spec.end_span);
    let node = ctx.alloc_node(
        Node::CaseExpr,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let OptionalExpr::Present(else_expr) = spec.else_result {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::FinishElseBranch));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            else_expr,
            Role::Result,
        )));
    }
    for branch in spec.conditions.iter().rev() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::FinishWhenBranch));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.result,
            Role::Result,
        )));
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            &branch.condition,
            Role::Condition,
        )));
    }
    if let OptionalExpr::Present(op_expr) = spec.operand {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(op_expr, Role::Operand)));
    }
}

/// Schedule one `FunctionArguments` group onto `driver` attached to `func_node`.
fn push_function_arguments<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func_node: SqlNode,
    args: &'a FunctionArguments,
) {
    match args {
        FunctionArguments::None => {}
        FunctionArguments::Subquery(subquery) => {
            driver.push_step(LowerStep::AttachAndUnion { parent: func_node });
            driver.push_step(LowerStep::Query(QueryStep::EnterQuery(
                subquery,
                Role::Argument,
            )));
        }
        FunctionArguments::List(list) => {
            let lparen = syntax_types::kind_bits(Kind::Token(SqlToken::LParen));
            let span = ctx.node_span(func_node);
            if let SpanLookup::Found(open_paren) = ctx.find_next_token(span.end, lparen) {
                ctx.set_span(func_node, LowerCtx::union_spans(span, open_paren));
            }
            driver.push_step(LowerStep::Expr(ExprStep::FinishRparen { node: func_node }));
            for arg in list.args.iter().rev() {
                driver.push_step(LowerStep::Expr(ExprStep::EnterFunctionArg {
                    func_node,
                    arg,
                }));
            }
        }
    }
}

/// Allocate `Node::FunctionCall` and push its arguments, filter, within-group, and window onto `driver`.
pub(super) fn enter_function<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func: &'a Function,
    role: Role,
) {
    let span = ctx.object_name_span(&func.name);
    let ObjectNames { simple, qualified } = ctx.intern_object_name(&func.name);
    let node = ctx.alloc_node(
        Node::FunctionCall,
        role,
        span,
        NodeOperator::Absent,
        simple,
        qualified,
    );
    driver.push_step(LowerStep::EmitNode(node));
    if let Some(window) = func.over.as_ref() {
        driver.push_step(LowerStep::Expr(ExprStep::EnterWindow {
            func_node: node,
            window,
        }));
    }
    if let Some(filter) = func.filter.as_ref() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(
            filter,
            Role::Condition,
        )));
    }
    if !func.within_group.is_empty() {
        driver.push_step(LowerStep::AttachAndUnion { parent: node });
        driver.push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
            &func.within_group,
        )));
    }
    push_function_arguments(ctx, driver, node, &func.args);
    push_function_arguments(ctx, driver, node, &func.parameters);
}

/// Push an expression argument onto `driver` or lower a wildcard argument directly onto `func_node`.
pub(super) fn enter_function_arg<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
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
        driver.push_step(LowerStep::AttachAndUnion { parent: func_node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Argument)));
    } else {
        lower_expr_nodes::lower_wildcard_arg(ctx, func_node, arg_expr);
    }
    if let OptionalExpr::Present(name_expr) = named_expr {
        driver.push_step(LowerStep::AttachAndUnion { parent: func_node });
        driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(name_expr, Role::None)));
    }
}

/// Push a `WindowSpec`'s partition/order expressions onto `driver` or lower a named window directly.
pub(super) fn enter_window<'a>(
    ctx: &mut LowerCtx<'_>,
    driver: &mut LowerDriver<'a>,
    func_node: SqlNode,
    window: &'a WindowType,
) {
    match window {
        WindowType::WindowSpec(spec) => {
            let after = ctx.node_span(func_node).end;
            let order_by = if spec.order_by.is_empty() {
                OrderByPresence::Absent
            } else {
                OrderByPresence::Present
            };
            driver.push_step(LowerStep::Expr(ExprStep::FinishWindowSpec {
                func_node,
                after,
                part_count: spec.partition_by.len(),
                order_by,
            }));
            if !spec.order_by.is_empty() {
                driver.push_step(LowerStep::Clause(ClauseStep::EnterOrderByList(
                    &spec.order_by,
                )));
            }
            for part in spec.partition_by.iter().rev() {
                driver.push_step(LowerStep::Expr(ExprStep::EnterExpr(part, Role::None)));
            }
        }
        WindowType::NamedWindow(ident) => {
            lower_expr_nodes::lower_named_window(ctx, func_node, ident);
        }
    }
}
