//! Compare file-decided stops with the actual prepared worker execution.
use crate::test_tables::TestTable;
use crate::test_worker::{self as worker, Work};
use crate::{
    ExpressionColumn, NodeTable, OperatorCall, PlanConstant, PlanExpression, PlanInput,
    RowComparison, RowCondition, SelectArguments, SelectSource, SelectedColumns, SourceAlias,
    StopAnswer, Stops as _, StopsService, TreeForm, TreeInput,
};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};

fn equals(column: &str, text: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: crate::Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: column.to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            text.to_owned().into(),
        ))),
    })
}

fn select(condition: PlanExpression) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(condition.into()),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    })
}

fn shape(names: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        names
            .iter()
            .map(|(name, kind)| ShapeColumn {
                name: (*name).to_owned().into(),
                kind: *kind,
            })
            .collect::<Vec<_>>(),
    )
}

fn stop(work: &mut Work<Off>) -> StopAnswer {
    StopsService::new(Off).stopped(
        &work.plan,
        work.node,
        &mut work.worker,
        &mut work.input,
        &mut work.context,
    )
}

#[test]
fn stops_no_rows_leaf_only_after_relation_is_already_filled() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let table = TestTable::from_rows(&schema, &[]);
    let base = OperatorCall::Base(0.into());
    let mut work = worker::restore(
        &base,
        [PlanInput::Relation(0.into())],
        &[schema],
        vec![table],
        Off,
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert_eq!(
        stop(&mut work),
        StopAnswer::Proceed,
        "unfilled base relation must not be eagerly filled by StopsService::stopped"
    );
    assert!(
        work.input.fail_next_fill,
        "StopsService must never invoke PlanInputs::fill on an unfilled relation"
    );
    work.input.fail_next_fill = false;
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    assert_eq!(stop(&mut work), StopAnswer::Empty);
}

#[test]
fn stops_literal_absent_leaf_is_non_filling_and_uses_already_filled_relation() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let source = TestTable::from_rows(&schema, &[&[48]]);
    let call = select(equals("name", "field"));
    let mut work = worker::restore(
        &call,
        [PlanInput::Relation(0.into())],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.fail_next_fill = true;
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    assert!(
        work.input.fail_next_fill,
        "StopsService must not trigger a provider fill for an unfilled literal leaf"
    );
    work.input.fail_next_fill = false;
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    assert_eq!(
        u64::from(crate::run::service::counts(&work.worker).step_runs),
        1
    );
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    crate::run::service::ended(&mut work.worker);
    work.input.fail_next_fill = true;
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
    assert!(work.input.fail_next_fill);
}

#[test]
fn file_path_mismatch_stops_only_the_open_file() {
    let schema = shape(&[("file", CellKind::File)]);
    let source = TestTable::from_rows(&schema, &[&[17]]);
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::Relation::SyntaxTree,
        slot: 0.into(),
    };
    for (path, expected) in [
        ("other/file.py", StopAnswer::Empty),
        ("django/input.py", StopAnswer::Proceed),
    ] {
        let mut work = worker::restore(
            &select(equals("file", path)),
            [catalog],
            std::slice::from_ref(&schema),
            vec![source.clone()],
            Off,
        )
        .unwrap();
        assert_eq!(stop(&mut work), expected);
        work.input.closed = true;
        assert_eq!(stop(&mut work), StopAnswer::Proceed);
    }
}

