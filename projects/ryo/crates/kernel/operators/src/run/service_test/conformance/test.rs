//! Archived join presentation, missing source, and delayed regex faults through the physical worker.
#![cfg(test)]
use crate::operator_catalog::concepts::operator_bindings;
use crate::operator_catalog::types::OperatorName::{Project, Select};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedOverview;
use crate::prepare::types::RuleDemands;
use crate::test_tables::TestTable;
use crate::{
    cases, compare::types::PlanExpression, compare::types::SourceAlias,
    operands::types::OptionalColumn, operands::types::SelectedColumns, operands::types::StepInputs,
    operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::SourceMatchesArguments, operator_catalog::types::SpanBoundsArguments,
    operator_catalog::types::UnionArguments, operator_catalog::types::WorklistArguments,
    prepare::interface::PrepareServicePort as _, prepare::types::LogicalNode,
    prepare::types::PlanInput, prepare::types::PlanInputList, prepare::types::StepScope,
    run::types::NodeTable, test_dispatch, test_streams, test_worker,
};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ColumnName, ShapeColumn};

const BOUNDARY: &str = "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/conformance_boundary/test.rs";

#[test]
fn ordered_join_and_binary_arity() {
    let join = test_streams::join("0", "0", &[("left", "l", "1"), ("right", "r", "1")]);
    let actual = test_dispatch::hosted_rowset(
        &join,
        &[
            (2, &[&[1, 10], &[1, 11], &[2, 12]]),
            (2, &[&[1, 20], &[2, 21], &[1, 22]]),
        ],
    )
    .expect("ordered joined table");
    cases::check(
        BOUNDARY,
        "a_join_keeps_each_left_row_with_its_right_matches_in_order",
        &vec![
            vec![10, 20],
            vec![10, 22],
            vec![11, 20],
            vec![11, 22],
            vec![12, 21],
        ],
        &actual,
    );
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let shape = test_dispatch::numeric_shape(2);
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let answers = [&join, &union].map(|call| catalog.shape(call, &[&shape]));
    cases::check(
        BOUNDARY,
        "a_binary_schema_without_its_second_input_is_refused",
        &[
            Err(OperatorFault::MissingInput),
            Err(OperatorFault::MissingInput),
        ],
        &answers,
    );
}

/// The original four published small populations, including the worklist's self-edge.
#[test]
fn independent_ordered_bags_and_deliberately_altered_rows() {
    let input: &[&[u64]] = &[&[2], &[1], &[2]];
    let selected =
        test_dispatch::hosted_rowset(&test_streams::all_selected(), &[(1, input)]).unwrap();
    let expected_select = vec![vec![2], vec![1], vec![2]];
    assert_eq!(selected, expected_select);
    cases::check(
        BOUNDARY,
        "conformance_detects_a_deliberately_dropped_or_reordered_result",
        &[true, false, false, false],
        &[
            expected_select == selected,
            expected_select == selected[1..],
            selected == [vec![1], vec![2], vec![2]],
            selected.is_empty(),
        ],
    );
    let join = test_streams::join("0", "0", &[("left", "l", "1"), ("right", "r", "1")]);
    let joined = test_dispatch::hosted_rowset(
        &join,
        &[(2, &[&[2, 8], &[1, 7]]), (2, &[&[1, 4], &[2, 5], &[2, 6]])],
    )
    .unwrap();
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let combined = test_dispatch::hosted_rowset(&union, &[(1, input), (1, &[&[3], &[1]])]).unwrap();
    let name = |text: &str| ColumnName::from(text.to_owned());
    let walk = OperatorCall::Worklist(WorklistArguments {
        from: 0.into(),
        edges: 1.into(),
        lattice: 2.into(),
        root: name("0"),
        state: name("1"),
        source: name("0"),
        destination: name("1"),
        order: name("2"),
        before: name("3"),
        after: name("4"),
        lower: name("0"),
        upper: name("1"),
        root_keys: vec![],
        edge_keys: vec![],
        output: name("reached"),
        written_inputs: StepInputs(vec![0.into(), 1.into(), 2.into()]),
    });
    let walked = test_dispatch::hosted_rowset(
        &walk,
        &[
            (2, &[&[1, 0]]),
            (5, &[&[1, 2, 0, 0, 1], &[2, 2, 0, 1, 0]]),
            (2, &[&[0, 1]]),
        ],
    )
    .unwrap();
    cases::check(
        BOUNDARY,
        "select_join_union_and_worklist_keep_independent_ordered_bags",
        &[
            expected_select,
            vec![vec![8, 5], vec![8, 6], vec![7, 4]],
            vec![vec![2], vec![1], vec![3]],
            vec![vec![1, 1, 2, 0, 0, 1], vec![1, 2, 2, 0, 1, 1]],
        ],
        &[selected, joined, combined, walked],
    );
}

