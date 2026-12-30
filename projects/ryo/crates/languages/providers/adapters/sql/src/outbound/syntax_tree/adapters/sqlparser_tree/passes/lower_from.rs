//! Iterative `FROM`, `TableWithJoins`, `TableFactor`, and `JOIN` AST lowering steps.

use super::super::constants::{
    JOIN_ANTI, JOIN_ARRAY, JOIN_ASOF, JOIN_BARE, JOIN_CROSS, JOIN_CROSS_APPLY, JOIN_FULL_OUTER,
    JOIN_INNER, JOIN_LEFT, JOIN_LEFT_OUTER, JOIN_NATURAL, JOIN_OUTER_APPLY, JOIN_RIGHT,
    JOIN_RIGHT_OUTER, JOIN_SEMI, JOIN_STRAIGHT, KW_ANTI, KW_APPLY, KW_ASOF, KW_CROSS, KW_FROM,
    KW_FULL, KW_GLOBAL, KW_INNER, KW_JOIN, KW_LEFT, KW_NATURAL, KW_ON, KW_OUTER, KW_RIGHT, KW_SEMI,
    KW_STRAIGHT_JOIN, KW_USING,
};
use super::super::types::{
    DecodedRange, LowerError, NodeLink, ObjectNames, SpanLookup, SqlLabel, StackCount,
    TokenLookback,
};
use super::builder::SqlLowerCtx;
use super::lower_from_factors;
use super::lower_state::{
    ExprStep, FromStep, JoinOnPresence, LowerStep, Lowerer, OptionalTableAlias,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{Join, JoinConstraint, JoinOperator, TableWithJoins};

/// Extracted SQL join constraint reference.
enum JoinConstraintRef<'a> {
    /// Join has no `ON` or `USING` constraint.
    Absent,
    /// Join carries a `JoinConstraint`.
    Present(&'a JoinConstraint),
}

/// Classified join kind label paired with its constraint reference.
struct JoinKindInfo<'a> {
    /// Canonical join type label (`inner`, `left`, `right`, `bare`, etc.).
    label: SqlLabel,
    /// Optional `ON` / `USING` constraint.
    constraint: JoinConstraintRef<'a>,
}

/// Execute one iterative FROM/JOIN lowering step on `lo.driver`.
///
/// # Errors
/// Returns [`LowerError`] on any value-stack underflow.
pub(super) fn step_from<'a>(
    lo: &mut Lowerer<'a, '_, '_>,
    step: FromStep<'a>,
) -> Result<(), LowerError> {
    match step {
        FromStep::EnterFrom(tables) => {
            lo.driver.push_step(LowerStep::From(FromStep::FinishFrom {
                count: StackCount(tables.len()),
            }));
            for twj in tables.iter().rev() {
                lo.driver
                    .push_step(LowerStep::From(FromStep::EnterTwj(twj)));
            }
        }
        FromStep::FinishFrom { count } => finish_from(lo, count)?,
        FromStep::EnterTwj(twj) => enter_twj(lo, twj),
        FromStep::FinishTwj { join_count } => finish_twj(lo, join_count)?,
        FromStep::EnterFactor(factor, role) => {
            lower_from_factors::enter_table_factor(lo, factor, role)?;
        }
        FromStep::FinishDerived { role, alias } => finish_derived(lo, role, alias)?,
        FromStep::FinishNestedJoin { role, alias } => finish_nested_join(lo, role, alias)?,
        FromStep::EnterJoin(join) => enter_join(lo, join),
        FromStep::FinishJoin { join, on } => finish_join(lo, join, on)?,
    }
    Ok(())
}

/// Allocate `Node::FromClause` from `count` lowered `TableWithJoins` nodes on `results`.
pub(super) fn finish_from(
    lo: &mut Lowerer<'_, '_, '_>,
    count: StackCount,
) -> Result<(), LowerError> {
    let base = lo.driver.checked_base(count)?;
    let mut span = ByteSpan {
        start: lo.ctx.bom,
        end: lo.ctx.bom,
    };
    if let Some(children) = lo.driver.results.get(base.0..) {
        for &child in children {
            span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(child));
        }
    }
    if let SpanLookup::Found(kw_span) = lo.ctx.find_prev_keyword(span.start, SqlLabel(KW_FROM)) {
        span = SqlLowerCtx::union_spans(kw_span, span);
    }
    let node = lo.ctx.alloc_node(
        Node::FromClause,
        Role::From,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let Some(children) = lo.driver.results.get(base.0..) {
        for &child in children {
            lo.ctx.attach_child(node, child);
        }
    }
    lo.driver.truncate_results(base);
    lo.driver.push_node(node);
    Ok(())
}

