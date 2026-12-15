//! Check the actual owner and worker lifetimes of the immutable graph.
use crate::prepare::service;
use crate::prepare::types::LogicalCapacity;
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    compare::types::FunctionItems, operator_catalog::errors::OperatorFault,
    operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments,
    prepare::interface::PrepareServicePort as _, prepare::types::BoundObservationPlace,
    prepare::types::BoundSource, prepare::types::FrontierPlace, prepare::types::Gate,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::PreparedProgram, prepare::types::StepScope, prepare::types::SubjectScope,
    run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, Count, ShapeColumn};
use std::panic::AssertUnwindSafe;

#[test]
fn prepared_program_is_send_sync() {
    fn shared<T>(_: &T)
    where
        T: Send + Sync,
    {
    }
    let mut dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let plan = crate::prepare::factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    )
    .prepare(&service::logical_program(), &[], &mut dictionary)
    .unwrap();
    shared(&plan);
    std::thread::scope(|scope| {
        let plan = &plan;
        assert!(
            scope
                .spawn(move || service::refused(plan).is_empty())
                .join()
                .unwrap()
        );
    });
}

#[test]
fn empty_prepared_program_reads_empty() {
    let mut dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut logical = service::logical_program();
    service::reserve_logical(
        &mut logical,
        LogicalCapacity {
            sources: Count::from(0_usize),
            nodes: Count::from(0_usize),
            emits: Count::from(0_usize),
        },
    );
    let captured = service::capture_logical(&logical);
    let lists = service::borrow_owned_lists(&captured);
    let borrowed = service::build_borrowed_logical(&captured, &lists);
    let plan = crate::prepare::factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    )
    .prepare(&borrowed, &[], &mut dictionary)
    .unwrap();
    assert!(service::demands(&plan).is_empty());
    assert!(service::rule_demands(&plan, 9.into()).is_empty());
    assert!(service::refused(&plan).is_empty());
}

/// An equal shape must never substitute a recipe from another graph. Even
/// across six workers, the selected ordinal and the original relation stay bound.
#[test]
fn graph_specific_shared_recipes() {
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "left".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "right".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    for (input, column, expected) in [(0_u32, "left", 11_u64), (1, "right", 29)] {
        let recorder = Recorder::default();
        let project = OperatorCall::Project(ProjectArguments {
            from: 0.into(),
            columns: vec![column.to_owned().into()],
        });
        let mut work = test_worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &project,
            [PlanInput::Relation(input.into())],
            &[shape.clone(), shape.clone()],
            vec![
                TestTable::from_rows(&shape, &[&[11, 17]]),
                TestTable::from_rows(&shape, &[&[23, 29]]),
            ],
            recorder.clone(),
        )
        .unwrap();
        assert_eq!(
            service::shape(&work.plan, work.node),
            &Shape::from(vec![ShapeColumn {
                name: column.to_owned().into(),
                kind: CellKind::Number
            }])
        );
        for _worker in 0_i32..6_i32 {
            let mut worker = crate::run::factory::new(
                crate::run::concepts::run_driver::factory::new(
                    test_worker::kernels(work.context.dictionaries.clone(), recorder.clone()),
                    crate::stops::factory::new(
                        FunctionItems,
                        test_worker::prefix(recorder.clone(), &work.input.tree),
                        recorder.clone(),
                    ),
                    crate::run::concepts::evaluate::factory::new(recorder.clone()),
                    recorder.clone(),
                ),
                Store::<false>::default(),
                recorder.clone(),
            );
            for _file in 0_i32..2_i32 {
                worker
                    .run(&work.plan, work.node, &mut work.input, &mut work.context)
                    .unwrap();
                let NodeTable::Materialized(result) = worker.table(work.node) else {
                    panic!("missing projection")
                };
                assert_eq!(result.rows_as_words(), [vec![expected]]);
                assert!(worker.frame().scratch.steps.is_empty());
                worker.ended();
            }
        }
        assert_eq!(recorder.snapshot().unwrap().threads[&std::thread::current().id()].points["operators.prepare.project"].calls,1);
    }
}

const PLAN_CASES: &str = "crates/ryo/crates/operators/src/inbound/use_cases/plan/use_case_test.rs";
const PHYSICAL_CASES: &str = "crates/ryo/crates/operators/src/domain/physical_plan/service_test.rs";

