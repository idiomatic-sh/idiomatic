//! Owned rows and select expressions become shared plan storage exactly once.
use super::types::{RowsArguments, SharedRows};
use crate::compare::types::{PlanConstant, PlanExpression};
use crate::operands::types::{ConstantRow, SelectItem, SharedItems};
use std::ptr;
use std::sync::Arc;

#[test]
fn shared_rows_retain_one_copy_of_the_authored_table() {
    let table = RowsArguments {
        columns: vec!["path".to_owned().into(), "name".to_owned().into()],
        rows: vec![ConstantRow {
            cells: vec!["src/main.rs".to_owned().into(), "main".to_owned().into()],
        }],
    };
    let shared = SharedRows::from(table.clone());
    let second = shared.clone();
    assert!(ptr::eq(shared.as_ref(), second.as_ref()));
    drop(shared);
    assert_eq!(second.as_ref(), &table);
}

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
