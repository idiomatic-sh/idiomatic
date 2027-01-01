//! Behavioral proof for `ir_ops` pure views.

use super::super::ir_expr::types::ModifierOp;
use super::super::ir_ids::types::TickCount;
use super::types::LowerLimitKind;
use super::view::{BudgetView, ModifierView};
use ryo::query::select::ValueMod;

#[test]
fn modifier_and_budget_views_behave_deterministically() {
    assert_eq!(
        ModifierView(ModifierOp::Ge).wrap(3_i64),
        ValueMod::Ge(3_i64)
    );
    assert_eq!(
        BudgetView(TickCount(1_usize)).add_within_limit(TickCount(2_usize), LowerLimitKind::Nodes),
        Ok(TickCount(3_usize))
    );
}