/// Schedule lowering of `twj`'s primary relation and all `JOIN`s onto `lo.driver`.
pub(super) fn enter_twj<'a>(lo: &mut Lowerer<'a, '_, '_>, twj: &'a TableWithJoins) {
    lo.driver.push_step(LowerStep::From(FromStep::FinishTwj {
        join_count: StackCount(twj.joins.len()),
    }));
    for join in twj.joins.iter().rev() {
        lo.driver
            .push_step(LowerStep::From(FromStep::EnterJoin(join)));
    }
    lo.driver.push_step(LowerStep::From(FromStep::EnterFactor(
        &twj.relation,
        Role::Relation,
    )));
}

/// Allocate `Node::TableWithJoins` from `1 + join_count` lowered child nodes on `results`.
pub(super) fn finish_twj(
    lo: &mut Lowerer<'_, '_, '_>,
    join_count: StackCount,
) -> Result<(), LowerError> {
    let total = StackCount(join_count.0.saturating_add(1_usize));
    let base = lo.driver.checked_base(total)?;
    let rel = *lo
        .driver
        .results
        .get(base.0)
        .ok_or(LowerError::EmptyValueStack)?;
    let mut span = lo.ctx.node_span(rel);
    if let Some(rest) = lo.driver.results.get(base.0.saturating_add(1_usize)..) {
        for &child in rest {
            span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(child));
        }
    }
    let node = lo.ctx.alloc_node(
        Node::TableWithJoins,
        Role::None,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    if let Some(children) = lo.driver.results.get(base.0..) {
        for &child in children {
            lo.ctx.attach_child(node, child);
        }
    }
    lo.driver.truncate_results(base);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize a `TableFactor::Derived` from its lowered subquery on `results`.
pub(super) fn finish_derived(
    lo: &mut Lowerer<'_, '_, '_>,
    role: Role,
    alias: OptionalTableAlias<'_>,
) -> Result<(), LowerError> {
    let query_node = lo.driver.pop_node()?;
    let span = lo.ctx.wrap_parens(lo.ctx.node_span(query_node));
    let node = lo.ctx.alloc_node(
        Node::DerivedTable,
        role,
        span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, query_node);
    lower_from_factors::attach_optional_alias(lo, node, alias);
    lo.driver.push_node(node);
    Ok(())
}

/// Finalize a lowered `TableFactor::NestedJoin` by setting its field role and optional alias.
pub(super) fn finish_nested_join(
    lo: &mut Lowerer<'_, '_, '_>,
    role: Role,
    alias: OptionalTableAlias<'_>,
) -> Result<(), LowerError> {
    let inner = lo.driver.pop_node()?;
    lo.ctx.set_field(inner, role);
    lower_from_factors::attach_optional_alias(lo, inner, alias);
    lo.driver.push_node(inner);
    Ok(())
}

/// Schedule lowering of one `Join`'s relation factor and optional `ON` expression onto `lo.driver`.
pub(super) fn enter_join<'a>(lo: &mut Lowerer<'a, '_, '_>, join: &'a Join) {
    let info = classify_join(&join.join_operator);
    if let JoinConstraintRef::Present(JoinConstraint::On(expr)) = info.constraint {
        lo.driver.push_step(LowerStep::From(FromStep::FinishJoin {
            join,
            on: JoinOnPresence::Present,
        }));
        lo.driver
            .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Condition)));
    } else {
        lo.driver.push_step(LowerStep::From(FromStep::FinishJoin {
            join,
            on: JoinOnPresence::Absent,
        }));
    }
    lo.driver.push_step(LowerStep::From(FromStep::EnterFactor(
        &join.relation,
        Role::Relation,
    )));
}

