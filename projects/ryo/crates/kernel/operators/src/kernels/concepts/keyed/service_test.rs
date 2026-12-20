//! Verify keyed antijoin probes and restricted as-of evaluation.
use super::interface::{KeyedProbeServicePort as _, KeyedServicePort};
use super::schema::{Form, PairEquijoinColumns, ProbeEligibility, ProbePlan};
use crate::compare::types::Scalar;
use crate::operator_catalog::collections::operators::select::types::{Multiplicity, Selection};
use crate::prepare::schema::PartitionRoot;
use crate::prepare::types::StaticPartitionEntry;
use crate::run::service_test::Calls;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;

use crate::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns, SharedItems,
};
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort as _;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::run::interface::RunServicePort;
use crate::run::types::FileBuffers;
use crate::run::types::{AdmittedSubjects, RunPhase};
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{Context, Inputs, Work};
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanExpression,
    compare::types::RowComparison, compare::types::SourceAlias,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::SelectArguments, prepare::types::PreparedProgram,
    run::types::NativeExtent, run::types::NodeTable, steps::types::PlanNodeId, test_operations,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::ops::Index;
use std::sync::Arc;

#[test]
fn evaluates_antijoin_and_as_of_keyed_paths() {
    for name in [OperatorName::Antijoin, OperatorName::AsOf] {
        let mut work = test_operations::workload(name, 3, Off).expect("keyed workload");
        let output = test_worker::execute(&mut work).expect("keyed path executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

fn probed_col(alias: &str, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(alias.to_owned().into()),
        column: name.to_owned().into(),
    })
}

fn build_probed_antijoin_calls(probe: ProbeMark) -> (OperatorCall, OperatorCall) {
    let inner_items: Arc<[SelectItem]> = Arc::from(vec![
        SelectItem {
            name: "x".to_owned().into(),
            value: probed_col("b", "x"),
        },
        SelectItem {
            name: "k".to_owned().into(),
            value: probed_col("a", "k"),
        },
    ]);
    let inner = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: SourceAlias::Written("a".to_owned().into()),
                step: 0.into(),
            },
            SelectSource {
                alias: SourceAlias::Written("b".to_owned().into()),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(inner_items)),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(probed_col("a", "x")),
                right: Box::new(probed_col("b", "x")),
            })
            .into(),
        ),
        probe,
        count: CountMark::Unmarked,
    });
    let outer = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["k".to_owned().into()],
        right_on: vec!["k".to_owned().into()],
    });
    (inner, outer)
}

fn prepare_probed_antijoin_plan(
    probe: ProbeMark,
    shape_a: &Shape,
    shape_b: &Shape,
    shape_driver: &Shape,
) -> Result<(PreparedProgram, PlanNodeId, PlanNodeId, Dictionary), OperatorFault> {
    let (inner_select, outer_anti) = build_probed_antijoin_calls(probe);
    let input_a = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let input_b = PlanInput::Catalog {
        input: 1.into(),
        relation: Relation::SyntaxTree,
        slot: 1.into(),
    };
    let input_d = PlanInput::Catalog {
        input: 2.into(),
        relation: Relation::SyntaxTree,
        slot: 2.into(),
    };
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, input_a, shape_a.clone());
    builder.input(&mut logical, input_b, shape_b.clone());
    builder.input(&mut logical, input_d, shape_driver.clone());
    let inner_inputs = [input_a, input_b];
    let inner_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &inner_select,
            inputs: PlanInputList(&inner_inputs),
            scope: StepScope::PerFile,
        },
    );
    let outer_inputs = [input_d, PlanInput::Node(inner_id)];
    let outer_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &outer_anti,
            inputs: PlanInputList(&outer_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), outer_id, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let plan = crate::run_factory::planner(
        crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)?;
    Ok((plan, inner_id, outer_id, dictionary))
}

fn open_probed_work(
    plan: PreparedProgram,
    node: PlanNodeId,
    tables: Vec<TestTable>,
    dictionary: Dictionary,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let kernels = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
    let tree = crate::run_factory::empty_tree();
    let functions = kernels.selected_functions().clone();
    Work {
        worker: crate::run::factory::new(
            crate::run_driver::factory::new(
                kernels,
                crate::stops::factory::new(
                    crate::stops::concepts::decision::factory::new(
                        crate::run_factory::evaluation(functions, &Off),
                        crate::stops::concepts::sets::factory::new(Off),
                        Off,
                    ),
                    crate::run_factory::prefix(Off, &tree),
                    &Off,
                ),
                crate::run_factory::evaluator(Off),
                crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
                Off,
            ),
            crate::frame_owner::factory::new(
                Store::<false>::default(),
                Off,
                crate::write_policy::factory::new,
            ),
            crate::file_run::factory::new,
        ),
        plan,
        input: Inputs {
            tables,
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds: TestTable::vocabulary([]),
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: NativeExtent::Filled,
        },
        context: Context {
            dictionaries: crate::kernel_fixture::symbols(Off),
            rendered: BTreeMap::new(),
            dictionary,
            bytes: Vec::new(),
        },
        node,
    }
}