#[test]
fn general_file_domain_does_not_falsely_reject_foreign_or_absent_file_rows() {
    let schema = shape(&[("file", CellKind::File), ("id", CellKind::Node)]);
    let left_rows = TestTable::from_rows(&schema, &[&[0, 1], &[u64::MAX, 2]]);
    let right_rows = TestTable::from_rows(&schema, &[&[1, 1]]);
    let neq_files = PlanExpression::Compare(RowComparison {
        comparator: crate::Comparator::NotEqual,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("l".to_owned().into()),
            column: "file".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Written("r".to_owned().into()),
            column: "file".to_owned().into(),
        })),
    });
    let join_call = OperatorCall::Select(SelectArguments {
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
        columns: SelectedColumns::Items(
            vec![crate::SelectItem {
                name: "id".to_owned().into(),
                value: PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Written("l".to_owned().into()),
                    column: "id".to_owned().into(),
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(neq_files.into()),
        count: crate::CountMark::Unmarked,
        probe: crate::ProbeMark::Unmarked,
    });
    let mut work = worker::restore_graph(
        &[(
            &join_call,
            &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
        )],
        &[schema.clone(), schema],
        vec![left_rows, right_rows],
        Off,
    )
    .unwrap();
    assert_eq!(
        stop(&mut work),
        StopAnswer::Proceed,
        "FileDomain::General must not substitute open_file for CellKind::File columns in StopsService"
    );
    let NodeTable::Materialized(table) = worker::execute(&mut work).unwrap() else {
        panic!("expected non-empty rows for l.file != r.file over General relation");
    };
    assert_eq!(
        table.rows_as_words(),
        vec![vec![1], vec![2]],
        "foreign and absent file rows must survive l.file != r.file"
    );
}

#[test]
fn stops_kinds_absent() {
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;
    let schema = shape(&[("kind", CellKind::Symbol)]);
    let source = TestTable::from_rows(&schema, &[&[0]]);
    let tree = TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[1.into()],
    };
    let mut work = worker::restore_graph(
        &[(&select(equals("kind", "Class")), &[PlanInput::Tree(tree)])],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.extent = crate::NativeExtent::Whole;
    let id = crate::Resources::symbols(&mut work.context).intern(b"Class".as_slice().into());
    work.input.grammar_kinds = TestTable::vocabulary([u64::from(u32::from(id)).into()]);
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    let mut write = ryo_tree::tree_write::service::writer(&mut work.input.tree, 1.into());
    write.enter_node(0.into(), 0.into(), 0.into());
    write.leave_node(1.into());
    let _tree = ryo_tree::tree_write::service::finished(&mut write);
    crate::run::service::ended(&mut work.worker);
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
}

#[test]
fn stops_leaf_order() {
    let schema = shape(&[("name", CellKind::Symbol), ("file", CellKind::File)]);
    let test = PlanExpression::And(crate::ExpressionPair {
        left: Box::new(equals("name", "field")),
        right: Box::new(equals("file", "elsewhere.py")),
    });
    let source = TestTable::from_rows(&schema, &[&[7, 0]]);
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::Relation::SyntaxTree,
        slot: 0.into(),
    };
    let mut work = worker::restore(&select(test), [catalog], &[schema], vec![source], Off).unwrap();
    work.input.fail_next_fill = true;
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    assert!(
        work.input.fail_next_fill,
        "the path decided the node before its provider was asked"
    );
}

/// Reuse the same plan ordinal and physical file number with different file-only predicates.
#[test]
fn a_file_reads_only_the_tests_decided_for_it() {
    fn numeric(value: i64) -> PlanExpression {
        PlanExpression::Literal(crate::test_streams::number(value))
    }
    let shape = shape(&[("word", CellKind::Number)]);
    for (right, expected) in [(1, StopAnswer::Proceed), (2, StopAnswer::Empty)] {
        let mut worker = worker::restore(
            &select(PlanExpression::Compare(RowComparison {
                comparator: crate::Comparator::Equal,
                left: Box::new(numeric(1)),
                right: Box::new(numeric(right)),
            })),
            [PlanInput::Relation(0.into())],
            std::slice::from_ref(&shape),
            vec![TestTable::from_rows(&shape, &[&[77], &[88]])],
            Off,
        )
        .unwrap();
        worker.input.fail_next_fill = true;
        for _ in 0..2_u8 {
            assert_eq!(stop(&mut worker), expected);
            assert!(
                worker.input.fail_next_fill,
                "the file decision must precede every source row"
            );
        }
    }
}

/// Join `(Base(semantic_rel), Select(syntax_tree, kind = "RareKind"))` must prove empty via
/// absent syntax kind without filling `semantic_rel`, and when kind is present but selective
/// syntax predicate yields 0 rows, must evaluate syntax first and never fill `semantic_rel`.
#[test]
fn join_short_circuits_on_syntax_without_filling_semantic_relation() {
    use ryo_symbols::Intern as _;
    use ryo_tree::TreeWrite as _;

    let sem_schema = shape(&[("id", CellKind::Node), ("val", CellKind::Symbol)]);
    let tree_schema = shape(&[
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
    ]);
    let tree_input = TreeInput {
        relation: 1.into(),
        catalog: ryo_relations::Relation::SyntaxTree,
        slot: 1.into(),
        form: TreeForm::Elements,
        columns: &[0.into(), 1.into(), 2.into()],
    };
    let join_call = crate::test_streams::join("id", "id", &[("id", "l", "id")]);

    // Case 1: Absent syntax kind stops in StopsService without filling semantic relation 0.
    let base_sem = OperatorCall::Base(0.into());
    let rare_syntax = select(equals("kind", "RareKind"));
    let mut work_absent = worker::restore_graph(
        &[
            (&base_sem, &[PlanInput::Relation(0.into())]),
            (&rare_syntax, &[PlanInput::Tree(tree_input)]),
            (
                &join_call,
                &[PlanInput::Node(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[sem_schema.clone(), tree_schema.clone()],
        vec![
            TestTable::from_rows(&sem_schema, &[&[0, 0]]),
            TestTable::from_rows(&tree_schema, &[]),
        ],
        Off,
    )
    .unwrap();
    work_absent.input.extent = crate::NativeExtent::Whole;
    let rare_id =
        crate::Resources::symbols(&mut work_absent.context).intern(b"RareKind".as_slice().into());
    work_absent.input.grammar_kinds = TestTable::vocabulary([u64::from(u32::from(rare_id)).into()]);
    work_absent.input.fail_next_fill = true;
    assert_eq!(stop(&mut work_absent), StopAnswer::Empty);
    assert!(
        work_absent.input.fail_next_fill,
        "StopsService must prove join empty via syntax kind without filling semantic relation 0"
    );
    assert!(matches!(
        worker::execute(&mut work_absent).unwrap(),
        NodeTable::Empty
    ));
    assert!(work_absent.input.fail_next_fill);

    // Case 2: Syntax kind present, selective text filter yields 0 rows -> join evaluates syntax
    // side first and short-circuits without filling semantic relation 0.
    let selective_syntax = select(PlanExpression::And(crate::ExpressionPair {
        left: Box::new(equals("kind", "PresentKind")),
        right: Box::new(equals("text", "missing_word")),
    }));
    let mut work_runtime = worker::restore_graph(
        &[
            (&base_sem, &[PlanInput::Relation(0.into())]),
            (&selective_syntax, &[PlanInput::Tree(tree_input)]),
            (
                &join_call,
                &[PlanInput::Node(0.into()), PlanInput::Node(1.into())],
            ),
        ],
        &[sem_schema.clone(), tree_schema.clone()],
        vec![
            TestTable::from_rows(&sem_schema, &[&[0, 0]]),
            TestTable::from_rows(&tree_schema, &[]),
        ],
        Off,
    )
    .unwrap();
    work_runtime.input.extent = crate::NativeExtent::Whole;
    let present_id = crate::Resources::symbols(&mut work_runtime.context)
        .intern(b"PresentKind".as_slice().into());
    work_runtime.input.grammar_kinds =
        TestTable::vocabulary([u64::from(u32::from(present_id)).into()]);
    work_runtime.context.bytes = b"other_word".to_vec();
    work_runtime.input.text_policy = vec![crate::TextCarriage::Carries];
    let mut write = ryo_tree::tree_write::service::writer(&mut work_runtime.input.tree, 1.into());
    write.enter_node(0.into(), 0.into(), 0.into());
    write.leave_node(10.into());
    let _tree = ryo_tree::tree_write::service::finished(&mut write);
    work_runtime.input.fail_next_fill = true;
    assert_eq!(stop(&mut work_runtime), StopAnswer::Proceed);
    assert!(work_runtime.input.fail_next_fill);
    assert!(matches!(
        worker::execute(&mut work_runtime).unwrap(),
        NodeTable::Empty
    ));
    assert!(
        work_runtime.input.fail_next_fill,
        "join must evaluate selective syntax side before unfilled semantic relation 0"
    );
}

#[test]
fn empty_stored_producer_does_not_poison_known_cache_after_reseed() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let empty_seed = TestTable::from_rows(&schema, &[]);
    let populated_seed = TestTable::from_rows(&schema, &[&[48]]);
    let base = OperatorCall::Base(0.into());
    let project = OperatorCall::Project(crate::ProjectArguments {
        from: 0.into(),
        columns: vec!["name".to_owned().into()],
    });
    let mut work = worker::restore_graph(
        &[
            (&base, &[PlanInput::Relation(0.into())]),
            (&project, &[PlanInput::Node(0.into())]),
        ],
        std::slice::from_ref(&schema),
        vec![empty_seed.clone()],
        Off,
    )
    .unwrap();

    // Install an empty table into producer node 0 (simulating an empty first worklist seed).
    crate::run::service::install(
        &mut work.worker,
        0.into(),
        NodeTable::Materialized(crate::run::types::TableHandle::Owned(empty_seed)),
        crate::StepScope::PerFile,
    );
    assert_eq!(
        stop(&mut work),
        StopAnswer::Empty,
        "consumer must report Empty while producer node 0 is stored empty"
    );

    // Overwrite producer node 0 with a non-empty table without clearing `known` manually.
    crate::run::service::install(
        &mut work.worker,
        0.into(),
        NodeTable::Materialized(crate::run::types::TableHandle::Owned(populated_seed)),
        crate::StepScope::PerFile,
    );
    assert_eq!(
        stop(&mut work),
        StopAnswer::Proceed,
        "consumer must not keep stale cached Empty derived from mutable stored() state"
    );

    // Clearing file memo drops frame entries and resets stop epoch without zeroing run counters.
    crate::run::service::clear_file_memo(&mut work.worker);
    assert!(matches!(
        crate::run::service::table(&work.worker, 0.into()),
        NodeTable::Absent
    ));
}

#[test]
fn unrelated_empty_fill_preserves_known_cache_while_dependent_fill_invalidates() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let empty_rel = TestTable::from_rows(&schema, &[]);
    let populated_rel = TestTable::from_rows(&schema, &[&[48]]);
    let base_a = OperatorCall::Base(0.into());
    let base_b = OperatorCall::Base(1.into());
    let mut work = worker::restore_graph(
        &[
            (&base_a, &[PlanInput::Relation(0.into())]),
            (&base_b, &[PlanInput::Relation(1.into())]),
        ],
        &[schema.clone(), schema],
        vec![empty_rel, populated_rel],
        Off,
    )
    .unwrap();
    // Both relations start unfilled, so both nodes cache `Proceed`.
    assert_eq!(
        StopsService::new(Off).stopped(
            &work.plan,
            0.into(),
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        StopAnswer::Proceed
    );
    assert_eq!(
        StopsService::new(Off).stopped(
            &work.plan,
            1.into(),
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        StopAnswer::Proceed
    );
    let epoch_before = work.worker.as_ref().known_epoch;
    // Execute node 0, which fills relation 0 with 0 rows.
    work.node = 0.into();
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    // Relation 0 filling empty must NOT wipe `known_epoch` for unrelated node 1.
    assert_eq!(
        work.worker.as_ref().known_epoch,
        epoch_before,
        "0-row relation fill must not wipe global known_epoch"
    );
    assert_ne!(
        work.worker.as_ref().empty_fills_mask.0 & 1_u64,
        0,
        "0-row fill must mark relation 0 bit in empty_fills_mask"
    );
    // Node 1 still hits its cached `Proceed`; a dependent consumer of relation 0 transitions to Empty.
    assert_eq!(
        StopsService::new(Off).stopped(
            &work.plan,
            1.into(),
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        StopAnswer::Proceed
    );
    // Re-checking node 0 after clearing its stored slot still sees relation 0's empty fill bit.
    crate::run::service::clear_temporary_subgraph(&mut work.worker, &[0.into()]);
    assert_eq!(
        StopsService::new(Off).stopped(
            &work.plan,
            0.into(),
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        StopAnswer::Empty
    );
}
