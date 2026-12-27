//! Iterative `FROM`, `TableWithJoins`, `TableFactor`, `TableAlias`, and `JOIN` AST lowering steps.

use super::super::constants::{
    JOIN_ANTI, JOIN_ARRAY, JOIN_ASOF, JOIN_BARE, JOIN_CROSS, JOIN_CROSS_APPLY, JOIN_FULL_OUTER,
    JOIN_INNER, JOIN_LEFT, JOIN_LEFT_OUTER, JOIN_NATURAL, JOIN_OUTER_APPLY, JOIN_RIGHT,
    JOIN_RIGHT_OUTER, JOIN_SEMI, JOIN_STRAIGHT, KW_ANTI, KW_APPLY, KW_AS, KW_ASOF, KW_CROSS,
    KW_FROM, KW_FULL, KW_GLOBAL, KW_INNER, KW_JOIN, KW_LEFT, KW_NATURAL, KW_ON, KW_OUTER, KW_RIGHT,
    KW_SEMI, KW_STRAIGHT_JOIN, KW_USING,
};
use super::super::types::{
    DecodedRange, LowerError, NodeLink, ObjectNames, SpanLookup, SqlLabel, SqlNode, SqlSlice,
    TokenLookback,
};
use super::builder::LowerCtx;
use super::lower_driver::{LowerStep, Lowerer};
use super::lower_expr::ExprStep;
use super::lower_from_factors;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, TokenSignificance};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::{Join, JoinConstraint, JoinOperator, TableAlias, TableFactor, TableWithJoins};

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

/// Whether a `Join` scheduled a `JoinConstraint::On` expression onto the driver value stack.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum JoinOnPresence {
    /// No `ON` condition expression was pushed onto `results`.
    Absent,
    /// One `ON` condition expression sits above the join relation on `results`.
    Present,
}

/// Closed optional `TableAlias` reference for derived table and nested join finalization.
#[derive(Clone, Copy)]
pub(super) enum OptionalTableAlias<'a> {
    /// Table alias is omitted.
    Absent,
    /// Table alias is present.
    Present(&'a TableAlias),
}

/// Pending work item for iterative `FROM`, `TableWithJoins`, `TableFactor`, and `Join` lowering.
#[derive(Clone, Copy)]
pub(super) enum FromStep<'a> {
    /// Lower a `FROM table_with_joins, ...` clause and push its `SqlNode` onto `results`.
    EnterFrom(&'a [TableWithJoins]),
    /// Allocate `Node::FromClause` from `count` lowered `TableWithJoins` children on `results`.
    FinishFrom {
        /// Number of lowered `TableWithJoins` items on `results`.
        count: usize,
    },
    /// Lower one `TableWithJoins` subtree and push its `SqlNode` onto `results`.
    EnterTwj(&'a TableWithJoins),
    /// Allocate `Node::TableWithJoins` from `1 + join_count` lowered children on `results`.
    FinishTwj {
        /// Number of `Join` children following the primary relation.
        join_count: usize,
    },
    /// Lower one `TableFactor` with `role` and push its `SqlNode` onto `results`.
    EnterFactor(&'a TableFactor, Role),
    /// Finalize a `TableFactor::Derived` from its lowered subquery on `results`.
    FinishDerived {
        /// Structural role assigned to the `DerivedTable` node.
        role: Role,
        /// Optional trailing table alias on the derived table.
        alias: OptionalTableAlias<'a>,
    },
    /// Finalize a `TableFactor::NestedJoin` by updating its role and attaching an optional alias.
    FinishNestedJoin {
        /// Structural role assigned to the nested `TableWithJoins` node.
        role: Role,
        /// Optional trailing table alias on the parenthesized join.
        alias: OptionalTableAlias<'a>,
    },
    /// Lower one `Join` clause and push its `SqlNode` onto `results`.
    EnterJoin(&'a Join),
    /// Finalize a `Join` after its relation (and optional `ON` condition) has been lowered.
    FinishJoin {
        /// Borrowed `Join` AST item.
        join: &'a Join,
        /// Whether an `ON` condition sits atop `results` above the join relation.
        on: JoinOnPresence,
    },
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
                count: tables.len(),
            }));
            for twj in tables.iter().rev() {
                lo.driver
                    .push_step(LowerStep::From(FromStep::EnterTwj(twj)));
            }
        }
        FromStep::FinishFrom { count } => FromLower(lo).finish_from(count)?,
        FromStep::EnterTwj(twj) => FromLower(lo).enter_twj(twj),
        FromStep::FinishTwj { join_count } => FromLower(lo).finish_twj(join_count)?,
        FromStep::EnterFactor(factor, role) => {
            lower_from_factors::enter_table_factor(lo, factor, role)?;
        }
        FromStep::FinishDerived { role, alias } => FromLower(lo).finish_derived(role, alias)?,
        FromStep::FinishNestedJoin { role, alias } => {
            FromLower(lo).finish_nested_join(role, alias)?;
        }
        FromStep::EnterJoin(join) => FromLower(lo).enter_join(join),
        FromStep::FinishJoin { join, on } => FromLower(lo).finish_join(join, on)?,
    }
    Ok(())
}

