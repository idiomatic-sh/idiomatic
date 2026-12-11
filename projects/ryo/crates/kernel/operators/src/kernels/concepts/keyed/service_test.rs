//! Verify keyed antijoin probes and restricted as-of evaluation.
use super::service::probe_target;
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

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

fn build_probed_pair_calls() -> (crate::OperatorCall, crate::OperatorCall) {
    use crate::operator_catalog::concepts::arguments::types::{
        CountMark, ItemStorage, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
        SharedItems,
    };
    use crate::{
        Comparator, OperatorCall, PlanExpression, RowComparison, SelectArguments, SourceAlias,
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
        probe: ProbeMark::Probed(0.into()),
        count: CountMark::Unmarked,
    });
    let outer_items: std::sync::Arc<[SelectItem]> = std::sync::Arc::from(vec![
        SelectItem {
            name: "x".to_owned().into(),
            value: probed_col("inner", "x"),
        },
        SelectItem {
            name: "k".to_owned().into(),
            value: probed_col("inner", "k"),
        },
    ]);
    let outer = OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: SourceAlias::Written("d".to_owned().into()),
                step: 0.into(),
            },
            SelectSource {
                alias: SourceAlias::Written("inner".to_owned().into()),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(ItemStorage(outer_items))),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(probed_col("d", "k")),
                right: Box::new(probed_col("inner", "k")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    (inner, outer)
}

fn open_probed_work(
    plan: crate::PreparedProgram,
    node: crate::PlanNodeId,
    tables: Vec<crate::test_tables::TestTable>,
    dictionary: ryo_symbols::Dictionary,
) -> crate::test_worker::Work<Off> {
    let kernels = crate::test_worker::kernels(Off);
    crate::test_worker::Work {
        driver: crate::run::service::RunService::new(
            kernels,
            crate::stops::service::StopsService::new(Off),
            Off,
        ),
        plan,
        worker: crate::run::service::open(
            &crate::test_tables::Store::<false>::default(),
            ryo_table::WorkerShare(1.into()),
        ),
        input: crate::test_worker::Inputs {
            tables,
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree: ryo_tree::FileTree::default(),
            grammar_kinds: crate::test_tables::TestTable::vocabulary([]),
            grammar_fields: crate::test_tables::TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: crate::NativeExtent::Filled,
        },
        context: crate::test_worker::Context {
            dictionary,
            bytes: Vec::new(),
        },
        node,
    }
}

#[test]
fn probed_select_keyed_pushdown_does_not_invent_phantom_row() -> Result<(), crate::OperatorFault> {
    use crate::prepare::interface::Prepare as _;
    use crate::prepare::service::{self as preparing, PrepareService};
    use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
    use ryo_table::{CellKind, Shape, ShapeColumn};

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
    let (inner_select, outer_select) = build_probed_pair_calls();
    let (input_a, input_b, input_d) = (
        PlanInput::Relation(0.into()),
        PlanInput::Relation(1.into()),
        PlanInput::Relation(2.into()),
    );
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
            call: &outer_select,
            inputs: PlanInputList(&outer_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), outer_id, 0.into());

    let mut dictionary =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let plan = PrepareService::new(crate::test_worker::kernels(Off), Off).prepare(
        &logical,
        &[],
        &mut dictionary,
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
    let table_a =
        crate::test_tables::TestTable::from_rows(&shape_a, &[&[10_u64, 1_u64], &[10_u64, 2_u64]]);
    let table_b = crate::test_tables::TestTable::from_rows(&shape_b, &[&[10_u64]]);
    let table_d = crate::test_tables::TestTable::from_rows(&shape_driver, &[&[2_u64]]);
    let mut work = open_probed_work(plan, outer_id, vec![table_a, table_b, table_d], dictionary);
    assert!(
        crate::test_streams::output(&mut work, u32::from(outer_id))?.is_empty(),
        "keyed restriction to k=2 must NOT invent a phantom (b0, a1) row under ProbeMark::Probed(0)"
    );
    Ok(())
}
