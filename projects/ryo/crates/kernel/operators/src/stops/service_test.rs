//! Compare file-decided stops with the actual prepared worker execution.
use super::interface::StopsServicePort;
use super::service::StopsService;
use crate::compare::concepts::expression_binding::interface::ExpressionBindingServicePort;
use crate::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use crate::compare::concepts::glob_matching::interface::GlobMatchingServicePort as _;
use crate::compare::concepts::glob_pattern::types::GlobText;
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort as _;
use crate::compare::types::Comparator;
use crate::compare::types::ExpressionColumn;
use crate::compare::types::ExpressionPair;
use crate::compare::types::PlanConstant;
use crate::compare::types::PlanExpression;
use crate::compare::types::RowComparison;
use crate::compare::types::SourceAlias;
use crate::compare::types::{Function, FunctionItems, PredicateOutcome};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operands::types::CountMark;
use crate::operands::types::ProbeMark;
use crate::operands::types::RowCondition;
use crate::operands::types::SelectSource;
use crate::operands::types::SelectedColumns;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::ProjectArguments;
use crate::operator_catalog::types::SelectArguments;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prepare::concepts::stop_meta::service::has_stop_flag;
use crate::prepare::constants::{STOP_FLAG_FILE, STOP_FLAG_KIND};
use crate::prepare::types::PlanInput;
use crate::prepare::types::StepScope;
use crate::prepare::types::TreeInput;
use crate::prepare::types::{StopDeps, StopFlags, TreeForm};
use crate::run::concepts::evaluate::interface::EvaluateServicePort as _;
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::run::interface::RunServicePort;
use crate::run::types::NativeExtent;
use crate::run::types::NodeTable;
use crate::run::types::Publication;
use crate::run::types::TableHandle;
use crate::stops::concepts::decision::interface::DecisionServicePort as _;
use crate::stops::concepts::sets::interface::SetsServicePort as _;
use crate::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use crate::stops::types::StopAnswer;
use crate::test_tables::Store;
use crate::test_tables::TestTable;
use crate::test_worker as worker;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use std::ops::Index;

