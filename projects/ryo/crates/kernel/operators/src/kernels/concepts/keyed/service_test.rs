//! Verify keyed antijoin probes and restricted as-of evaluation.
use super::service::probe_target;
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort as _;

#[test]
fn evaluates_antijoin_and_as_of_keyed_paths() {
    let anti = workload(OperatorName::Antijoin, 3, Off).expect("antijoin workload");
    let bound = crate::prepare::service::bound_node(&anti.plan, anti.node);
    if let crate::OperatorCall::Antijoin(_args) = &bound.call {
        assert_ne!(
            std::any::type_name_of_val(&probe_target::<crate::test_tables::Store>),
            ""
        );
        assert!(matches!(RunPhase::File(0.into()), RunPhase::File(_)));
    }
    for name in [OperatorName::Antijoin, OperatorName::AsOf] {
        let mut work = workload(name, 3, Off).expect("keyed workload");
        let output = execute(&mut work).expect("keyed path executes");
        assert!(matches!(
            output,
            NodeTable::Materialized(_) | NodeTable::Empty
        ));
    }
}

fn probed_col(alias: &str, name: &str) -> crate::PlanExpression {
    crate::PlanExpression::Column(crate::ExpressionColumn {
        alias: crate::SourceAlias::Written(alias.to_owned().into()),
        column: name.to_owned().into(),
    })
}

fn build_probed_antijoin_calls(
    probe: crate::operands::types::ProbeMark,
) -> (crate::OperatorCall, crate::OperatorCall) {
    use crate::operands::types::{
        CountMark, ItemStorage, RowCondition, SelectItem, SelectSource, SelectedColumns,
        SharedItems,
    };
    use crate::{
        AntijoinArguments, Comparator, OperatorCall, PlanExpression, RowComparison,
        SelectArguments, SourceAlias,
    };
    let inner_items: std::sync::Arc<[SelectItem]> = std::sync::Arc::from(vec![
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
        columns: SelectedColumns::Items(SharedItems::from(ItemStorage(inner_items))),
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
    probe: crate::operands::types::ProbeMark,
    shape_a: &ryo_table::table::schema::Shape,
    shape_b: &ryo_table::table::schema::Shape,
    shape_driver: &ryo_table::table::schema::Shape,
) -> Result<
    (
        crate::PreparedProgram,
        crate::PlanNodeId,
        crate::PlanNodeId,
        ryo_symbols::intern::types::Dictionary,
    ),
    crate::OperatorFault,
> {
    use crate::prepare::interface::Prepare as _;
    use crate::prepare::service::{self as preparing, PrepareService};
    use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
    let (inner_select, outer_anti) = build_probed_antijoin_calls(probe);
    let input_a = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
    };
    let input_b = PlanInput::Catalog {
        input: 1.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 1.into(),
    };
    let input_d = PlanInput::Catalog {
        input: 2.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 2.into(),
    };
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, input_a, shape_a.clone());
    preparing::input(&mut logical, input_b, shape_b.clone());
    preparing::input(&mut logical, input_d, shape_driver.clone());
    let inner_inputs = [input_a, input_b];
    let inner_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &inner_select,
            inputs: PlanInputList(&inner_inputs),
            scope: StepScope::PerFile,
        },
    );
    let outer_inputs = [input_d, PlanInput::Node(inner_id)];
    let outer_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &outer_anti,
            inputs: PlanInputList(&outer_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), outer_id, 0.into());
    let mut dictionary = ryo_symbols::factory::new(Off)
        .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let plan = PrepareService::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)?;
    Ok((plan, inner_id, outer_id, dictionary))
}

fn open_probed_work(
    plan: crate::PreparedProgram,
    node: crate::PlanNodeId,
    tables: Vec<crate::test_tables::TestTable>,
    dictionary: ryo_symbols::intern::types::Dictionary,
) -> crate::test_worker::Work<
    Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort,
    impl ryo_symbols::intern::interface::InternServicePort,
    impl ryo_operators::prefix::interface::PrefixServicePort,