/// Prepare one node reading a relation and one reading a chosen producer, then validate its emission.
fn planned(read: u32, emit: u32) -> Result<PreparedProgram, OperatorFault> {
    let mut logical = service::logical_program();
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let external = PlanInput::Relation(0.into());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["value".to_owned().into()],
    });
    service::input(&mut logical, external, shape);
    let relation = [external];
    let source = [PlanInput::Node(read.into())];
    for inputs in [&relation[..], &source[..]] {
        let _node = service::node(
            &mut logical,
            LogicalNode {
                call: &project,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    service::emit(&mut logical, u32::MAX.into(), emit.into(), 0.into());
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    crate::prepare::factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    )
    .prepare(&logical, &[], &mut words)
}

#[test]
fn registered_node_selectors_use_the_programs_own_ordinals() {
    let plan = planned(0, 1).unwrap();
    assert!(matches!(
        service::call(&plan, 1.into()),
        OperatorCall::Project(_)
    ));
    assert_eq!(service::inputs(&plan, 1.into()), [0.into()]);
    let _invalid_node =
        std::panic::catch_unwind(AssertUnwindSafe(|| service::call(&plan, 2.into()))).unwrap_err();
    let panic_payload = std::panic::catch_unwind(|| {
        let mut program = service::logical_program();
        service::subject(&mut program, 0.into(), SubjectScope::AllRows);
    })
    .expect_err("subject on empty program must panic");
    assert!(
        panic_payload.downcast_ref::<&str>().is_some()
            || panic_payload.downcast_ref::<String>().is_some(),
        "panic payload must carry a diagnostic string"
    );
}

#[test]
fn inbound_use_cases_plan_use_case_test_succeeds() {
    let plan = planned(0, 1).unwrap();
    crate::cases::check(
        PLAN_CASES,
        "a_program_reading_only_earlier_nodes_is_planned",
        &2,
        &plan.as_ref().nodes.len(),
    );
    assert!(service::rule_demands(&plan, 0.into()).is_empty());
    assert!(
        matches!(service::rule_demands(&plan,u32::MAX.into()),[demand] if u32::from(demand.input)==0)
    );
}
#[test]
fn inbound_use_cases_plan_use_case_test_refuses() {
    for (label, read, emit) in [
        ("a_node_reading_a_later_node_is_refused", 1, 1),
        ("an_emit_of_no_node_is_refused", 0, 2),
    ] {
        crate::cases::check(
            PLAN_CASES,
            label,
            &OperatorFault::WrongOperation,
            &planned(read, emit).unwrap_err(),
        );
    }
}
#[test]
fn domain_physical_plan_service_test_succeeds() {
    let plan = planned(0, 0).unwrap();
    assert_eq!(service::node_count(&plan), Count::from(2_usize));
    assert_eq!(service::scope(&plan, 0.into()), StepScope::PerFile);
    assert_eq!(service::relation_inputs(&plan, 0.into()).count(), 0);
    crate::cases::check(
        PHYSICAL_CASES,
        "a_node_reading_only_a_relation_is_planned",
        &true,
        &service::inputs(&plan, 0.into()).is_empty(),
    );
}
#[test]
fn domain_physical_plan_service_test_refuses() {
    crate::cases::check(
        PHYSICAL_CASES,
        "a_node_reading_itself_is_refused",
        &OperatorFault::WrongOperation,
        &planned(1, 1).unwrap_err(),
    );
}
#[test]
fn domain_physical_plan_types_bound_observation_place_value_test_succeeds() {
    let place = |rule: u32| BoundObservationPlace {
        rule: rule.into(),
        input: 0.into(),
    };
    for (label, other, expected) in [
        ("one_rule_s_binding_is_one_place", 2, true),
        ("two_rules_bindings_are_two_places", 3, false),
    ] {
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/physical_plan/types/bound_observation_place/value_test.rs",
            label,
            &expected,
            &(place(2) == place(other)),
        );
    }
}
#[test]
fn domain_physical_plan_types_frontier_place_value_test_succeeds() {
    let place = |rule: u32| FrontierPlace {
        rule: rule.into(),
        input: 0.into(),
    };
    for (label, other, expected) in [
        ("one_rule_s_entry_is_one_place", 0, true),
        ("two_rules_entries_are_two_places", 1, false),
    ] {
        crate::cases::check(
            "crates/ryo/crates/operators/src/domain/physical_plan/types/frontier_place/value_test.rs",
            label,
            &expected,
            &(place(0) == place(other)),
        );
    }
}
#[test]
fn succeeds() {
    let mut empty = service::logical_program();
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let observer = crate::prepare::factory::new(
        test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        Off,
    );
    let first = observer.prepare(&empty, &[], &mut words).unwrap();
    let physical =
        "crates/ryo/crates/operators/src/domain/physical_plan/types/physical_plan/value_test.rs";
    crate::cases::check(
        physical,
        "a_plan_of_no_program_runs_no_node",
        &0,
        &first.as_ref().nodes.len(),
    );
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: Vec::new(),
    });
    let assigned = [0_i32, 1_i32]
        .map(|_| {
            service::node(
                &mut empty,
                LogicalNode {
                    call: &project,
                    inputs: PlanInputList(&[]),
                    scope: StepScope::PerFile,
                },
            )
            .into()
        })
        .map(|id: u32| id);
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/types/logical_program/value_test.rs",
        "each_node_added_answers_the_next_id",
        &[0, 1],
        &assigned,
    );
    crate::cases::check(
        physical,
        "a_plan_runs_one_node_per_node_of_its_program",
        &2,
        &observer
            .prepare(&empty, &[], &mut words)
            .unwrap()
            .as_ref()
            .nodes
            .len(),
    );
}

mod flows;
mod growth;

mod catalog;

#[test]
fn published_plan_summaries_describe_the_requested_producer() {
    let plan = planned(0, 1).expect("one valid projection of a producer");
    let projected = 1.into();
    assert!(
        matches!(service::sources(&plan,projected), [BoundSource::Node(id)] if u32::from(*id)==0)
    );
    assert!(
        matches!(service::gate(&plan,projected),Gate::AllOf(slots) if slots.0.len()==1 && usize::from(slots.0[0])==0)
    );
    assert_eq!(service::summary(&plan, projected).columns.len(), 1);
    assert!(matches!(
        service::subject_scope(&plan, projected),
        SubjectScope::AllRows
    ));
}
