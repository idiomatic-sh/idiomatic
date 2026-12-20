//! Exercise the internal transitions that the public file runner keeps private.
use super::super::super::concepts::demand::interface::DemandServicePort;
use super::super::super::concepts::demand::types::GateReader;
use super::super::super::service::{DemandChainService, RunDriverService};
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::ordered_match::types::FileScope;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, ProjectArguments};
use crate::prepare::types::{EmissionMode, PlanInput, PreparedProgram, StepScope};
use crate::prepare::types_test as prepared;
use crate::run::concepts::frame_access::interface::FrameAccessServicePort;
use crate::run::service_test::Calls;
use crate::run::types::NodeTable;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::test_worker;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use std::cell::OnceCell;

#[test]
fn retry_then_release_only_the_consumed_projection() -> Result<(), OperatorFault> {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let table = TestTable::from_rows(&shape, &[&[17], &[31]]);
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec![String::from("entity").into()],
    });
    let mut work = test_worker::restore_graph(
        test_worker::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&project, &[PlanInput::Relation(0.into())]),
            (&project, &[PlanInput::Node(0.into())]),
        ],
        &[shape],
        vec![table],
        Off,
    )?;
    prepared::edit_graph(&mut work.plan).emission = EmissionMode::Declared;
    work.input.fail_next_fill = true;
    let kit = Recorder::default();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = kernels.selected_functions().clone();
    let driver = RunDriverService::new(
        kernels,
        crate::stops::factory::new::<_, Store, _, _>(
            crate::stops::concepts::decision::factory::new(
                test_worker::evaluation(functions, &Off),
                crate::stops::concepts::sets::factory::new(Off),
                Off,
            ),
            test_worker::prefix(Off, &work.input.tree),
            &Off,
        ),
        crate::run_factory::evaluator(Off),
        crate::fact_selection::factory::new(kit.clone(), crate::write_policy::factory::new),
        kit.clone(),
    );
    let mut frame = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    check(
        &mut DemandChainService::from((&driver, frame.lend(), &mut work.input, &mut work.context)),
        &work.plan,
        &driver,
    );
    assert_eq!(kit, Calls("operators.run", 5));
    let NodeTable::Materialized(first) = NodeTable::from((frame.view().0, 0.into())) else {
        panic!("the producer must survive until its consumer finishes");
    };
    assert_eq!(first.rows_as_words(), [[17], [31]]);
    release(
        &mut DemandChainService::from((&driver, frame.lend(), &mut work.input, &mut work.context)),
        &work.plan,
    );
    assert!(matches!(
        NodeTable::from((frame.view().0, 0.into())),
        NodeTable::Absent
    ));
    let NodeTable::Materialized(last) = NodeTable::from((frame.view().0, 1.into())) else {
        panic!("release discarded the consumer's result");
    };
    assert_eq!(last.rows_as_words(), [[17], [31]]);
    Ok(())
}

fn check(
    service: &mut (impl DemandServicePort<Store> + FrameAccessServicePort<Store = Store>),
    plan: &PreparedProgram,
    driver: &impl ObservationServicePort<Kit = Recorder>,
) {
    assert_eq!(driver.operation_observer(), &Calls("operators.run", 0));
    let producer = 0.into();
    let invalid = u32::MAX.into();
    let first = &plan.as_ref().nodes[0];
    let second = &plan.as_ref().nodes[1];
    assert_eq!(
        service.demand(plan, invalid, FileScope::All),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        service.compute(plan, invalid, FileScope::All),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        service.execute_bound_node(plan, producer, first, StepScope::PerFile, FileScope::All),
        Err(OperatorFault::Fill(
            String::from("relation provider refused").into()
        ))
    );
    // A failed fill must not leave a published result that can mask a retry.
    assert_eq!(
        NodeTable::from((&*service.frame_state(), producer)),
        NodeTable::Absent
    );
    let expected_shape = Shape::from(vec![ShapeColumn {
        name: String::from("entity").into(),
        kind: CellKind::Node,
    }]);
    let expected = TestTable::from_rows(&expected_shape, &[&[17], &[31]]);
    assert_eq!(service.compute(plan, producer, FileScope::All), Ok(()));
    assert_eq!(
        NodeTable::from((&*service.frame_state(), producer)),
        NodeTable::Materialized(expected.clone())
    );
    assert_eq!(service.demand(plan, producer, FileScope::All), Ok(()));
    let slot = OnceCell::new();
    assert_eq!(
        service.gate(plan, invalid, &slot),
        Err(OperatorFault::NotRun)
    );
    assert!(slot.get().is_none());
    assert_eq!(
        service.gate(plan, producer, &slot),
        Ok(GateReader::Open(expected.reader()))
    );
    assert_eq!(
        service.execute_bound_node(plan, 1.into(), second, StepScope::PerFile, FileScope::All),
        Ok(())
    );
    // Two direct demands, two explicit gates and the consumer’s implicit gate.
    assert_eq!(driver.operation_observer(), &Calls("operators.run", 5));
    assert_eq!(
        driver.operation_observer(),
        &Calls("operators.kernel.project", 3)
    );
}

fn release(
    service: &mut (impl DemandServicePort<Store> + FrameAccessServicePort<Store = Store>),
    plan: &PreparedProgram,
) {
    let producer = 0.into();
    let consumer = 1.into();
    let before = NodeTable::from((&*service.frame_state(), consumer));
    assert!(matches!(before, NodeTable::Materialized(_)));
    assert_ne!(
        NodeTable::from((&*service.frame_state(), producer)),
        NodeTable::Absent
    );
    service.release_single_consumers(plan, consumer);
    assert_eq!(
        NodeTable::from((&*service.frame_state(), producer)),
        NodeTable::Absent
    );
    assert_eq!(NodeTable::from((&*service.frame_state(), consumer)), before);
}