#[test]
fn probed_select_keyed_pushdown_does_not_invent_phantom_row() -> Result<(), OperatorFault> {
    let shape_a = Shape::from(vec![
        ShapeColumn {
            name: "x".to_owned().into(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: "k".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let shape_b = Shape::from(vec![ShapeColumn {
        name: "x".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let shape_driver = Shape::from(vec![ShapeColumn {
        name: "k".to_owned().into(),
        kind: CellKind::Number,
    }]);
    let (unmarked_plan, unmarked_inner, unmarked_outer, _) =
        prepare_probed_antijoin_plan(ProbeMark::Unmarked, &shape_a, &shape_b, &shape_driver)?;
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(
            &unmarked_plan,
            unmarked_inner,
            1.into()
        ))
        .is_some(),
        "control: unmarked SingleFileClean select must admit static partition entry"
    );

    let worker = super::factory::new(Off);
    check_targets(
        &worker,
        &unmarked_plan,
        unmarked_inner,
        unmarked_outer,
        &shape_driver,
    )?;
    let (plan, inner_id, outer_id, dictionary) = prepare_probed_antijoin_plan(
        ProbeMark::Probed(0.into()),
        &shape_a,
        &shape_b,
        &shape_driver,
    )?;
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, inner_id, 1.into())).is_none(),
        "Probed(0) select must not allow partition pushdown on non-equijoined column of source 0"
    );
    let table_a = TestTable::from_rows(
        &shape_a,
        &[&[10_u64, 1_u64], &[10_u64, 2_u64], &[20_u64, 3_u64]],
    );
    let table_b = TestTable::from_rows(&shape_b, &[&[10_u64], &[20_u64]]);
    let table_d = TestTable::from_rows(&shape_driver, &[&[2_u64]]);
    let mut work = open_probed_work(plan, outer_id, vec![table_a, table_b, table_d], dictionary);
    assert_eq!(
        crate::test_streams::output(&mut work, u32::from(outer_id))?,
        vec![vec![2_u64]],
        "antijoin must preserve k=2 because ProbeMark::Probed(0) inner select emits only (10,1) and (20,3)"
    );
    Ok(())
}

fn check_targets<W>(
    worker: &W,
    plan: &PreparedProgram,
    inner: PlanNodeId,
    outer: PlanNodeId,
    shape: &Shape,
) -> Result<(), OperatorFault>
where
    W: KeyedServicePort,
{
    let buffers = FileBuffers::from(Store::<false>::default());
    let partition = crate::kernels::concepts::partition_binding::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    );
    let service = W::Probe::from((worker, &buffers, &partition));
    let file = RunPhase::File(0.into());
    let OperatorCall::Antijoin(args) = &Index::index(plan.as_ref(), outer).call else {
        panic!("expected antijoin")
    };
    let left = TestTable::from_rows(shape, &[&[7_u64], &[2_u64], &[7_u64]]);
    let ProbePlan::Keyed(target) = service.probe_target(plan, &file, outer, args, &left)? else {
        panic!("unmarked select must admit an antijoin probe");
    };
    assert_eq!(target.id, inner);
    assert_eq!(target.column, 1.into());
    assert_eq!(
        target.keys.collect::<Vec<_>>(),
        [2_u64.into(), 7_u64.into()]
    );
    assert!(
        matches!(target.form, Form::Select(key) if key.term.source == 0.into() && key.term.column == 1.into())
    );
    let ProbePlan::Keyed(pair) =
        service.pair_probe_target(plan, &file, inner, 1.into(), 3.into())?
    else {
        panic!("unmarked select must admit a pair probe");
    };
    assert_eq!(pair.id, inner);
    assert!(std::ptr::eq(pair.node, target.node));
    assert!(
        matches!(pair.form, Form::Select(key) if key.term.source == 0.into() && key.term.column == 1.into())
    );
    Ok(())
}

const ELIGIBILITY: &str =
    "ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility";

#[test]
fn pair_probe_eligibility_reports_missing_nodes_and_skips_oversized_drivers() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("all eligibility checks complete");
    let point = &snapshot.threads[&std::thread::current().id()].points[ELIGIBILITY];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Skip"], 2);
}

