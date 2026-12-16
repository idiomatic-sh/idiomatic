//! Projection resolves columns from the provided input schema.
use crate::compare::types::FunctionItems;
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorItems;
use crate::test_tables::Store;
use instrumentation::Off;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

#[test]
fn projection_requires_its_source_schema() {
    let kernel_words = ryo_symbols::factory::new(Off);
    check(&super::super::super::factory::new::<
        Store,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
        _,
    >(
        &crate::operator_catalog::factory::new(OperatorItems, Off),
        crate::compare::factory::new(crate::builder::evaluation(FunctionItems, &Off), Off),
        crate::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
        Off,
        crate::kernels::concepts::select::factory::new(Off),
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
        crate::builder::execution(Off, kernel_words),
    ));
}

fn check(service: &impl OperatorShapeServicePort<OperatorCall>) {
    let (expected, project, _) = crate::kernels::service_test::unary();
    let input = Shape::from(vec![
        ShapeColumn {
            name: "unused".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "item".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    assert_eq!(service.shape_of(&project, &[&input]), Ok(expected));
    assert_eq!(
        service.shape_of(&project, &[]),
        Err(OperatorFault::MissingInput)
    );
}