/// Finalize one `JOIN` clause and its `ON` / `USING` constraint after its relation is lowered.
pub(super) fn finish_join(
    lo: &mut Lowerer<'_, '_, '_>,
    join: &Join,
    on: JoinOnPresence,
) -> Result<(), LowerError> {
    let on_cond = match on {
        JoinOnPresence::Present => NodeLink::Node(lo.driver.pop_node()?),
        JoinOnPresence::Absent => NodeLink::None,
    };
    let rel_node = lo.driver.pop_node()?;
    let rel_span = lo.ctx.node_span(rel_node);
    let mut span = rel_span;

    let join_start = find_join_header_start(lo.ctx, rel_span.start);
    if join_start < span.start {
        span.start = join_start;
    }

    let info = classify_join(&join.join_operator);
    let name = lo.ctx.intern_label(info.label);
    let constraint_node = match on_cond {
        NodeLink::Node(cond) => {
            let cond_span = lo.ctx.node_span(cond);
            let on_span = match lo.ctx.find_prev_keyword(cond_span.start, SqlLabel(KW_ON)) {
                SpanLookup::Found(kw_span) => SqlLowerCtx::union_spans(kw_span, cond_span),
                SpanLookup::Absent => cond_span,
            };
            let on_node = lo.ctx.alloc_node(
                Node::JoinOn,
                Role::Constraint,
                on_span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            lo.ctx.attach_child(on_node, cond);
            NodeLink::Node(on_node)
        }
        NodeLink::None => match info.constraint {
            JoinConstraintRef::Present(constraint) => {
                lower_non_on_join_constraint(lo, constraint, span.end)
            }
            JoinConstraintRef::Absent => NodeLink::None,
        },
    };
    if let NodeLink::Node(cnode) = constraint_node {
        span = SqlLowerCtx::union_spans(span, lo.ctx.node_span(cnode));
    }

    let node = lo.ctx.alloc_node(
        Node::Join,
        Role::None,
        span,
        NodeOperator::Absent,
        name,
        DecodedRange::Absent,
    );
    lo.ctx.attach_child(node, rel_node);
    if let NodeLink::Node(cnode) = constraint_node {
        lo.ctx.attach_child(node, cnode);
    }
    lo.driver.push_node(node);
    Ok(())
}

/// Lower a leaf `USING (...)` join constraint without recursion.
pub(super) fn lower_non_on_join_constraint(
    lo: &mut Lowerer<'_, '_, '_>,
    constraint: &JoinConstraint,
    fallback_end: Offset,
) -> NodeLink {
    match constraint {
        JoinConstraint::Using(cols) | JoinConstraint::UsingAlias(cols, _) => {
            let mut using_span = ByteSpan {
                start: fallback_end,
                end: fallback_end,
            };
            let mut col_nodes = Vec::with_capacity(cols.len());
            for obj in cols {
                let col_span = lo.ctx.object_name_span(obj);
                let ObjectNames { simple, qualified } = lo.ctx.intern_object_name(obj);
                let col_node = lo.ctx.alloc_node(
                    Node::ColumnRef,
                    Role::None,
                    col_span,
                    NodeOperator::Absent,
                    simple,
                    qualified,
                );
                using_span = SqlLowerCtx::union_spans(using_span, col_span);
                col_nodes.push(col_node);
            }
            if let SpanLookup::Found(using_kw) = lo.ctx.scan_prev_keyword(
                using_span.start,
                SqlLabel(KW_USING),
                TokenLookback(3_usize),
            ) {
                using_span = SqlLowerCtx::union_spans(using_kw, using_span);
            }
            let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
            if let SpanLookup::Found(close_paren) = lo.ctx.find_next_token(using_span.end, rparen) {
                using_span = SqlLowerCtx::union_spans(using_span, close_paren);
            }
            let using_node = lo.ctx.alloc_node(
                Node::JoinUsing,
                Role::Constraint,
                using_span,
                NodeOperator::Absent,
                DecodedRange::Absent,
                DecodedRange::Absent,
            );
            for col_node in col_nodes {
                lo.ctx.attach_child(using_node, col_node);
            }
            NodeLink::Node(using_node)
        }
        JoinConstraint::On(_) | JoinConstraint::Natural | JoinConstraint::None => NodeLink::None,
    }
}

/// Find the byte offset of the first keyword introducing a `JOIN` immediately before `rel_start`.
fn find_join_header_start(ctx: &SqlLowerCtx<'_>, rel_start: Offset) -> Offset {
    let idx = ctx
        .storage
        .lexemes
        .partition_point(|lex| lex.span.end <= rel_start);
    let kw_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Keyword));
    let mut start = rel_start;
    let mut found_join = false;
    if let Some(prefix) = ctx.storage.lexemes.get(..idx) {
        for lex in prefix.iter().rev() {
            if lex.significance == TokenSignificance::Trivia {
                continue;
            }
            if lex.kind != kw_kind {
                break;
            }
            let text = ctx.raw_text(lex.span).0;
            if text.eq_ignore_ascii_case(KW_JOIN) || text.eq_ignore_ascii_case(KW_APPLY) {
                start = lex.span.start;
                found_join = true;
                continue;
            }
            let is_modifier = text.eq_ignore_ascii_case(KW_INNER)
                || text.eq_ignore_ascii_case(KW_LEFT)
                || text.eq_ignore_ascii_case(KW_RIGHT)
                || text.eq_ignore_ascii_case(KW_FULL)
                || text.eq_ignore_ascii_case(KW_OUTER)
                || text.eq_ignore_ascii_case(KW_CROSS)
                || text.eq_ignore_ascii_case(KW_NATURAL)
                || text.eq_ignore_ascii_case(KW_SEMI)
                || text.eq_ignore_ascii_case(KW_ANTI)
                || text.eq_ignore_ascii_case(KW_STRAIGHT_JOIN)
                || text.eq_ignore_ascii_case(KW_GLOBAL)
                || text.eq_ignore_ascii_case(KW_ASOF);
            if found_join && is_modifier {
                start = lex.span.start;
                continue;
            }
            break;
        }
    }
    start
}

