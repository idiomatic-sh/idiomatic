//! Checked producer and set-alignment conversions.
use super::schema::{SetAlignment, StepShape, WrittenStep};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::SetArguments;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

#[test]
fn step_lookup_keeps_the_first_repeated_position_and_requires_a_supplied_schema() {
    let steps = StepInputs(vec![6.into(), 2.into(), 6.into()]);
    let columns = crate::test_dispatch::numeric_shape(1);
    let inputs = [&columns];
    let resolve = |step| {
        <&Shape>::try_from(StepShape {
            source: (&steps, step),
            shapes: &inputs,
        })
    };
    assert_eq!(
        WrittenStep::try_from((&steps, 6.into())).map(|step| step.ordinal),
        Ok(SourceOrdinal::from(0))
    );
    assert_eq!(resolve(6.into()), Ok(&columns));
    assert_eq!(resolve(2.into()), Err(OperatorFault::MissingInput));
    assert_eq!(resolve(7.into()), Err(OperatorFault::MissingInput));
}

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
