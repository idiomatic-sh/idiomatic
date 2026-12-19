//! Verify witness-dropping vs key-preserving multiplicity decisions for `Select`.
use super::interface::SelectUniquenessServicePort;
use super::schema::BoundProjectionFacts;
use super::types::{KeyUniqueness, ProjectionFacts, RowDelivery};
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::select_uniqueness::schema::BoundProjection;
use crate::operands::types::{
    CaptureSeparator, CountMark, CountedRows, ProbeMark, RowCondition, SelectItem, SelectSource,
    SelectedColumns, SharedItems,
};
use crate::operator_catalog::collections::operators::select::types::Multiplicity;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{
    LogicalNode, MultiplicityBlindness, PlanInput, PlanInputList, StepScope, TreeForm, TreeInput,
};
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{Context, Inputs, Work};
use crate::{
    compare::types::ExpressionColumn, compare::types::LiteralText, compare::types::PlanExpression,
    compare::types::RowComparison, compare::types::SourceAlias,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::CaptureArguments, operator_catalog::types::GroupCountArguments,
    operator_catalog::types::GroupOrderArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::SelectArguments,
    prepare::types::PreparedProgram, run::types::NativeExtent, steps::types::PlanNodeId,
    test_operations,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::ops::Index;
use std::sync::Arc;

fn shape_of(cols: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        cols.iter()
            .map(|(name, kind)| ShapeColumn {
                name: (*name).to_owned().into(),
                kind: *kind,
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn witness_keeping_enrichment_stays_all_while_node_or_witness_drop_is_distinct_when_blind() {
    let mut work =
        test_operations::workload(OperatorName::Select, 3, Off).expect("select workload");
    let kit = Recorder::default();
    let service = super::factory::new(kit.clone());
    let enrich_left = shape_of(&[("node", CellKind::Node), ("kind", CellKind::Symbol)]);
    let syntax_right = shape_of(&[("id", CellKind::Node), ("text", CellKind::Symbol)]);
    let condition = Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(
            0.into(),
            ColumnNumber::from(0_u32),
            CellKind::Node,
        )),
        Box::new(Scalar::Column(
            1.into(),
            ColumnNumber::from(0_u32),
            CellKind::Node,
        )),
    );
    let kept_enrichment = vec![
        Scalar::Column(0.into(), ColumnNumber::from(0_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    let parent_left = shape_of(&[("parent", CellKind::Node), ("id", CellKind::Node)]);
    let dropped_node_key = vec![
        Scalar::Column(0.into(), ColumnNumber::from(0_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    let dropped_witness = vec![
        Scalar::Column(0.into(), ColumnNumber::from(1_u32), CellKind::Node),
        Scalar::Column(1.into(), ColumnNumber::from(1_u32), CellKind::Symbol),
    ];
    if let Some(bound) = prepared::edit_graph(&mut work.plan).nodes.get_mut(0) {
        bound.profile.multiplicity_blind = MultiplicityBlindness::Blind;
        bound.producers = vec![
            crate::prepare::types::Producer::Node(0.into()),
            crate::prepare::types::Producer::Relation(0.into()),
        ];
    }
    assert_eq!(
        service.select_multiplicity(
            BoundProjection::from(BoundProjectionFacts {
                program: &work.plan,
                node: work.node,
                shapes: &[&enrich_left, &syntax_right],
                condition: &condition,
                values: &kept_enrichment
            })
            .0
        ),
        RowDelivery::All,
        "enrichment join keeping all Node columns and equijoin witness must stay Multiplicity::All"
    );
    assert_eq!(
        service.select_multiplicity(
            BoundProjection::from(BoundProjectionFacts {
                program: &work.plan,
                node: work.node,
                shapes: &[&parent_left, &syntax_right],
                condition: &condition,
                values: &dropped_node_key
            })
            .0
        ),
        RowDelivery::Distinct,
        "dropping a non-equijoined Node column (parent_rows pattern) must deduplicate"
    );
    assert_eq!(
        service.select_multiplicity(
            BoundProjection::from(BoundProjectionFacts {
                program: &work.plan,
                node: work.node,
                shapes: &[&parent_left, &syntax_right],
                condition: &condition,
                values: &dropped_witness
            })
            .0
        ),
        RowDelivery::Distinct,
        "dropping the non-File equijoin witness under Blind multiplicity must deduplicate"
    );
    let snapshot = kit.snapshot().expect("three multiplicity decisions");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::select_uniqueness::service::select_multiplicity"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["All"], 1);
    assert_eq!(point.outcomes["Distinct"], 2);
}

fn work_from_prepared(
    plan: PreparedProgram,
    node: PlanNodeId,
    tables: Vec<TestTable>,
    dictionary: Dictionary,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let kernels = crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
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
fn capture_projection_deduplicates_and_group_count_every_counts_once() -> Result<(), OperatorFault>
{
    let symbols = crate::kernel_fixture::symbols(Off);
    let mut dictionary = symbols.layer(&FrozenDictionary::default());
    let path_word = u64::from(u32::from(
        symbols.intern(&mut dictionary, "xyz".as_bytes().into()),
    ));
    let tree_shape = shape_of(&[("id", CellKind::Node), ("path", CellKind::Symbol)]);
    let cols = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let tree_input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let capture_call = OperatorCall::Capture(CaptureArguments {
        from: 0.into(),
        path: "path".to_owned().into(),
        pattern: LiteralText::from("{a}{b}".to_owned()),
        captures: vec!["a".to_owned().into(), "b".to_owned().into()],
        separator: CaptureSeparator::Unwritten,
    });
    let select_items: Arc<[SelectItem]> = Arc::from(vec![SelectItem {
        name: "id".to_owned().into(),
        value: PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: "id".to_owned().into(),
        }),
    }]);
    let select_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::Items(SharedItems::from(select_items)),
        condition: RowCondition::Every,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let count_call = OperatorCall::GroupCount(GroupCountArguments {
        from: 0.into(),
        keys: vec!["id".to_owned().into()],
        count: "n".to_owned().into(),
        distinct: CountedRows::Every,
    });

    let builder = crate::prepare::concepts::logical_program::factory::new(Off);

    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, tree_input, tree_shape.clone());
    let cap_inputs = [tree_input];
    let cap_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &capture_call,
            inputs: PlanInputList(&cap_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_inputs = [PlanInput::Node(cap_id)];
    let sel_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&sel_inputs),
            scope: StepScope::PerFile,
        },
    );
    let cnt_inputs = [PlanInput::Node(sel_id)];
    let cnt_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &count_call,
            inputs: PlanInputList(&cnt_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), cnt_id, 0.into());

    let kernels = crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let prepare = crate::run_factory::planner(
        kernels,
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    );
    let plan = prepare.prepare(&logical, &[], &mut dictionary)?;
    let input_table = TestTable::from_rows(&tree_shape, &[&[10_u64, path_word]]);
    let mut work = work_from_prepared(plan, cnt_id, vec![input_table], dictionary);
    assert_eq!(
        crate::test_streams::output(&mut work, u32::from(cnt_id))?,
        vec![vec![10_u64, 1_u64]],
        "Capture -> Select projecting out capture columns must deduplicate so GroupCount(Every) sees 1 row, not 2"
    );
    Ok(())
}

fn group_min_pair_calls(probe: ProbeMark) -> [OperatorCall; 4] {
    let col = |alias: &str, name: &str| {
        PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written(alias.to_owned().into()),
            column: name.to_owned().into(),
        })
    };
    let mut select_items = vec![
        SelectItem {
            name: "k".to_owned().into(),
            value: col("l", "k"),
        },
        SelectItem {
            name: "ord".to_owned().into(),
            value: col("l", "ord"),
        },
    ];
    // A probe on a non-key leaves the right id unprojected. Keeping the entire
    // left row makes its own distinctness decisive for pair uniqueness.
    let right_on = if matches!(probe, ProbeMark::Probed(_)) {
        select_items.push(SelectItem {
            name: "v".to_owned().into(),
            value: col("l", "v"),
        });
        "witness"
    } else {
        "id"
    };
    let select_items: Arc<[SelectItem]> = Arc::from(select_items);
    [
        OperatorCall::GroupMin(GroupOrderArguments {
            from: 0.into(),
            keys: vec!["k".to_owned().into()],
            order: "ord".to_owned().into(),
        }),
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                alias: SourceAlias::Unwritten,
                step: 0.into(),
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        OperatorCall::Select(SelectArguments {
            sources: vec![
                SelectSource {
                    alias: SourceAlias::Written("l".to_owned().into()),
                    step: 0.into(),
                },
                SelectSource {
                    alias: SourceAlias::Written("r".to_owned().into()),
                    step: 1.into(),
                },
            ],
            columns: SelectedColumns::Items(SharedItems::from(select_items)),
            condition: RowCondition::Tested(
                PlanExpression::Compare(RowComparison {
                    comparator: Comparator::Equal,
                    left: Box::new(col("l", "k")),
                    right: Box::new(col("r", right_on)),
                })
                .into(),
            ),
            probe,
            count: CountMark::Unmarked,
        }),
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec!["k".to_owned().into()],
            right_on: vec!["k".to_owned().into()],
        }),
    ]
}

