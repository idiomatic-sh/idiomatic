//! Single shared iterative worklist driver unifying all SQL AST lowering modules.

use super::super::types::{LowerError, SqlLabel, SqlNode, TokenLookback};
use super::builder::LowerCtx;
use super::lower;
use super::lower_expr::{self, ExprStep};
use super::lower_from::{self, FromStep};
use super::lower_query::{self, QueryStep};
use super::lower_query_clauses::{self, ClauseStep};
use sqlparser::ast::Statement;

/// Unified pending work item across statement, query, clause, FROM/JOIN, and expression lowering.
pub(super) enum LowerStep<'a> {
    /// Pop one lowered child from `results`, union its span into `parent`, and attach it.
    AttachAndUnion {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Pop one lowered child from `results` and attach it to `parent` without changing `parent`'s span.
    AttachOnly {
        /// Pre-allocated parent node receiving the lowered child.
        parent: SqlNode,
    },
    /// Anchor a statement node's leading prefix keyword or keyword-only span after its children lower.
    FinishStmtPrefix {
        /// Pre-allocated statement node receiving its anchored span.
        node: SqlNode,
        /// Leading SQL keyword expected at the statement start.
        keyword: SqlLabel,
        /// Maximum significant tokens to look back from the first child span.
        lookback: TokenLookback,
    },
    /// Push a pre-allocated node onto `results` once all scheduled children have been attached.
    EmitNode(SqlNode),
    /// Lower one top-level SQL `Statement` and push its resulting `SqlNode` onto `results`.
    EnterStatement(&'a Statement),
    /// Execute one query, CTE, `SetExpr`, `Select`, or `SelectItem` step.
    Query(QueryStep<'a>),
    /// Execute one `WHERE`, `HAVING`, `GROUP BY`, `ORDER BY`, or `LIMIT`/`OFFSET` clause step.
    Clause(ClauseStep<'a>),
    /// Execute one `FROM`, `TableWithJoins`, `TableFactor`, or `Join` step.
    From(FromStep<'a>),
    /// Execute one SQL expression, function call, `CASE`, `CAST`, or window step.
    Expr(ExprStep<'a>),
}

/// Cohesive lowering cursor pairing the arena builder context and iterative worklist driver.
pub(super) struct Lowerer<'a, 'ctx, 'src> {
    /// Mutable lowering context owning the SQL tree arena and source.
    pub(super) ctx: &'ctx mut LowerCtx<'src>,
    /// Shared iterative worklist and value stack.
    pub(super) driver: &'ctx mut LowerDriver<'a>,
}

/// Explicit iterative worklist and value stack driving all SQL lowering with zero native recursion.
pub(super) struct LowerDriver<'a> {
    /// LIFO worklist of pending lowering steps across all SQL AST constructs.
    pub(super) stack: Vec<LowerStep<'a>>,
    /// Value stack of lowered `SqlNode` handles awaiting parent assembly.
    pub(super) results: Vec<SqlNode>,
}

impl<'a> LowerDriver<'a> {
    /// Create an empty iterative lowering driver.
    pub(super) const fn new() -> Self {
        Self {
            stack: Vec::new(),
            results: Vec::new(),
        }
    }

    /// Push one pending step onto the worklist stack.
    #[inline]
    pub(super) fn push_step(&mut self, step: LowerStep<'a>) {
        self.stack.push(step);
    }

    /// Push one lowered node handle onto the value stack.
    #[inline]
    pub(super) fn push_node(&mut self, node: SqlNode) {
        self.results.push(node);
    }

    /// Pop the top lowered node handle from the value stack, failing loudly if empty.
    #[inline]
    pub(super) fn pop_node(&mut self) -> Result<SqlNode, LowerError> {
        self.results.pop().ok_or(LowerError::EmptyValueStack)
    }

    /// Borrow the top lowered node handle on the value stack without popping it.
    #[inline]
    pub(super) fn top_node(&self) -> Result<SqlNode, LowerError> {
        self.results
            .last()
            .copied()
            .ok_or(LowerError::EmptyValueStack)
    }

    /// Compute the starting index of the top `count` lowered nodes on `results`, failing if underflowing.
    #[inline]
    pub(super) fn checked_base(&self, count: usize) -> Result<usize, LowerError> {
        self.results
            .len()
            .checked_sub(count)
            .ok_or(LowerError::EmptyValueStack)
    }

    /// Truncate the value stack to `base` and release excess capacity above a bounded watermark.
    #[inline]
    pub(super) fn truncate_results(&mut self, base: usize) {
        self.results.truncate(base);
        if self.results.capacity() > 256_usize && self.results.len() <= 64_usize {
            self.results.shrink_to(256_usize);
        }
    }

    /// Execute all pending steps on `self.stack` iteratively until empty.
    ///
    /// # Errors
    /// Returns [`LowerError`] immediately on any value-stack underflow or broken invariant.
    pub(super) fn run(&mut self, ctx: &mut LowerCtx<'_>) -> Result<(), LowerError> {
        let mut lowerer = Lowerer { ctx, driver: self };
        while let Some(step) = lowerer.driver.stack.pop() {
            match step {
                LowerStep::AttachAndUnion { parent } => {
                    let child = lowerer.driver.pop_node()?;
                    let span = LowerCtx::union_spans(
                        lowerer.ctx.node_span(parent),
                        lowerer.ctx.node_span(child),
                    );
                    lowerer.ctx.set_span(parent, span);
                    lowerer.ctx.attach_child(parent, child);
                }
                LowerStep::AttachOnly { parent } => {
                    let child = lowerer.driver.pop_node()?;
                    lowerer
                        .ctx
                        .advance_stmt_cursor(lowerer.ctx.node_span(child));
                    lowerer.ctx.attach_child(parent, child);
                }
                LowerStep::FinishStmtPrefix {
                    node,
                    keyword,
                    lookback,
                } => lowerer.ctx.finish_stmt_prefix(node, keyword, lookback),
                LowerStep::EmitNode(node) => lowerer.driver.push_node(node),
                LowerStep::EnterStatement(stmt) => lower::enter_statement(&mut lowerer, stmt),
                LowerStep::Query(qstep) => lower_query::step_query(&mut lowerer, qstep)?,
                LowerStep::Clause(cstep) => lower_query_clauses::step_clause(&mut lowerer, cstep)?,
                LowerStep::From(fstep) => lower_from::step_from(&mut lowerer, fstep)?,
                LowerStep::Expr(estep) => lower_expr::step_expr(&mut lowerer, estep)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{LowerDriver, LowerStep};
    use crate::domain::fields::types::Role;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::adapter::empty_storage;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::builder::LowerCtx;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::lower_expr::ExprStep;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::lower_from::FromStep;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::lower_query::QueryStep;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::types::{LowerError, SqlSource};
    use ryo_language::Offset;
    use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
    use sqlparser::ast::{SetOperator, SetQuantifier};

    #[test]
    fn lower_driver_fails_loudly_on_empty_value_stack_without_node_zero_fallback() {
        let mut storage = empty_storage();
        let mut ctx = LowerCtx {
            source: SqlSource(""),
            bom: Offset::from(0_u32),
            storage: &mut storage,
            present_nodes: KindMask::EMPTY,
            stmt_cursor: Offset::from(0_u32),
        };

        let mut expr_driver = LowerDriver::new();
        expr_driver.push_step(LowerStep::Expr(ExprStep::FinishNested { role: Role::None }));
        assert_eq!(
            expr_driver.run(&mut ctx),
            Err(LowerError::EmptyValueStack),
            "empty expression value stack must fail loudly instead of fabricating SqlNode(0)"
        );

        let mut from_driver = LowerDriver::new();
        from_driver.push_step(LowerStep::From(FromStep::FinishTwj {
            join_count: 0_usize,
        }));
        assert_eq!(
            from_driver.run(&mut ctx),
            Err(LowerError::EmptyValueStack),
            "empty FROM value stack must fail loudly instead of fabricating SqlNode(0)"
        );

        let mut query_driver = LowerDriver::new();
        query_driver.push_step(LowerStep::Query(QueryStep::CombineSetOp {
            op: SetOperator::Union,
            quantifier: SetQuantifier::None,
            role: Role::Body,
        }));
        assert_eq!(
            query_driver.run(&mut ctx),
            Err(LowerError::EmptyValueStack),
            "empty query value stack must fail loudly instead of fabricating SqlNode(0)"
        );
    }
}
