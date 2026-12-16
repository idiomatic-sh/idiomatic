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