fn build_group_min_pair_plan(
    probe: ProbeMark,
    dup_shape: &Shape,
    right_shape: &Shape,
) -> Result<(PreparedProgram, PlanNodeId, Dictionary), OperatorFault> {
    let [gmin_call, right_wrap_call, join_call, anti_call] = group_min_pair_calls(probe);
    let dup_input = PlanInput::Relation(0.into());
    let right_cols = [ColumnNumber::from(0_u32), ColumnNumber::from(1_u32)];
    let right_tree = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxTree,
        slot: 1.into(),
        form: TreeForm::Elements,
        columns: &right_cols,
    });
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, dup_input, dup_shape.clone());
    builder.input(&mut logical, right_tree, right_shape.clone());
    let gmin_inputs = [dup_input];
    let gmin_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &gmin_call,
            inputs: PlanInputList(&gmin_inputs),
            scope: StepScope::PerFile,
        },
    );
    let rwrap_inputs = [right_tree];
    let rwrap_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &right_wrap_call,
            inputs: PlanInputList(&rwrap_inputs),
            scope: StepScope::PerFile,
        },
    );
    let join_inputs = [PlanInput::Node(gmin_id), PlanInput::Node(rwrap_id)];
    let join_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &join_call,
            inputs: PlanInputList(&join_inputs),
            scope: StepScope::PerFile,
        },
    );
    let anti_inputs = [dup_input, PlanInput::Node(join_id)];
    let anti_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &anti_call,
            inputs: PlanInputList(&anti_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), anti_id, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let kernels = crate::test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let prepare = crate::run_factory::planner(
        kernels,
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    );
    let plan = prepare.prepare(&logical, &[], &mut dictionary)?;
    Ok((plan, join_id, dictionary))
}

