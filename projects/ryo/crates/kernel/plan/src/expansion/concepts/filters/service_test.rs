//! Unit tests for scalar expression, filter, and projection lowering.

use crate::expansion::concepts::filters::service::{aliased_col, fold_expressions};
use crate::expansion::concepts::state::types::{AliasText, ColumnText};
use ryo_operators::PlanExpression;

#[test]
fn fold_expressions_combines_aliased_columns_with_and() {
    let left = aliased_col(ColumnText("id"), AliasText("l"));
    let right = aliased_col(ColumnText("id"), AliasText("r"));
    assert!(fold_expressions(Vec::new(), PlanExpression::And).is_none());
    let combined =
        fold_expressions(vec![left, right], PlanExpression::And).expect("combined expression");
    assert!(matches!(combined, PlanExpression::And(_)));
}
