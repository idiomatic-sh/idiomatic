//! Observe the operation through its real file-worker and store ports.
use crate::cases::Recipe;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::RenderSyntaxArguments,
};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;

#[test]
fn physical_render() -> Result<(), OperatorFault> {
    let source = "crates/ryo/crates/operators/src/domain/physical_plan/collections/kernels/render/item_test.rs";
    let shape = Shape::from(vec![ryo_table::table::types::ShapeColumn {
        name: "node".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let call = OperatorCall::RenderSyntax(RenderSyntaxArguments {
        from: 0.into(),
        node: "node".to_owned().into(),
        context: "positional_argument".to_owned().into(),
        output: "text".to_owned().into(),
    });

    crate::cases::check(
        source,
        "a_render_runs_it",
        &true,
        &(crate::test_dispatch::entered_kernel(
            &call,
            &[(&shape, &[&[7]])],
            &[],
            "operators.render",
        )?),
    );
    crate::cases::check(
        source,
        "a_projection_does_not_run_it",
        &false,
        &crate::test_dispatch::project_entered("operators.render")?,
    );
    Ok(())
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(RenderSyntax, super::factory::new),
        OperatorName::RenderSyntax,
        &[0],
        crate::cases::appended(&[("output", CellKind::Symbol)]),
        Recipe::Read,
    );
}
