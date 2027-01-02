//! Single shared iterative worklist driver unifying all SQL AST lowering modules.

use super::super::schemas;
use super::super::types::{DecodedRange, LowerError, SqlSource, SqlStorage};
use super::builder::SqlLowerCtx;
use super::lower;
use super::lower_expr;
use super::lower_from;
use super::lower_query;
use super::lower_query_clauses;
use super::lower_state::{LowerDriver, LowerStep, Lowerer};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_tree::schema::{
    EMPTY_KIND_MASK, KindMask, NodeOperator,
};
use ryo_language::{ByteSpan, Offset};
use sqlparser::ast::Statement;

/// Lower a parsed list of `sqlparser::ast::Statement` values into `storage.nodes` iteratively.
///
/// # Errors
/// Returns [`LowerError`] if the iterative lowering value stack violates an internal invariant.
pub(in super::super) fn lower_script(
    statements: &[Statement],
    source: SqlSource<'_>,
    bom: Offset,
    storage: &mut SqlStorage,
) -> Result<KindMask, LowerError> {
    let mut ctx = SqlLowerCtx {
        source,
        bom,
        storage,
        present_nodes: EMPTY_KIND_MASK,
        stmt_cursor: bom,
    };
    let script_span = ByteSpan {
        start: Offset::from(0_u32),
        end: schemas::to_offset(source.0.len(), bom),
    };
    let root = ctx.alloc_node(
        Node::Script,
        Role::None,
        script_span,
        NodeOperator::Absent,
        DecodedRange::Absent,
        DecodedRange::Absent,
    );
    let mut driver = LowerDriver::new();
    for stmt in statements.iter().rev() {
        driver.push_step(LowerStep::AttachOnly { parent: root });
        driver.push_step(LowerStep::EnterStatement(stmt));
    }
    let mut lowerer = Lowerer {
        ctx: &mut ctx,
        driver: &mut driver,
    };
    run_driver(&mut lowerer)?;
    if !driver.results.is_empty() {
        return Err(LowerError::StackBalanceMismatch);
    }
    Ok(ctx.present_nodes)
}

/// Execute all pending steps on `lo.driver.stack` iteratively until empty.
///
/// # Errors
/// Returns [`LowerError`] immediately on any value-stack underflow or broken invariant.
pub(super) fn run_driver(lo: &mut Lowerer<'_, '_, '_>) -> Result<(), LowerError> {
    while let Some(step) = lo.driver.stack.pop() {
        match step {
            LowerStep::AttachAndUnion { parent } => {
                let child = lo.driver.pop_node()?;
                let span =
                    SqlLowerCtx::union_spans(lo.ctx.node_span(parent), lo.ctx.node_span(child));
                lo.ctx.set_span(parent, span);
                lo.ctx.attach_child(parent, child);
            }
            LowerStep::AttachOnly { parent } => {
                let child = lo.driver.pop_node()?;
                lo.ctx.advance_stmt_cursor(lo.ctx.node_span(child));
                lo.ctx.attach_child(parent, child);
            }
            LowerStep::FinishStmtPrefix {
                node,
                keyword,
                lookback,
            } => lo.ctx.finish_stmt_prefix(node, keyword, lookback),
            LowerStep::EmitNode(node) => lo.driver.push_node(node),
            LowerStep::EnterStatement(stmt) => lower::enter_statement(lo, stmt),
            LowerStep::Query(qstep) => lower_query::step_query(lo, qstep)?,
            LowerStep::Clause(cstep) => lower_query_clauses::step_clause(lo, cstep)?,
            LowerStep::From(fstep) => lower_from::step_from(lo, fstep)?,
            LowerStep::Expr(estep) => lower_expr::step_expr(lo, estep)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::run_driver;
    use crate::domain::fields::types::Role;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::constants::EMPTY_TEXT;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::builder::SqlLowerCtx;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::lower_state::{
        ExprStep, FromStep, LowerDriver, LowerStep, Lowerer, QueryStep,
    };
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::passes::tree;
    use crate::outbound::syntax_tree::adapters::sqlparser_tree::types::{
        LowerError, SqlSource, StackCount,
    };
    use ryo_language::Offset;
    use ryo_language::walk::concepts::syntax_tree::schema::EMPTY_KIND_MASK;
    use sqlparser::ast::{SetOperator, SetQuantifier};

    #[test]
    fn lower_driver_fails_loudly_on_empty_value_stack_without_node_zero_fallback() {
        let mut storage = tree::empty_storage();
        let mut ctx = SqlLowerCtx {
            source: SqlSource(EMPTY_TEXT),
            bom: Offset::from(0_u32),
            storage: &mut storage,
            present_nodes: EMPTY_KIND_MASK,
            stmt_cursor: Offset::from(0_u32),
        };

        let mut expr_driver = LowerDriver::new();
        expr_driver.push_step(LowerStep::Expr(ExprStep::FinishNested { role: Role::None }));
        assert_eq!(
            run_driver(&mut Lowerer {
                ctx: &mut ctx,
                driver: &mut expr_driver,
            }),
            Err(LowerError::EmptyValueStack),
            "empty expression value stack must fail loudly instead of fabricating SqlNode(0)"
        );

        let mut from_driver = LowerDriver::new();
        from_driver.push_step(LowerStep::From(FromStep::FinishTwj {
            join_count: StackCount(0_usize),
        }));
        assert_eq!(
            run_driver(&mut Lowerer {
                ctx: &mut ctx,
                driver: &mut from_driver,
            }),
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
            run_driver(&mut Lowerer {
                ctx: &mut ctx,
                driver: &mut query_driver,
            }),
            Err(LowerError::EmptyValueStack),
            "empty query value stack must fail loudly instead of fabricating SqlNode(0)"
        );
    }
}