fn equals(column: &str, text: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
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
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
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

fn stop(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> StopAnswer {
    work.worker
        .stopped(&work.plan, work.node, &mut work.input, &mut work.context)
}

#[test]
fn stops_no_rows_leaf_only_after_relation_is_already_filled() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let table = TestTable::from_rows(&schema, &[]);
    let base = OperatorCall::Base(0.into());
    let mut work = worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
        "unfilled base relation must not be eagerly filled by DecisionServicePort::stopped"
    );
    assert!(
        work.input.fail_next_fill,
        "StopsService must never invoke PlanInputsServicePort::fill on an unfilled relation"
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
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    work.worker.ended();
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
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    for (path, expected) in [
        ("other/file.py", StopAnswer::Empty),
        ("django/input.py", StopAnswer::Proceed),
    ] {
        let mut work = worker::restore(
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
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
        comparator: Comparator::NotEqual,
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
            vec![crate::operands::types::SelectItem {
                name: "id".to_owned().into(),
                value: PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Written("l".to_owned().into()),
                    column: "id".to_owned().into(),
                }),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(neq_files.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let mut work = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    let schema = shape(&[("kind", CellKind::Symbol)]);
    let source = TestTable::from_rows(&schema, &[&[0]]);
    let tree = TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[1.into()],
    };
    let mut work = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&select(equals("kind", "Class")), &[PlanInput::Tree(tree)])],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
    work.input.extent = NativeExtent::Whole;
    let id = FileResourcesServicePort::intern_word(&mut work.context, b"Class".as_slice().into());
    work.input.grammar_kinds = TestTable::vocabulary([u64::from(u32::from(id)).into()]);
    assert_eq!(stop(&mut work), StopAnswer::Empty);
    let write = work.input.tree.writer(1.into());
    write.enter_node(0.into(), 0.into(), 0.into());
    write.leave_node(1.into());
    let _tree = write.finished();
    work.worker.ended();
    assert_eq!(stop(&mut work), StopAnswer::Proceed);
}

#[test]
fn stops_leaf_order() {
    let schema = shape(&[("name", CellKind::Symbol), ("file", CellKind::File)]);
    let test = PlanExpression::And(ExpressionPair {
        left: Box::new(equals("name", "field")),
        right: Box::new(equals("file", "elsewhere.py")),
    });
    let source = TestTable::from_rows(&schema, &[&[7, 0]]);
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let mut work = worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &select(test),
        [catalog],
        &[schema],
        vec![source],
        Off,
    )
    .unwrap();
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
            crate::builder::empty_tree(),
            ryo_symbols::factory::new(Off),
            &select(PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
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
    let sem_schema = shape(&[("id", CellKind::Node), ("val", CellKind::Symbol)]);
    let tree_schema = shape(&[
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("text", CellKind::Symbol),
    ]);
    let tree_input = TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxTree,
        slot: 1.into(),
        form: TreeForm::Elements,
        columns: &[0.into(), 1.into(), 2.into()],
    };
    let join_call = crate::test_streams::join("id", "id", &[("id", "l", "id")]);

    // Case 1: Absent syntax kind stops in StopsService without filling semantic relation 0.
    let base_sem = OperatorCall::Base(0.into());
    let rare_syntax = select(equals("kind", "RareKind"));
    let mut work_absent = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    work_absent.input.extent = NativeExtent::Whole;
    let rare_id = FileResourcesServicePort::intern_word(
        &mut work_absent.context,
        b"RareKind".as_slice().into(),
    );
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
    let selective_syntax = select(PlanExpression::And(ExpressionPair {
        left: Box::new(equals("kind", "PresentKind")),
        right: Box::new(equals("text", "missing_word")),
    }));
    let mut work_runtime = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    work_runtime.input.extent = NativeExtent::Whole;
    let present_id = FileResourcesServicePort::intern_word(
        &mut work_runtime.context,
        b"PresentKind".as_slice().into(),
    );
    work_runtime.input.grammar_kinds =
        TestTable::vocabulary([u64::from(u32::from(present_id)).into()]);
    work_runtime.context.bytes = b"other_word".to_vec();
    work_runtime.input.text_policy = vec![crate::run::types::TextCarriage::Carries];
    let write = work_runtime.input.tree.writer(1.into());
    write.enter_node(0.into(), 0.into(), 0.into());
    write.leave_node(10.into());
    let _tree = write.finished();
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
    let project = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["name".to_owned().into()],
    });
    let mut work = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
    crate::run::concepts::evaluate::factory::new(Off).install(
        work.worker.frame_mut(),
        0.into(),
        Publication(NodeTable::Materialized(TableHandle::Owned(empty_seed))),
        StepScope::PerFile,
    );
    assert_eq!(
        stop(&mut work),
        StopAnswer::Empty,
        "consumer must report Empty while producer node 0 is stored empty"
    );

    // Overwrite producer node 0 with a non-empty table without clearing `known` manually.
    crate::run::concepts::evaluate::factory::new(Off).install(
        work.worker.frame_mut(),
        0.into(),
        Publication(NodeTable::Materialized(TableHandle::Owned(populated_seed))),
        StepScope::PerFile,
    );
    assert_eq!(
        stop(&mut work),
        StopAnswer::Proceed,
        "consumer must not keep stale cached Empty derived from mutable stored() state"
    );

    // Clearing file memo drops frame entries and resets stop epoch without zeroing run counters.
    work.worker.clear_file_memo();
    assert!(matches!(work.worker.table(0.into()), NodeTable::Absent));
}

#[test]
fn unrelated_empty_fill_preserves_known_cache_while_dependent_fill_invalidates() {
    let schema = shape(&[("name", CellKind::Symbol)]);
    let empty_rel = TestTable::from_rows(&schema, &[]);
    let populated_rel = TestTable::from_rows(&schema, &[&[48]]);
    let base_a = OperatorCall::Base(0.into());
    let base_b = OperatorCall::Base(1.into());
    let mut work = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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
        work.worker
            .stopped(&work.plan, 0.into(), &mut work.input, &mut work.context,),
        StopAnswer::Proceed
    );
    assert_eq!(
        work.worker
            .stopped(&work.plan, 1.into(), &mut work.input, &mut work.context,),
        StopAnswer::Proceed
    );
    let epoch_before = work.worker.frame().scratch.known_epoch;
    // Execute node 0, which fills relation 0 with 0 rows.
    work.node = 0.into();
    assert!(matches!(
        worker::execute(&mut work).unwrap(),
        NodeTable::Empty
    ));
    // Relation 0 filling empty must NOT wipe `known_epoch` for unrelated node 1.
    assert_eq!(
        work.worker.frame().scratch.known_epoch,
        epoch_before,
        "0-row relation fill must not wipe global known_epoch"
    );
    assert_ne!(
        work.worker.frame().scratch.empty_fills_mask.0 & 1_u64,
        0,
        "0-row fill must mark relation 0 bit in empty_fills_mask"
    );
    // Node 1 still hits its cached `Proceed`; a dependent consumer of relation 0 transitions to Empty.
    assert_eq!(
        work.worker
            .stopped(&work.plan, 1.into(), &mut work.input, &mut work.context,),
        StopAnswer::Proceed
    );
    // Re-checking node 0 after clearing its stored slot still sees relation 0's empty fill bit.
    let frame = work.worker.frame_mut();
    frame
        .store
        .clear_temporary_subgraph(&mut frame.scratch, &[0.into()]);
    assert_eq!(
        work.worker
            .stopped(&work.plan, 0.into(), &mut work.input, &mut work.context,),
        StopAnswer::Empty
    );
}