/// Attach an optional `TableAlias` directly onto `node` and union its span.
pub(super) fn attach_optional_alias(
    lo: &mut Lowerer<'_, '_, '_>,
    node: SqlNode,
    alias: OptionalTableAlias<'_>,
) {
    FromLower(lo).attach_optional_alias(node, alias);
}

/// Module-local FROM/JOIN lowering cursor wrapping `Lowerer`.
struct FromLower<'b, 'a, 'ctx, 'src>(&'b mut Lowerer<'a, 'ctx, 'src>);

impl<'a> FromLower<'_, 'a, '_, '_> {
    /// Allocate `Node::FromClause` from `count` lowered `TableWithJoins` nodes on `results`.
    fn finish_from(&mut self, count: usize) -> Result<(), LowerError> {
        let base = self.0.driver.checked_base(count)?;
        let mut span = ByteSpan {
            start: self.0.ctx.bom,
            end: self.0.ctx.bom,
        };
        if let Some(children) = self.0.driver.results.get(base..) {
            for &child in children {
                span = LowerCtx::union_spans(span, self.0.ctx.node_span(child));
            }
        }
        if let SpanLookup::Found(kw_span) =
            self.0.ctx.find_prev_keyword(span.start, SqlLabel(KW_FROM))
        {
            span = LowerCtx::union_spans(kw_span, span);
        }
        let node = self.0.ctx.alloc_node(
            Node::FromClause,
            Role::From,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        if let Some(children) = self.0.driver.results.get(base..) {
            for &child in children {
                self.0.ctx.attach_child(node, child);
            }
        }
        self.0.driver.truncate_results(base);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Schedule lowering of `twj`'s primary relation and all `JOIN`s onto `self.0.driver`.
    fn enter_twj(&mut self, twj: &'a TableWithJoins) {
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::FinishTwj {
                join_count: twj.joins.len(),
            }));
        for join in twj.joins.iter().rev() {
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::EnterJoin(join)));
        }
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::EnterFactor(
                &twj.relation,
                Role::Relation,
            )));
    }

    /// Allocate `Node::TableWithJoins` from `1 + join_count` lowered child nodes on `results`.
    fn finish_twj(&mut self, join_count: usize) -> Result<(), LowerError> {
        let total = join_count.saturating_add(1_usize);
        let base = self.0.driver.checked_base(total)?;
        let rel = *self
            .0
            .driver
            .results
            .get(base)
            .ok_or(LowerError::EmptyValueStack)?;
        let mut span = self.0.ctx.node_span(rel);
        if let Some(rest) = self.0.driver.results.get(base.saturating_add(1_usize)..) {
            for &child in rest {
                span = LowerCtx::union_spans(span, self.0.ctx.node_span(child));
            }
        }
        let node = self.0.ctx.alloc_node(
            Node::TableWithJoins,
            Role::None,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        if let Some(children) = self.0.driver.results.get(base..) {
            for &child in children {
                self.0.ctx.attach_child(node, child);
            }
        }
        self.0.driver.truncate_results(base);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Attach an optional `TableAlias` directly onto `node` and union its span.
    pub(super) fn attach_optional_alias(&mut self, node: SqlNode, alias: OptionalTableAlias<'_>) {
        if let OptionalTableAlias::Present(tbl_alias) = alias {
            let alias_node = self.lower_table_alias(tbl_alias);
            let span =
                LowerCtx::union_spans(self.0.ctx.node_span(node), self.0.ctx.node_span(alias_node));
            self.0.ctx.set_span(node, span);
            self.0.ctx.attach_child(node, alias_node);
        }
    }

    /// Finalize a `TableFactor::Derived` from its lowered subquery on `results`.
    fn finish_derived(
        &mut self,
        role: Role,
        alias: OptionalTableAlias<'_>,
    ) -> Result<(), LowerError> {
        let query_node = self.0.driver.pop_node()?;
        let span = self.0.ctx.wrap_parens(self.0.ctx.node_span(query_node));
        let node = self.0.ctx.alloc_node(
            Node::DerivedTable,
            role,
            span,
            NodeOperator::Absent,
            DecodedRange::Absent,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, query_node);
        self.attach_optional_alias(node, alias);
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Finalize a lowered `TableFactor::NestedJoin` by setting its field role and optional alias.
    fn finish_nested_join(
        &mut self,
        role: Role,
        alias: OptionalTableAlias<'_>,
    ) -> Result<(), LowerError> {
        let inner = self.0.driver.pop_node()?;
        self.0.ctx.set_field(inner, role);
        self.attach_optional_alias(inner, alias);
        self.0.driver.push_node(inner);
        Ok(())
    }

    /// Lower a `TableAlias` (`[AS] name [(cols)]`).
    fn lower_table_alias(&mut self, alias: &TableAlias) -> SqlNode {
        let mut span = self.0.ctx.table_alias_span(alias);
        if alias.explicit
            && let SpanLookup::Found(as_kw) =
                self.0.ctx.find_prev_keyword(span.start, SqlLabel(KW_AS))
        {
            span = LowerCtx::union_spans(as_kw, span);
        }
        let name = self.0.ctx.intern_text(SqlSlice(alias.name.value.as_str()));
        self.0.ctx.alloc_node(
            Node::TableAlias,
            Role::Alias,
            span,
            NodeOperator::Absent,
            name,
            DecodedRange::Absent,
        )
    }

    /// Schedule lowering of one `Join`'s relation factor and optional `ON` expression onto `self.0.driver`.
    fn enter_join(&mut self, join: &'a Join) {
        let info = classify_join(&join.join_operator);
        if let JoinConstraintRef::Present(JoinConstraint::On(expr)) = info.constraint {
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::FinishJoin {
                    join,
                    on: JoinOnPresence::Present,
                }));
            self.0
                .driver
                .push_step(LowerStep::Expr(ExprStep::EnterExpr(expr, Role::Condition)));
        } else {
            self.0
                .driver
                .push_step(LowerStep::From(FromStep::FinishJoin {
                    join,
                    on: JoinOnPresence::Absent,
                }));
        }
        self.0
            .driver
            .push_step(LowerStep::From(FromStep::EnterFactor(
                &join.relation,
                Role::Relation,
            )));
    }

    /// Finalize one `JOIN` clause and its `ON` / `USING` constraint after its relation is lowered.
    fn finish_join(&mut self, join: &Join, on: JoinOnPresence) -> Result<(), LowerError> {
        let on_cond = match on {
            JoinOnPresence::Present => NodeLink::Node(self.0.driver.pop_node()?),
            JoinOnPresence::Absent => NodeLink::None,
        };
        let rel_node = self.0.driver.pop_node()?;
        let rel_span = self.0.ctx.node_span(rel_node);
        let mut span = rel_span;

        let join_start = find_join_header_start(self.0.ctx, rel_span.start);
        if join_start < span.start {
            span.start = join_start;
        }

        let info = classify_join(&join.join_operator);
        let name = self.0.ctx.intern_label(info.label);
        let constraint_node = match on_cond {
            NodeLink::Node(cond) => {
                let cond_span = self.0.ctx.node_span(cond);
                let on_span = match self
                    .0
                    .ctx
                    .find_prev_keyword(cond_span.start, SqlLabel(KW_ON))
                {
                    SpanLookup::Found(kw_span) => LowerCtx::union_spans(kw_span, cond_span),
                    SpanLookup::Absent => cond_span,
                };
                let on_node = self.0.ctx.alloc_node(
                    Node::JoinOn,
                    Role::Constraint,
                    on_span,
                    NodeOperator::Absent,
                    DecodedRange::Absent,
                    DecodedRange::Absent,
                );
                self.0.ctx.attach_child(on_node, cond);
                NodeLink::Node(on_node)
            }
            NodeLink::None => match info.constraint {
                JoinConstraintRef::Present(constraint) => {
                    self.lower_non_on_join_constraint(constraint, span.end)
                }
                JoinConstraintRef::Absent => NodeLink::None,
            },
        };
        if let NodeLink::Node(cnode) = constraint_node {
            span = LowerCtx::union_spans(span, self.0.ctx.node_span(cnode));
        }

        let node = self.0.ctx.alloc_node(
            Node::Join,
            Role::None,
            span,
            NodeOperator::Absent,
            name,
            DecodedRange::Absent,
        );
        self.0.ctx.attach_child(node, rel_node);
        if let NodeLink::Node(cnode) = constraint_node {
            self.0.ctx.attach_child(node, cnode);
        }
        self.0.driver.push_node(node);
        Ok(())
    }

    /// Lower a leaf `USING (...)` join constraint without recursion.
    fn lower_non_on_join_constraint(
        &mut self,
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
                    let col_span = self.0.ctx.object_name_span(obj);
                    let ObjectNames { simple, qualified } = self.0.ctx.intern_object_name(obj);
                    let col_node = self.0.ctx.alloc_node(
                        Node::ColumnRef,
                        Role::None,
                        col_span,
                        NodeOperator::Absent,
                        simple,
                        qualified,
                    );
                    using_span = LowerCtx::union_spans(using_span, col_span);
                    col_nodes.push(col_node);
                }
                if let SpanLookup::Found(using_kw) = self.0.ctx.scan_prev_keyword(
                    using_span.start,
                    SqlLabel(KW_USING),
                    TokenLookback(3_usize),
                ) {
                    using_span = LowerCtx::union_spans(using_kw, using_span);
                }
                let rparen = syntax_types::kind_bits(Kind::Token(SqlToken::RParen));
                if let SpanLookup::Found(close_paren) =
                    self.0.ctx.find_next_token(using_span.end, rparen)
                {
                    using_span = LowerCtx::union_spans(using_span, close_paren);
                }
                let using_node = self.0.ctx.alloc_node(
                    Node::JoinUsing,
                    Role::Constraint,
                    using_span,
                    NodeOperator::Absent,
                    DecodedRange::Absent,
                    DecodedRange::Absent,
                );
                for col_node in col_nodes {
                    self.0.ctx.attach_child(using_node, col_node);
                }
                NodeLink::Node(using_node)
            }
            JoinConstraint::On(_) | JoinConstraint::Natural | JoinConstraint::None => {
                NodeLink::None
            }
        }
    }
}

/// Find the byte offset of the first keyword introducing a `JOIN` immediately before `rel_start`.
fn find_join_header_start(ctx: &LowerCtx<'_>, rel_start: Offset) -> Offset {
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
