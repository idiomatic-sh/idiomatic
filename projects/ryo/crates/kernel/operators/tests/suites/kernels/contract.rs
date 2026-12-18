//! One kernel set must resolve and execute the same column mapping.
use crate::{
    operations, run_factory,
    tables::{Store, TestTable},
};
use instrumentation::{Off, recording::Recorder};
use ryo_operators::{
    kernels::interface::KernelsServicePort,
    operator_catalog::types::{OperatorCall, ProjectArguments},
    prepare::types::PlanInput,
    run::types::NodeTable,
    scalar_selection::interface::ScalarSelectionServicePort,
};
use ryo_symbols::{intern::interface::InternServicePort as _, lookup::types::FrozenDictionary};

#[test]
fn projection_uses_written_column_order_and_keeps_first_distinct_rows() {
    let recorder = Recorder::default();
    let kernels = run_factory::kernels(crate::kernel_fixture::symbols(Off), recorder.clone());
    project(kernels);
    let report = recorder.snapshot().expect("kernel completed");
    let points = &report.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.prepare.project"].calls, 1);
    assert_eq!(
        points["ryo_operators::kernels::concepts::kernel_execution::service::execute"].calls,
        1
    );
}

fn project(
    kernels: impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync>,
) {
    let tree = run_factory::empty_tree();
    let words = crate::kernel_fixture::symbols(Off);
    let dictionary = words.layer(&FrozenDictionary::default());
    let driver = ryo_operators::run::factory::new(
        ryo_operators::run_driver::factory::new(
            kernels.clone(),
            ryo_operators::stops::factory::new(
                ryo_operators::stops::concepts::decision::factory::new(
                    run_factory::evaluation(kernels.selected_functions().clone(), &Off),
                    ryo_operators::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                run_factory::prefix(Off, &tree),
                &Off,
            ),
            ryo_operators::run::concepts::node_publication::factory::new(
                Off,
                ryo_operators::run::concepts::worker_recipe::factory::new(
                    Off,
                    ryo_operators::run::concepts::writers::factory::new(Off),
                ),
            ),
            ryo_operators::fact_selection::factory::new(
                Off,
                ryo_operators::write_policy::factory::new,
            ),
            Off,
        ),
        ryo_operators::frame_owner::factory::new(
            Store::default(),
            Off,
            ryo_operators::write_policy::factory::new,
        ),
        ryo_operators::file_run::factory::new,
    );
    let shape = operations::schema();
    let table = TestTable::from_rows(
        &shape,
        &[
            &[7, 0, 0, 21, 0, 0, 0, 0, 0, 1],
            &[2, 0, 0, 11, 0, 0, 0, 0, 0, 2],
            &[7, 0, 0, 21, 0, 0, 0, 0, 0, 3],
        ],
    );
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["key".to_owned().into(), "node".to_owned().into()],
    });
    let mut work = run_factory::with_driver(
        (
            tree,
            words,
            driver,
            ryo_operators::prepare::concepts::logical_program::factory::new(Off),
        ),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![table],
        Off,
        dictionary,
        kernels,
    )
    .expect("valid projection");
    let NodeTable::Materialized(output) =
        run_factory::execute(&mut work).expect("execute projection")
    else {
        panic!("expected projected rows");
    };
    assert!(output.names().eq(["key", "node"]));
    assert_eq!(output.rows_as_words(), [[21, 7], [11, 2]]);
}