#[test]
fn stop_flags_respect_file_domain_general_vs_single_file_clean() {
    let file_schema = shape(&[
        ("id", CellKind::Node),
        ("kind", CellKind::Symbol),
        ("parent", CellKind::Node),
        ("file", CellKind::File),
    ]);
    let tree_input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let file_eq = PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: "file".to_owned().into(),
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            "other.py".to_owned().into(),
        ))),
    });
    let call = select(file_eq);

    // Tree input is SingleFileClean -> STOP_FLAG_FILE must be set and stop on mismatched open file.
    let mut clean_work = worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [tree_input],
        std::slice::from_ref(&file_schema),
        vec![],
        Off,
    )
    .unwrap();
    let clean_bound = Index::index(clean_work.plan.as_ref(), clean_work.node);
    assert_eq!(
        has_stop_flag(clean_bound.stop_flags, STOP_FLAG_FILE),
        Presence::Present,
        "SingleFileClean tree select with file equality must set STOP_FLAG_FILE"
    );
    assert_eq!(
        has_stop_flag(clean_bound.stop_flags, STOP_FLAG_KIND),
        Presence::Absent,
        "select without kind predicate must not set STOP_FLAG_KIND"
    );
    assert_eq!(
        stop(&mut clean_work),
        StopAnswer::Empty,
        "SingleFileClean file equality against mismatched open file must stop empty"
    );

    // Unqualified Relation input is FileDomain::General -> STOP_FLAG_FILE must NOT be set,
    // and rows carrying foreign file words must not be rejected before reading rows.
    let foreign_word = FileResourcesServicePort::intern_word(
        &mut clean_work.context,
        TextBytes::from(b"other.py".as_slice()),
    );
    let general_table = TestTable::from_rows(
        &file_schema,
        &[&[0, 0, 0, u64::from(u32::from(foreign_word))]],
    );
    let mut general_work = worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &call,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&file_schema),
        vec![general_table],
        Off,
    )
    .unwrap();
    let general_bound = Index::index(general_work.plan.as_ref(), general_work.node);
    assert_eq!(
        has_stop_flag(general_bound.stop_flags, STOP_FLAG_FILE),
        Presence::Absent,
        "FileDomain::General relation select must NOT set STOP_FLAG_FILE for file column test"
    );
    assert_eq!(
        stop(&mut general_work),
        StopAnswer::Proceed,
        "FileDomain::General relation select must proceed so foreign file rows are preserved"
    );
}