fn bind(condition: Scalar) -> Selection {
    let functions = crate::scalar_selection::factory::new(Off);
    let planner = crate::operator_catalog::concepts::select_execution::factory::new(Off);
    let symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    Selection {
        admission: None,
        candidates: planner.plan_candidates((&condition, &functions).into(), 2.into(), &symbols),
        multiplicity: Multiplicity::All,
        condition,
        values: vec![Scalar::Column(0.into(), 0.into(), CellKind::Number)],
    }
}

fn check<W>(worker: &W)
where
    W: KeyedServicePort<Kit = Recorder>,
{
    assert_eq!(worker.observer(), &Calls(ELIGIBILITY, 0));
    let buffers = FileBuffers::from(Store::<false>::default());
    let partition = crate::kernels::concepts::partition_binding::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    );
    let service = W::Probe::from((worker, &buffers, &partition));
    let numeric = [
        crate::test_dispatch::numeric_shape(3),
        crate::test_dispatch::numeric_shape(4),
    ];
    let selection = bind(Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), 2.into(), CellKind::Number)),
        Box::new(Scalar::Column(1.into(), 3.into(), CellKind::Number)),
    ));
    let forward = PairEquijoinColumns {
        kept: 2.into(),
        partner: 3.into(),
    };
    // The ordinal names the probed partner. The opposite source drives the join.
    assert_eq!(
        service.pair_equijoin_columns(&selection.candidates, 0.into(), &numeric),
        ProbePlan::Keyed(PairEquijoinColumns {
            kept: 3.into(),
            partner: 2.into()
        })
    );
    assert_eq!(
        service.pair_equijoin_columns(&selection.candidates, 1.into(), &numeric),
        ProbePlan::Keyed(forward)
    );
    // The two input shapes have no third source.
    assert_eq!(
        service.pair_equijoin_columns(&selection.candidates, 2.into(), &numeric),
        ProbePlan::Fallback
    );
    assert_eq!(
        service.pair_equijoin_columns(&selection.candidates, 1.into(), &numeric[..1]),
        ProbePlan::Fallback
    );
    let no_key = bind(Scalar::Value(CellKind::Flag, 1_u64.into()));
    assert_eq!(
        service.pair_equijoin_columns(&no_key.candidates, 0.into(), &numeric),
        ProbePlan::Fallback
    );
    let plan = PreparedProgram::default();
    let file = RunPhase::File(0.into());
    let after = RunPhase::AfterLastFile(AdmittedSubjects(&[]));
    let node = PlanNodeId::from(0);
    let column = 0.into();
    // The size guard must run before dereferencing the nonexistent producer.
    assert_eq!(
        service.pair_probe_eligibility(&plan, &file, node, column, 129.into()),
        Ok(ProbeEligibility::Skip)
    );
    assert_eq!(
        service.pair_probe_eligibility(&plan, &file, node, column, 128.into()),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        service.pair_probe_eligibility(&plan, &file, node, column, 129.into()),
        Ok(ProbeEligibility::Skip)
    );
    assert!(matches!(
        service.pair_probe_target(&plan, &after, node, column, 1.into()),
        Ok(ProbePlan::Fallback)
    ));
    assert!(matches!(
        service.pair_probe_target(&plan, &file, node, column, 1.into()),
        Err(OperatorFault::MissingInput)
    ));
    assert!(matches!(
        service.pair_probe_target(&plan, &after, node, column, 1.into()),
        Ok(ProbePlan::Fallback)
    ));
    let anti =
        test_operations::workload(OperatorName::Antijoin, 3, Off).expect("antijoin workload");
    let bound = Index::index(anti.plan.as_ref(), anti.node);
    let OperatorCall::Antijoin(args) = &bound.call else {
        panic!("expected antijoin")
    };
    let left = &anti.input.tables[0];
    assert!(matches!(
        service.probe_target(&anti.plan, &file, anti.node, args, left),
        Ok(ProbePlan::Fallback)
    ));
    // A missing owner still faults before phase-specific fallback.
    assert!(matches!(
        service.probe_target(&plan, &after, node, args, left),
        Err(OperatorFault::MissingInput)
    ));
    assert!(matches!(
        service.probe_target(&anti.plan, &file, anti.node, args, left),
        Ok(ProbePlan::Fallback)
    ));
    assert!(matches!(
        service.probe_target(&plan, &file, node, args, left),
        Err(OperatorFault::MissingInput)
    ));
    assert_eq!(worker.observer(), &Calls(ELIGIBILITY, 3));
}
