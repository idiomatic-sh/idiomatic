//! Selection storage adopts an existing allocation and preserves the authored order.
use super::types::{SelectItem, SharedItems};
use crate::compare::types::{PlanConstant, PlanExpression};
use std::ptr;
use std::sync::Arc;

#[test]
fn existing_selection_storage_is_reused_in_order() {
    let literal = PlanExpression::Literal(PlanConstant::Text("v".to_owned().into()));
    let original = Arc::<[SelectItem]>::from([
        SelectItem {
            name: "last".to_owned().into(),
            value: literal.clone(),
        },
        SelectItem {
            name: "first".to_owned().into(),
            value: literal,
        },
    ]);
    let shared = SharedItems::from(Arc::clone(&original));
    assert!(ptr::eq(shared.as_ref(), original.as_ref()));
    let copied = SharedItems::from(original.to_vec());
    assert_eq!(copied.as_ref(), original.as_ref());
}