#[test]
fn stop_fast_paths_handle_multi_word_kind_and_field_sets() {
    let elements_schema = shape(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let tree_input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &[],
    });
    let in_kinds = PlanExpression::In(ExpressionPair {
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            alias: SourceAlias::Unwritten,
            column: "kind".to_owned().into(),
        })),
        right: Box::new(PlanExpression::List(vec![
            PlanExpression::Literal(PlanConstant::Text("call".to_owned().into())),
            PlanExpression::Literal(PlanConstant::Text("import".to_owned().into())),
            PlanExpression::Literal(PlanConstant::Text("class".to_owned().into())),
        ])),
    });
    let scan = select(in_kinds);
    let downstream = select(equals("kind", "call"));
    let mut work = worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[
            (&scan, &[tree_input]),
            (&downstream, &[PlanInput::Node(0.into())]),
        ],
        std::slice::from_ref(&elements_schema),
        vec![],
        Off,
    )
    .unwrap();
    let scan_bound = Index::index(work.plan.as_ref(), 0.into());
    assert_eq!(
        has_stop_flag(scan_bound.stop_flags, STOP_FLAG_KIND),
        Presence::Present,
        "tree kind MemberSet select must set STOP_FLAG_KIND"
    );
    let down_bound = Index::index(work.plan.as_ref(), 1.into());
    assert_eq!(
        down_bound.stop_flags,
        StopFlags(0_u8),
        "downstream node-to-node select over non-Base node must have zero static leaf flags"
    );
    assert!(
        matches!(down_bound.stop_deps, StopDeps::One(id) if id == 0.into()),
        "downstream select must record StopDeps::One(0)"
    );
    // Set Whole native extent and grammar_kinds vocabulary (only "other" present, none of call/import/class).
    work.input.extent = NativeExtent::Whole;
    let call_id =
        FileResourcesServicePort::intern_word(&mut work.context, b"call".as_slice().into());
    let other_id =
        FileResourcesServicePort::intern_word(&mut work.context, b"other".as_slice().into());
    work.input.grammar_kinds = TestTable::vocabulary([
        u64::from(u32::from(other_id)).into(),
        u64::from(u32::from(call_id)).into(),
    ]);
    let write_absent = work.input.tree.writer(1.into());
    write_absent.enter_node(0.into(), 0.into(), 0.into());
    write_absent.leave_node(1.into());
    let _tree = write_absent.finished();

    work.node = 1.into();
    assert_eq!(
        stop(&mut work),
        StopAnswer::Empty,
        "absent multi-word kind set must stop node 0 and propagate via StopDeps to node 1"
    );

    // Once kind code 1 ("call") is present in the tree, node 0 and downstream node 1 must proceed.
    let write_present = work.input.tree.writer(1.into());
    write_present.enter_node(1.into(), 0.into(), 0.into());
    write_present.leave_node(1.into());
    let _tree2 = write_present.finished();
    work.worker.ended();
    assert_eq!(
        stop(&mut work),
        StopAnswer::Proceed,
        "present kind in multi-word MemberSet must allow node 0 and downstream node 1 to proceed"
    );
}

#[test]
fn selected_policy_binds_globs_and_records_file_stops() {
    let tree = crate::builder::empty_tree();
    let kit = Recorder::default();
    let service = StopsService::new(
        FunctionItems,
        crate::builder::prefix(kit.clone(), &tree),
        crate::builder::globs(&kit),
        kit,
    );
    check(&service);
}

fn check(
    service: &(
         impl StopsServicePort<Store>
         + SetsBindingServicePort<Store>
         + ExpressionBindingServicePort
         + GlobCompilerServicePort
         + ScalarBindingsServicePort<Selection = FunctionItems>
         + ObservationServicePort<Kit = Recorder>
     ),
) {
    let mut work = worker::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &select(equals("file", "other.py")),
        [PlanInput::Catalog {
            input: 0.into(),
            relation: Relation::SyntaxTree,
            slot: 0.into(),
        }],
        &[shape(&[("file", CellKind::File)])],
        vec![],
        Off,
    )
    .unwrap();
    assert_eq!(service.prefix().has_matchers(&work.plan), Presence::Absent);
    assert_eq!(
        service.selected_functions().select(Function::GlobAny),
        Function::GlobAny
    );
    let matching = b"django/input.py".as_slice().into();
    let other = b"other.py".as_slice().into();
    let glob = service
        .glob_compiler()
        .compile_globs([GlobText("django/*")]);
    assert_eq!(glob.holds(matching), PredicateOutcome::Holds);
    assert_eq!(glob.holds(other), PredicateOutcome::Fails);
    let bound = service
        .bind_expression(Function::GlobAny, b"django/*".as_slice().into())
        .expect("bound glob");
    assert_eq!(
        service.evaluate_bound(&bound, matching),
        PredicateOutcome::Holds
    );
    assert_eq!(
        service.evaluate_bound(&bound, other),
        PredicateOutcome::Fails
    );
    assert!(matches!(
        service.bind_expression(Function::Concat, other),
        Err(OperatorFault::WrongTest)
    ));
    work.input.fail_next_fill = true;
    let node = Index::index(work.plan.as_ref(), work.node);
    assert_eq!(
        service
            .sets(work.worker.frame(), &work.input)
            .excludes_facts(&work.plan, node, None, None),
        StopAnswer::Proceed
    );
    let mut probe = service.for_file(work.worker.frame_mut(), &work.input, &mut work.context);
    assert_eq!(probe.stopped(&work.plan, work.node), StopAnswer::Empty);
    drop(probe);
    work.input.closed = true;
    assert_eq!(
        service
            .for_file(work.worker.frame_mut(), &work.input, &mut work.context)
            .stopped(&work.plan, work.node),
        StopAnswer::Proceed
    );
    assert!(work.input.fail_next_fill);
    let snapshot = service
        .operation_observer()
        .snapshot()
        .expect("stops close");
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.stop"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Empty"], 1);
    assert_eq!(point.outcomes["Proceed"], 1);
}