fn named(name: &str, kind: CellKind) -> Shape {
    Shape::from(vec![ShapeColumn {
        name: name.to_owned().into(),
        kind,
    }])
}

fn physical(call: &OperatorCall, shapes: &[Shape]) -> Result<NodeTable<TestTable>, OperatorFault> {
    let inputs =
        (0..u32::try_from(shapes.len()).unwrap()).map(|index| PlanInput::Relation(index.into()));
    let tables = shapes
        .iter()
        .map(|shape| TestTable::from_rows(shape, &[&[3]]))
        .collect();
    let mut worker = test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        call,
        inputs,
        shapes,
        tables,
        Off,
    )?;
    test_worker::execute(&mut worker)
}

/// Four authentic unary shapes with the original out-of-range column requested by name.
fn invalid_unary() -> [OperatorCall; 4] {
    let col = |name: &str| ColumnName::from(name.to_owned());
    let OperatorCall::Select(mut select) = test_streams::all_selected() else {
        panic!("select fixture")
    };
    select.sources[0].alias = SourceAlias::Written("lhs".to_owned().into());
    select.columns = SelectedColumns::Items(
        vec![crate::operands::types::SelectItem {
            name: col("99"),
            value: PlanExpression::Column(crate::compare::types::ExpressionColumn {
                alias: select.sources[0].alias.clone(),
                column: col("99"),
            }),
        }]
        .into(),
    );
    let absent = OptionalColumn::Unwritten;
    [
        OperatorCall::Select(select),
        test_streams::project(&["99"]),
        OperatorCall::SourceMatches(SourceMatchesArguments {
            from: 0.into(),
            span: col("99"),
            base_line: absent.clone(),
            pattern: ".".to_owned().into(),
            output: col("match"),
            line_output: absent.clone(),
            capture: absent.clone(),
            capture_output: absent.clone(),
            capture_text_output: absent.clone(),
            capture_line_output: absent,
            capture_texts: vec![],
        }),
        OperatorCall::SpanBounds(SpanBoundsArguments {
            from: 0.into(),
            span: col("99"),
            start_output: col("start"),
            end_output: col("end"),
        }),
    ]
}

