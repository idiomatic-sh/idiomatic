//! Verify recipe binding, recovery from invalid shapes and worker instrumentation.
use super::interface::RecipeBindingServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::collections::operators::interface::OperatorRecipeServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName, RowsArguments};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use std::ops::Index;

#[test]
fn maps_identity_and_binds_items() {
    let call = OperatorCall::Rows(
        RowsArguments {
            columns: Vec::new(),
            rows: Vec::new(),
        }
        .into(),
    );
    assert_eq!(OperatorName::from(&call), OperatorName::Rows);
    let mut symbols = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let bound = kernels
        .bind_item(&call, &[], &mut symbols)
        .expect("empty rows bind");
    assert!(matches!(
        bound.as_ref().data,
        crate::kernels::concepts::recipe::types::BoundOperation::Rows(_)
    ));
}

#[test]
fn prepare_reports_missing_input_and_unknown_column_before_recovering() {
    let kit = Recorder::default();
    let kernels = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    check(&super::factory::new(&kernels));
    let snapshot = kit.snapshot().expect("all binding calls closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    let step = &points["operators.prepare.project"];
    assert_eq!(step.calls, 3);
    assert_eq!(step.outcomes["Failed"], 2);
    assert_eq!(step.outcomes["Succeeded"], 1);
}

fn check(service: &impl RecipeBindingServicePort) {
    let mut work = crate::test_operations::workload(OperatorName::Project, 1, Off).unwrap();
    let shapes = &Index::index(work.plan.as_ref(), work.node).source_shapes;
    assert_eq!(
        service
            .bind(
                &work.plan,
                work.node,
                &[],
                &[],
                &mut work.context.dictionary
            )
            .map(|value| OperatorName::from(&value)),
        Err(OperatorFault::MissingInput)
    );
    let empty = Shape::from(Vec::new());
    assert!(matches!(
        service.bind(
            &work.plan,
            work.node,
            &[&empty],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::NoColumnNamed(_))
    ));
    assert_eq!(
        service
            .bind(
                &work.plan,
                work.node,
                &[&shapes[0]],
                &[],
                &mut work.context.dictionary,
            )
            .map(|value| OperatorName::from(&value)),
        Ok(OperatorName::Project)
    );
}

#[test]
fn worker_records_selection_vocabulary() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 1, Off).unwrap();
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let shapes = &Index::index(work.plan.as_ref(), work.node).source_shapes;
    let inputs: Vec<_> = shapes.iter().collect();
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &inputs,
            &[1_u64.into(), 2_u64.into()],
            &mut work.context.dictionary,
        )
        .unwrap();
    assert_eq!(step.as_ref().name, OperatorName::Select);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let select = &points["operators.prepare.select"];
    assert_eq!(select.counts["kind_words"], 2);
    assert_eq!(select.calls, 1);
    assert_eq!(select.outcomes["Succeeded"], 1);
    assert_eq!(select.outcomes.len(), 1);
}
