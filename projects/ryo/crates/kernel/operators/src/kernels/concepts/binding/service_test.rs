//! Verify operator identity mapping, non-select binding, and regex compilation diagnostics.
use super::service::compile;
use crate::compare::types::LiteralText;
use crate::operator_catalog::collections::operators::interface::OperatorRecipeServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service::identity;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::operator_catalog::types::RowsArguments;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn maps_identity_binds_items_and_reports_invalid_patterns() {
    let call = OperatorCall::Rows(
        RowsArguments {
            columns: Vec::new(),
            rows: Vec::new(),
        }
        .into(),
    );
    assert_eq!(identity(&call), OperatorName::Rows);
    let mut symbols =
        ryo_symbols::factory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let kernels = crate::test_worker::kernels(
        ryo_symbols::factory::new(instrumentation::Off),
        instrumentation::Off,
    );
    let bound = kernels
        .bind_item(&call, &[], &mut symbols)
        .expect("empty rows bind");
    assert!(matches!(
        bound.as_ref().data,
        crate::kernels::concepts::recipe::types::BoundOperation::Rows(_)
    ));
    let valid = LiteralText::from(String::from("^abc$"));
    let _regex = compile(&valid).expect("valid regex compiles");
    let invalid = LiteralText::from(String::from("[unclosed"));
    assert!(matches!(
        compile(&invalid),
        Err(OperatorFault::InvalidPattern(_))
    ));
}

#[test]
fn prepare_reports_missing_input_and_unknown_column_before_recovering() {
    use super::interface::KernelPrepare as _;
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 1, instrumentation::Off).unwrap();
    let kit = instrumentation::recording::Recorder::default();
    let kernels =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let shapes = &crate::prepare::service::bound_node(&work.plan, work.node).source_shapes;
    let mut bind = |inputs: &[&ryo_table::table::schema::Shape]| {
        kernels.prepare(
            &work.plan,
            work.node,
            inputs,
            &[],
            &mut work.context.dictionary,
        )
    };
    assert!(matches!(bind(&[]), Err(OperatorFault::MissingInput)));
    let empty = ryo_table::table::schema::Shape::from(Vec::new());
    assert!(matches!(
        bind(&[&empty]),
        Err(OperatorFault::NoColumnNamed(_))
    ));
    let recipe = bind(&[&shapes[0]]).expect("valid input recovers");
    assert_eq!(recipe.as_ref().name, OperatorName::Project);
    let snapshot = kit.snapshot().expect("all binding calls closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    let step = &points["operators.prepare.project"];
    assert_eq!(step.calls, 3);
    assert_eq!(step.outcomes["Failed"], 2);
    assert_eq!(step.outcomes["Succeeded"], 1);
}