#[test]
fn missing_unary_and_binary_columns_preserve_diagnostics() {
    let number = named("0", CellKind::Number);
    let span = named("0", CellKind::Span);
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    for (call, shape) in invalid_unary()
        .into_iter()
        .zip([&number, &number, &span, &span])
    {
        let kind = catalog.name(&call);
        let missing = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "99".to_owned().into(),
            shape: shape.clone(),
        }));
        let declaration = catalog.shape(&call, &[shape]);
        if matches!(kind, Select | Project) {
            assert_eq!(declaration, Err(missing.clone()));
        } else {
            // Append-only named schemas are available before a source span is read.
            let declared = declaration.expect("append-only schema");
            assert!(declared.as_ref().len() > 1);
        }
        assert_eq!(
            physical(&call, std::slice::from_ref(shape)).expect_err("column 99"),
            missing
        );
    }
    let valid = test_streams::project(&["0"]);
    let NodeTable::Materialized(rows) = physical(&valid, std::slice::from_ref(&number)).unwrap()
    else {
        panic!("expected valid independent whole answer")
    };
    cases::check(
        BOUNDARY,
        "schema_failures_and_emitter_prefix_survive_the_common_path",
        &vec![vec![3]],
        &rows.rows_as_words(),
    );

    let join = test_streams::join("0", "0", &[("missing", "l", "99")]);
    let pair = [number.clone(), number.clone()];
    let expected = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: "99".to_owned().into(),
        shape: number.clone(),
    }));
    assert_eq!(
        catalog.shape(&join, &[&number, &number]),
        Err(expected.clone())
    );
    assert_eq!(
        physical(&join, &pair).expect_err("missing projection"),
        expected
    );
    let union = OperatorCall::Union(UnionArguments {
        left: 0.into(),
        right: 1.into(),
        extra: Vec::new(),
    });
    let incompatible = named("span", CellKind::Span);
    let wrong = OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
        name: "0".to_owned().into(),
        shape: incompatible.clone(),
    }));
    assert_eq!(
        physical(&union, &[number.clone(), incompatible]).expect_err("missing named right column"),
        wrong
    );
    // The selected build-139 implementation aligns by name; it never inspects same-named right kinds.
    let NodeTable::Materialized(raw) = physical(&union, &[number, span]).unwrap() else {
        panic!("same-named union")
    };
    assert_eq!(raw.kind(0.into()), CellKind::Number);
    cases::check(
        BOUNDARY,
        "binary_bad_shape_missing_input_and_sink_prefix_remain_observable",
        &vec![vec![3]],
        &raw.rows_as_words(),
    );
}

#[test]
fn six_positive_operators_report_their_scoped_source_reads() {
    let source = |id: u32, relation| PlanInput::Catalog {
        input: id.into(),
        relation,
        slot: 0.into(),
    };
    let relations = [source(11, Relation::Function), source(17, Relation::Scope)];
    let catalog = crate::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off);
    let mut collected = Vec::new();
    for kind in [
        Select,
        Project,
        OperatorName::Join,
        OperatorName::Union,
        OperatorName::SourceMatches,
        OperatorName::SpanBounds,
    ] {
        let call = if kind == OperatorName::Join {
            test_streams::join("key", "key", &[("left", "l", "key")])
        } else {
            crate::test_operations::calls()
                .into_iter()
                .find(|call| catalog.name(call) == kind)
                .unwrap()
        };
        let count = catalog.inputs(&call).0.len();
        let inputs = &relations[..count];
        let builder = crate::prepare::concepts::logical_program::factory::new(Off);
        let mut logical = LogicalProgram::default();
        for &input in inputs {
            builder.input(&mut logical, input, crate::test_operations::schema());
        }
        let id = builder.node(
            &mut logical,
            LogicalNode {
                call: &call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, 3.into(), id, 0.into());
        let mut words = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
        let plan = crate::run_factory::planner(
            test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
            crate::kernel_fixture::symbols(Off),
            crate::run_factory::relation_catalog(Off),
            crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
            Off,
        )
        .prepare(&logical, &[], &mut words)
        .unwrap();
        assert_eq!(PreparedOverview::from(&plan).refused.len(), 0);
        let mut reads = RuleDemands::from((&plan, 3.into()))
            .0
            .iter()
            .map(|demand| u32::from(demand.input))
            .collect::<Vec<_>>();
        reads.sort_unstable();
        reads.dedup();
        collected.push(reads);
    }
    cases::check(
        BOUNDARY,
        "positive_row_contracts_keep_partial_input_distinction",
        &vec![
            vec![11],
            vec![11],
            vec![11, 17],
            vec![11, 17],
            vec![11],
            vec![11],
        ],
        &collected,
    );
}