#[test]
fn group_min_duplicate_ties_deduplicated_in_pair_select() -> Result<(), OperatorFault> {
    assert_group_min_ties(ProbeMark::Unmarked, &[1, 99], &[1, 5])
}

#[test]
fn retaining_every_group_min_column_does_not_make_tied_rows_unique() -> Result<(), OperatorFault> {
    assert_group_min_ties(ProbeMark::Probed(1.into()), &[99, 1], &[1, 5, 100])
}

fn assert_group_min_ties(
    probe: ProbeMark,
    right: &[u64],
    expected: &[u64],
) -> Result<(), OperatorFault> {
    let dup_shape = shape_of(&[
        ("k", CellKind::Node),
        ("ord", CellKind::Number),
        ("v", CellKind::Node),
    ]);
    let right_shape = shape_of(&[("id", CellKind::Node), ("witness", CellKind::Node)]);
    let (plan, join_id, dictionary) = build_group_min_pair_plan(probe, &dup_shape, &right_shape)?;

    let bound_join = Index::index(plan.as_ref(), join_id);
    let Some(step) = bound_join.binding.as_deref() else {
        panic!("join must be bound");
    };
    let BoundOperation::Select(sel) = &step.0.data else {
        panic!("join must bind as Select");
    };
    let facts = BoundProjection::from(BoundProjectionFacts {
        program: &plan,
        node: join_id,
        shapes: &[&dup_shape, &right_shape],
        condition: &sel.condition,
        values: &sel.values,
    })
    .0;
    assert_eq!(
        facts,
        ProjectionFacts::Join {
            witness: KeyUniqueness::NonUnique,
            pair: KeyUniqueness::NonUnique,
        },
        "GroupMin inherits duplicate ties from its input even when every left column survives"
    );
    assert_eq!(
        super::factory::new(Off).select_multiplicity(facts),
        RowDelivery::Distinct,
        "the pair must collapse duplicate GroupMin rows"
    );
    assert_eq!(sel.multiplicity, Multiplicity::Distinct);

    let dup_table = TestTable::from_rows(
        &dup_shape,
        &[&[1_u64, 5_u64, 100_u64], &[1_u64, 5_u64, 100_u64]],
    );
    let right_table = TestTable::from_rows(&right_shape, &[right]);
    let mut work = work_from_prepared(plan, join_id, vec![dup_table, right_table], dictionary);
    assert_eq!(
        crate::test_streams::output(&mut work, u32::from(join_id))?,
        [expected],
        "the projection must emit the tied GroupMin row once"
    );
    Ok(())
}

#[test]
fn pair_key_can_recover_a_dropped_witness() {
    check(&super::factory::new(Off));
}

fn check(service: &impl SelectUniquenessServicePort) {
    assert_eq!(
        service.select_multiplicity(ProjectionFacts::Join {
            witness: KeyUniqueness::NonUnique,
            pair: KeyUniqueness::Unique
        }),
        RowDelivery::All
    );
    assert_eq!(
        service.select_multiplicity(ProjectionFacts::Join {
            witness: KeyUniqueness::NonUnique,
            pair: KeyUniqueness::NonUnique
        }),
        RowDelivery::Distinct
    );
    assert_eq!(
        service.select_multiplicity(ProjectionFacts::SingleSource(KeyUniqueness::NonUnique)),
        RowDelivery::Distinct
    );
    assert_eq!(
        service.select_multiplicity(ProjectionFacts::SingleSource(KeyUniqueness::Unique)),
        RowDelivery::All
    );
}
