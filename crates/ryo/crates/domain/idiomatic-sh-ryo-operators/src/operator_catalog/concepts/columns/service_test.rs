//! Verify catalog column resolution and output shape helpers.
use super::service::{append, by_step, field, first, named, pick, position, sided};
use crate::operator_catalog::concepts::arguments::types::{OutputColumn, Side, StepInputs};
use ryo_table::{CellKind, Shape, ShapeColumn};

#[test]
fn resolves_named_picked_and_sided_columns() {
    let left = Shape::from(vec![ShapeColumn {
        name: String::from("a").into(),
        kind: CellKind::Node,
    }]);
    let right = Shape::from(vec![ShapeColumn {
        name: String::from("b").into(),
        kind: CellKind::Number,
    }]);
    let _first = first(&[&left]).expect("first shape");
    let steps = StepInputs(vec![0.into(), 1.into()]);
    assert_eq!(position(&steps, 1.into()).expect("pos"), 1.into());
    let _second = by_step(&steps, &[&left, &right], 1.into()).expect("by step");
    assert_eq!(
        named(&left, &String::from("a").into()).expect("named").kind,
        CellKind::Node
    );
    assert_eq!(
        pick(&left, &[String::from("a").into()])
            .expect("pick")
            .len(),
        1
    );
    let combined = append(&left, [field(&String::from("c").into(), CellKind::Flag)]);
    assert_eq!(ryo_table::table::service::columns(&combined).len(), 2);
    let out = sided(
        &[&left, &right],
        &[OutputColumn {
            name: String::from("x").into(),
            side: Side::Right,
            column: String::from("b").into(),
        }],
    )
    .expect("sided");
    assert_eq!(
        ryo_table::table::service::columns(&out)[0].kind,
        CellKind::Number
    );
}