/// Classify a `sqlparser::ast::JoinOperator` into its canonical SQL join kind and constraint.
fn classify_join(op: &JoinOperator) -> JoinKindInfo<'_> {
    match op {
        JoinOperator::Join(constraint) => {
            let label = if matches!(constraint, JoinConstraint::Natural) {
                SqlLabel(JOIN_NATURAL)
            } else {
                SqlLabel(JOIN_BARE)
            };
            JoinKindInfo {
                label,
                constraint: JoinConstraintRef::Present(constraint),
            }
        }
        JoinOperator::Inner(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_INNER),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::Left(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_LEFT),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::LeftOuter(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_LEFT_OUTER),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::Right(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_RIGHT),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::RightOuter(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_RIGHT_OUTER),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::FullOuter(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_FULL_OUTER),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::CrossJoin(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_CROSS),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::Semi(constraint)
        | JoinOperator::LeftSemi(constraint)
        | JoinOperator::RightSemi(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_SEMI),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::Anti(constraint)
        | JoinOperator::LeftAnti(constraint)
        | JoinOperator::RightAnti(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_ANTI),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::CrossApply => JoinKindInfo {
            label: SqlLabel(JOIN_CROSS_APPLY),
            constraint: JoinConstraintRef::Absent,
        },
        JoinOperator::OuterApply => JoinKindInfo {
            label: SqlLabel(JOIN_OUTER_APPLY),
            constraint: JoinConstraintRef::Absent,
        },
        JoinOperator::AsOf { constraint, .. } => JoinKindInfo {
            label: SqlLabel(JOIN_ASOF),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::StraightJoin(constraint) => JoinKindInfo {
            label: SqlLabel(JOIN_STRAIGHT),
            constraint: JoinConstraintRef::Present(constraint),
        },
        JoinOperator::ArrayJoin | JoinOperator::LeftArrayJoin | JoinOperator::InnerArrayJoin => {
            JoinKindInfo {
                label: SqlLabel(JOIN_ARRAY),
                constraint: JoinConstraintRef::Absent,
            }
        }
    }
}
