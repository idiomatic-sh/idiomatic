//! Check the actual owner and worker lifetimes of the immutable graph.
use crate::file_run::interface::FileSessionServicePort as _;
use crate::prepare::concepts::prefix::schema::{PrefixCompiler, StepResult, Unions};
use crate::prepare::concepts::prefix::types::{Lowering, PrefixFingerprint, SyntaxPrefixProgram};
use crate::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use crate::prepare::concepts::prefix_joins::schema::PairSelectCtx;
use crate::prepare::types::BoundGraph;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;

use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalCapacity;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedOverview;
use crate::prepare::types::RelationInputs;
use crate::prepare::types::RuleDemands;
use crate::run::interface::RunServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::ProjectArguments, prepare::interface::PrepareServicePort,
    prepare::types::BoundObservationPlace, prepare::types::BoundSource,
    prepare::types::EmissionMode, prepare::types::FrontierPlace, prepare::types::Gate,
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
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&LogicalProgram::default(), &[], &mut dictionary)
    .unwrap();
    shared(&plan);
    std::thread::scope(|scope| {
        let plan = &plan;
        assert!(
            scope
                .spawn(move || PreparedOverview::from(plan).refused.is_empty())
                .join()
                .unwrap()
        );
    });
}

#[test]
fn empty_prepared_program_reads_empty() {
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.reserve_logical(
        &mut logical,
        LogicalCapacity {
            sources: Count::from(0_usize),
            nodes: Count::from(0_usize),
            emits: Count::from(0_usize),
        },
    );
    let captured = builder.capture_logical(&logical);
    let lists = builder.borrow_owned_lists(&captured);
    let borrowed = builder.build_borrowed_logical(&captured, &lists);
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&borrowed, &[], &mut dictionary)
    .unwrap();
    assert!(PreparedOverview::from(&plan).demands.is_empty());
    assert!(RuleDemands::from((&plan, 9.into())).0.is_empty());
    assert!(PreparedOverview::from(&plan).refused.is_empty());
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
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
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
            PreparedNode::from((&work.plan, work.node)).shape,
            &Shape::from(vec![ShapeColumn {
                name: column.to_owned().into(),
                kind: CellKind::Number
            }])
        );
        for _worker in 0_i32..6_i32 {
            let kernels = test_worker::kernels(work.context.dictionaries.clone(), recorder.clone());
            let functions = kernels.selected_functions().clone();
            let mut worker = crate::run::factory::new(
                crate::run_driver::factory::new(
                    kernels,
                    crate::stops::factory::new(
                        crate::stops::concepts::decision::factory::new(
                            crate::run_factory::evaluation(functions, &recorder),
                            crate::stops::concepts::sets::factory::new(recorder.clone()),
                            recorder.clone(),
                        ),
                        test_worker::prefix(recorder.clone(), &work.input.tree),
                        &recorder,
                    ),
                    crate::run_factory::evaluator(recorder.clone()),
                    crate::fact_selection::factory::new(
                        recorder.clone(),
                        crate::write_policy::factory::new,
                    ),
                    recorder.clone(),
                ),
                crate::frame_owner::factory::new(
                    Store::<false>::default(),
                    recorder.clone(),
                    crate::write_policy::factory::new,
                ),
                crate::file_run::factory::new,
            );
            for _file in 0_i32..2_i32 {
                worker.file()(&mut work.input, &mut work.context)
                    .run(&work.plan, work.node)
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
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let shape = Shape::from(vec![ShapeColumn {
        name: "value".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let external = PlanInput::Relation(0.into());
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["value".to_owned().into()],
    });
    builder.input(&mut logical, external, shape);
    let relation = [external];
    let source = [PlanInput::Node(read.into())];
    for inputs in [&relation[..], &source[..]] {
        let _node = builder.node(
            &mut logical,
            LogicalNode {
                call: &project,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
    }
    builder.emit(&mut logical, u32::MAX.into(), emit.into(), 0.into());
    let mut words = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut words)
}

#[test]
fn registered_node_selectors_use_the_programs_own_ordinals() {
    let plan = planned(0, 1).unwrap();
    assert!(matches!(
        PreparedNode::from((&plan, 1.into())).call,
        OperatorCall::Project(_)
    ));
    assert_eq!(PreparedNode::from((&plan, 1.into())).inputs, [0.into()]);
    let _invalid_node = std::panic::catch_unwind(AssertUnwindSafe(|| {
        PreparedNode::from((&plan, 2.into())).call
    }))
    .unwrap_err();
    let panic_payload = std::panic::catch_unwind(|| {
        let builder = crate::prepare::concepts::logical_program::factory::new(Off);
        let mut program = LogicalProgram::default();
        builder.subject(&mut program, 0.into(), SubjectScope::AllRows);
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
    assert!(RuleDemands::from((&plan, 0.into())).0.is_empty());
    assert!(
        matches!(RuleDemands::from((&plan, u32::MAX.into())).0,[demand] if u32::from(demand.input)==0)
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
    assert_eq!(
        PreparedOverview::from(&plan).node_count,
        Count::from(2_usize)
    );
    assert_eq!(
        PreparedNode::from((&plan, 0.into())).scope,
        StepScope::PerFile
    );
    assert_eq!(RelationInputs::from((&plan, 0.into())).count(), 0);
    crate::cases::check(
        PHYSICAL_CASES,
        "a_node_reading_only_a_relation_is_planned",
        &true,
        &PreparedNode::from((&plan, 0.into())).inputs.is_empty(),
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
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut empty = LogicalProgram::default();
    let mut words = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let observer = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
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
            builder
                .node(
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
        matches!(PreparedNode::from((&plan, projected)).sources, [BoundSource::Node(id)] if u32::from(*id)==0)
    );
    assert!(
        matches!(&PreparedNode::from((&plan, projected)).summary.gate,Gate::AllOf(slots) if slots.0.len()==1 && usize::from(slots.0[0])==0)
    );
    assert_eq!(
        PreparedNode::from((&plan, projected)).summary.columns.len(),
        1
    );
    assert!(matches!(
        PreparedNode::from((&plan, projected)).subject_scope,
        SubjectScope::AllRows
    ));
}

struct SelectedCompiler;
impl PrefixCompilationServicePort for SelectedCompiler {
    fn compile_program(
        &self,
        graph: &BoundGraph,
        kind_words: &[CellWord],
        _: &Dictionary,
    ) -> SyntaxPrefixProgram {
        assert_eq!(graph.nodes.len(), 1);
        assert_eq!(kind_words, [CellWord::from(73_u64)]);
        SyntaxPrefixProgram {
            fingerprint: PrefixFingerprint(991),
            ..SyntaxPrefixProgram::default()
        }
    }
    fn compile_select_step(
        &self,
        _: &PairSelectCtx<'_>,
        _: Unions<'_>,
        _: &Dictionary,
        _: &mut PrefixCompiler,
    ) -> Lowering<StepResult> {
        Lowering::Declined
    }
}

#[test]
fn preparation_installs_the_selected_prefix_compilers_output() {
    let words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let planner = crate::run_factory::planner(
        test_worker::kernels(words.clone(), Off),
        words,
        crate::run_factory::relation_catalog(Off),
        SelectedCompiler,
        Off,
    );
    let mut logical = LogicalProgram::default();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let sources = [PlanInput::Relation(0.into())];
    builder.input(&mut logical, sources[0], Shape::from(Vec::new()));
    let call = OperatorCall::Base(0.into());
    let _node = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&sources),
            scope: StepScope::PerFile,
        },
    );
    let prepared = planner
        .prepare(&logical, &[73_u64.into()], &mut dictionary)
        .unwrap();
    assert_eq!(prepared.as_ref().prefix.fingerprint, PrefixFingerprint(991));
}

#[test]
fn outputs_must_reference_an_existing_node() {
    check(&super::factory::new(
        super::concepts::graph_binding::factory::new(
            test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
            super::concepts::demands::factory::new(crate::kernel_fixture::symbols(Off), Off),
            crate::run_factory::relation_catalog(Off),
            Off,
        ),
        super::concepts::stop_meta::factory::new(Off),
        super::concepts::subgraph::factory::new(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    ));
}

fn check(service: &impl PrepareServicePort) {
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut program = LogicalProgram::default();
    assert_eq!(
        service
            .prepare(&program, &[], &mut dictionary)
            .map(|value| EmissionMode::from(&value)),
        Ok(EmissionMode::AdHoc)
    );
    builder.emit(&mut program, 0.into(), 0.into(), 0.into());
    assert_eq!(
        service
            .prepare(&program, &[], &mut dictionary)
            .map(|value| EmissionMode::from(&value)),
        Err(OperatorFault::WrongOperation)
    );
    let source = PlanInput::Relation(0.into());
    let inputs = [source];
    let call = OperatorCall::Base(0.into());
    builder.input(
        &mut program,
        source,
        Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]),
    );
    let _node = builder.node(
        &mut program,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    assert_eq!(
        service
            .prepare(&program, &[], &mut dictionary)
            .map(|value| EmissionMode::from(&value)),
        Ok(EmissionMode::Declared)
    );
}