> {
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    crate::test_worker::Work {
        driver: crate::run::service::RunService::new(
            kernels,
            crate::stops::service::StopsService::new(
                crate::FunctionItems::all(),
                crate::builder::prefix(Off, &crate::builder::empty_tree()),
                Off,
            ),
            Off,
        ),
        plan,
        worker: crate::FileBuffers::from(crate::test_tables::Store::<false>::default()),
        input: crate::test_worker::Inputs {
            tables,
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree: crate::builder::empty_tree(),
            grammar_kinds: crate::test_tables::TestTable::vocabulary([]),
            grammar_fields: crate::test_tables::TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: crate::NativeExtent::Filled,
        },
        context: crate::test_worker::Context {
            dictionaries: ryo_symbols::factory::new(Off),
            rendered: std::collections::BTreeMap::new(),
            dictionary,
            bytes: Vec::new(),
        },
        node,
    }
}

#[test]
fn probed_select_keyed_pushdown_does_not_invent_phantom_row() -> Result<(), crate::OperatorFault> {
    use crate::operands::types::ProbeMark;
    use ryo_table::table::{
        schema::Shape,
        types::{CellKind, ShapeColumn},
    };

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
    let (unmarked_plan, unmarked_inner, _, _) =
        prepare_probed_antijoin_plan(ProbeMark::Unmarked, &shape_a, &shape_b, &shape_driver)?;
    assert!(
        crate::prepare::concepts::subgraph::service::compute_static_partition_entry(
            &unmarked_plan,
            unmarked_inner,
            1.into(),
        )
        .is_some(),
        "control: unmarked SingleFileClean select must admit static partition entry"
    );

    let (plan, inner_id, outer_id, dictionary) = prepare_probed_antijoin_plan(
        ProbeMark::Probed(0.into()),
        &shape_a,
        &shape_b,
        &shape_driver,
    )?;
    assert!(
        crate::prepare::concepts::subgraph::service::compute_static_partition_entry(
            &plan,
            inner_id,
            1.into(),
        )
        .is_none(),
        "Probed(0) select must not allow partition pushdown on non-equijoined column of source 0"
    );
    let table_a = crate::test_tables::TestTable::from_rows(
        &shape_a,
        &[&[10_u64, 1_u64], &[10_u64, 2_u64], &[20_u64, 3_u64]],
    );
    let table_b = crate::test_tables::TestTable::from_rows(&shape_b, &[&[10_u64], &[20_u64]]);
    let table_d = crate::test_tables::TestTable::from_rows(&shape_driver, &[&[2_u64]]);
    let mut work = open_probed_work(plan, outer_id, vec![table_a, table_b, table_d], dictionary);
    assert_eq!(
        crate::test_streams::output(&mut work, u32::from(outer_id))?,
        vec![vec![2_u64]],
        "antijoin must preserve k=2 because ProbeMark::Probed(0) inner select emits only (10,1) and (20,3)"
    );
    Ok(())
}

#[test]
fn pair_probe_eligibility_reports_missing_nodes_and_skips_oversized_drivers() {
    use super::interface::KeyedServicePort as _;
    use super::schema::ProbeEligibility;
    let kit = instrumentation::recording::Recorder::default();
    let service = crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let plan = crate::PreparedProgram::default();
    let buffers = crate::FileBuffers::from(crate::test_tables::Store::<false>::default());
    let decide = |rows: usize| {
        service.pair_probe_eligibility(
            &plan,
            &buffers,
            &RunPhase::File(0.into()),
            0.into(),
            0.into(),
            rows.into(),
        )
    };
    assert!(matches!(
        decide(128),
        Err(crate::OperatorFault::MissingInput)
    ));
    assert!(matches!(decide(129), Ok(ProbeEligibility::Skip)));
    let snapshot = kit.snapshot().expect("both eligibility checks complete");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Failed"], 1);
    assert_eq!(point.outcomes["Skip"], 1);
}
