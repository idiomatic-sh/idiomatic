//! Set operators map source order back to their logical operands.
use instrumentation::Off;
use ryo_operators::operands::types::StepInputs;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::{
    OperatorCall, OperatorLookup, OperatorName, SetArguments,
};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn difference_keeps_the_left_schema_when_the_right_source_is_written_first() {
    let catalog = crate::builder::operator_catalog(Off);
    let left = 8.into();
    let right = 3.into();
    let call = OperatorCall::Difference(SetArguments {
        left,
        right,
        written_inputs: StepInputs(vec![right, left]),
    });
    let column = |name: &str| {
        Shape::from(vec![ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Node,
        }])
    };
    let retained = column("retained");
    let removed = column("removed");
    assert_eq!(
        catalog.find("difference".into()),
        OperatorLookup::Named(OperatorName::Difference)
    );
    assert_eq!(catalog.name(&call), OperatorName::Difference);
    assert_eq!(catalog.inputs(&call), StepInputs(vec![right, left]));
    assert_eq!(
        catalog.shape(&call, &[&removed]),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(catalog.shape(&call, &[&removed, &retained]), Ok(retained));
}
