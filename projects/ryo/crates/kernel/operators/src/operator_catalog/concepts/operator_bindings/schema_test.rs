//! Checked input alignment for set operations.
use super::schema::SetAlignment;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SetArguments;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn set_alignment_obeys_declared_sides_and_rejects_incompatible_fields() {
    let args = SetArguments {
        left: 7.into(),
        right: 3.into(),
        written_inputs: StepInputs(vec![3.into(), 7.into()]),
    };
    let column = |name: &str, kind| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    };
    let left = Shape::from(vec![
        column("p", CellKind::Node),
        column("v", CellKind::Number),
        column("q", CellKind::Flag),
    ]);
    let right = Shape::from(vec![
        column("q", CellKind::Flag),
        column("p", CellKind::Node),
        column("v", CellKind::Number),
    ]);
    let bind = |rhs: &Shape| {
        SetAlignment::try_from((&args, [rhs, &left].as_slice())).map(BoundOperation::from)
    };
    let BoundOperation::Columns(mapping) = bind(&right).expect("compatible") else {
        panic!("missing aligned recipe")
    };
    assert_eq!(mapping.as_ref(), [1.into(), 2.into(), 0.into()]);
    let incompatible = Shape::from(vec![
        column("q", CellKind::Node),
        column("p", CellKind::Node),
        column("v", CellKind::Number),
    ]);
    assert_eq!(
        bind(&incompatible).unwrap_err(),
        OperatorFault::ShapeMismatch
    );
    let wide = Shape::from(vec![
        column("q", CellKind::Flag),
        column("p", CellKind::Node),
        column("v", CellKind::Number),
        column("extra", CellKind::Node),
    ]);
    assert_eq!(bind(&wide).unwrap_err(), OperatorFault::ShapeMismatch);
}

#[test]
fn a_repeated_left_field_cannot_hide_an_unmatched_right_field() {
    let arguments = SetArguments {
        left: 1.into(),
        right: 2.into(),
        written_inputs: StepInputs(vec![1.into(), 2.into()]),
    };
    let column = |name: &str| ShapeColumn {
        name: name.to_owned().into(),
        kind: CellKind::Number,
    };
    let left = Shape::from(vec![column("p"), column("p")]);
    let right = Shape::from(vec![column("p"), column("x")]);
    assert_eq!(
        SetAlignment::try_from((&arguments, [&left, &right].as_slice())).unwrap_err(),
        OperatorFault::ShapeMismatch
    );
}
