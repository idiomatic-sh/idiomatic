//! Checked producer and set-alignment conversions.
use super::schema::{
    DeclaredFieldIndices, LowOrdinal, OutputShape, RowNumbers, SelectedFields, SetAlignment,
    SidedOutput, StepShape, WrittenStep,
};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{OutputColumn, Side, StepInputs};
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::SetArguments;
use crate::steps::types::SourceOrdinal;
use ryo_table::table::types::{CellWord, RowCount};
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

#[test]
fn cell_addresses_ignore_the_high_half_and_rows_preserve_scan_order() {
    assert_eq!(
        LowOrdinal::from(CellWord::from(0xffff_ffff_0000_0017_u64)).0,
        23
    );
    let empty = RowNumbers::try_from(RowCount::from(0_usize)).expect("zero rows");
    assert_eq!(empty.count(), 0);
    let mut rows = RowNumbers::try_from(RowCount::from(3_usize)).expect("three rows");
    assert_eq!(rows.size_hint(), (3, Some(3)));
    assert_eq!(rows.next(), Some(0.into()));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.nth(1), Some(2.into()));
    assert_eq!(rows.next(), None);
}

#[cfg(target_pointer_width = "64")]
#[test]
fn the_maximal_row_number_is_addressable_but_the_next_row_is_rejected() {
    let last = usize::try_from(u32::MAX).expect("64 bit host");
    let mut rows = RowNumbers::try_from(RowCount::from(last + 1)).expect("last 32 bit address");
    assert_eq!(rows.len(), last + 1);
    assert_eq!(rows.nth(last), Some(u32::MAX.into()));
    assert_eq!(rows.len(), 0);
    assert_eq!(rows.next(), None);
    assert_eq!(
        RowNumbers::try_from(RowCount::from(last + 2)).unwrap_err(),
        OperatorFault::ShapeMismatch
    );
}

#[test]
fn projection_preserves_requested_order_and_repeated_first_matches() {
    let column = |name: &str, kind| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    };
    let id = column("id", CellKind::Node);
    let flag = column("ok", CellKind::Flag);
    let shape = Shape::from(vec![
        id.clone(),
        column("id", CellKind::Number),
        flag.clone(),
    ]);
    let names = [flag.name.clone(), id.name.clone(), flag.name.clone()];
    assert_eq!(
        DeclaredFieldIndices::try_from((&shape, names.as_slice())).map(Vec::from),
        Ok(vec![2.into(), 0.into(), 2.into()])
    );
    assert_eq!(
        SelectedFields::try_from((&shape, names.as_slice())).map(Vec::from),
        Ok(vec![flag.clone(), id, flag])
    );
}

#[test]
fn side_selects_the_kind_and_the_schema_reported_on_failure() {
    let field = |name: &str, kind| ShapeColumn {
        name: name.to_owned().into(),
        kind,
    };
    let left = Shape::from(vec![field("id", CellKind::Node)]);
    let right = Shape::from(vec![field("id", CellKind::Number)]);
    let mut output = [
        OutputColumn {
            name: "rhs".to_owned().into(),
            column: "id".to_owned().into(),
            side: Side::Right,
        },
        OutputColumn {
            name: "lhs".to_owned().into(),
            column: "id".to_owned().into(),
            side: Side::Left,
        },
    ];
    let bind = |inputs: &[&Shape], projections: &[OutputColumn]| {
        OutputShape::try_from(SidedOutput {
            inputs,
            output: projections,
        })
        .map(Shape::from)
    };
    assert_eq!(
        bind(&[&left, &right], &output),
        Ok(Shape::from(vec![
            field("rhs", CellKind::Number),
            field("lhs", CellKind::Node)
        ]))
    );
    assert_eq!(bind(&[&left], &output), Err(OperatorFault::MissingInput));
    assert_eq!(
        bind(&[&left, &right, &left], &output),
        Err(OperatorFault::MissingInput)
    );
    output[0].column = "absent".to_owned().into();
    assert_eq!(
        bind(&[&left, &right], &output),
        Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "absent".to_owned().into(),
            shape: right
        })))
    );
}
