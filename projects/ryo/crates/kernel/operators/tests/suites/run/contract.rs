//! Independent call, measurement and output expectations at the public service boundary.
use crate::operator_catalog::{self, ReplacementOperators};
use crate::projection::{OPEN, ProjectionKit, SELECT};
use crate::run_factory;
use crate::run_factory::Work;
use crate::tables::{Store, TestTable};
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ops::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use ops::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use ops::compare::concepts::glob_matching::interface::GlobMatchingServicePort;
use ops::compare::concepts::scalar_vm::interface::{
    RegisterMachineServicePort, ScalarVmServicePort,
};
use ops::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use ops::compare::schema::FileDecision;
use ops::compare::schema::ScalarCell;
use ops::compare::types::AnswerBank;
use ops::compare::types::SourceColumns;
use ops::compare::types::{BoundComparison, PlanNumber, PredicateOutcome, Scalar};
use ops::kernels::concepts::flat_eval::schema::{Instruction, Op, Register, ScalarProgram};
use ops::match_binding::interface::MatchBindingServicePort as _;
use ops::operands::types::{FileDomain, SelectItem};
use ops::scalar_bindings::interface::ScalarBindingsServicePort;
use ops::scalar_match::interface::ScalarMatchServicePort;
use ops::{
    compare::interface::CompareServicePort as _, compare::types::Function,
    operator_catalog::interface::OperatorCatalogServicePort as _,
    prepare::interface::PrepareServicePort as _,
};
use ryo_operators as ops;
use ryo_operators::file_resources::types::CapturePath;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort as _;
use ryo_operators::kernels::types::SelectionPolicies;
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::scalar_selection;
use ryo_operators::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::FunctionCall,
    compare::types::PlanConstant, compare::types::PlanExpression, compare::types::RowComparison,
    compare::types::SourceAlias, operands::types::CountMark, operands::types::EdgeKeys,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectSource,
    operands::types::SelectedColumns, operands::types::StepInputs,
    operator_catalog::errors::OperatorFault, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::EdgeArguments, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, operator_catalog::types::RenderSyntaxArguments,
    operator_catalog::types::RowsArguments, operator_catalog::types::SelectArguments,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, run::types::NodeTable,
    scalar_selection::interface::ScalarSelectionServicePort,
};
use ryo_replay::{Capture, OperationId, RecordingKit};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table::types::{CellWord, RowNumber};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn select(probe: ProbeMark) -> OperatorCall {
    let column = |name: &str| {
        PlanExpression::Column(ExpressionColumn {
            column: name.to_owned().into(),
            alias: SourceAlias::Unwritten,
        })
    };
    OperatorCall::Select(SelectArguments {
        sources: [0, 1]
            .map(|step| SelectSource {
                alias: SourceAlias::Unwritten,
                step: step.into(),
            })
            .to_vec(),
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(column("root")),
                right: Box::new(column("parent")),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe,
    })
}
fn observe(kit: &impl Instruments) {
    let roots = operator_catalog::node_columns(&["root"]);
    let edges = operator_catalog::node_columns(&["parent", "child"]);
    let inputs = [roots.clone(), edges.clone()];
    let tables = || {
        vec![
            TestTable::from_rows(&roots, &[&[11]]),
            TestTable::from_rows(&edges, &[&[11, 17], &[17, 19]]),
        ]
    };
    let graph = OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: "parent".to_owned().into(),
        destination: "child".to_owned().into(),
        keys: EdgeKeys::Unwritten,
    });
    let relation = PlanInput::Relation;
    let mut seed = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&graph, &[relation(1.into())]),
            (
                &select(ProbeMark::Unmarked),
                &[relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &inputs,
        tables(),
        kit.clone(),
    )
    .unwrap();
    let NodeTable::Materialized(seed) = run_factory::execute(&mut seed).unwrap() else {
        panic!("missing reachable rows")
    };
    assert!(
        seed.names().eq(["root", "parent", "child"]),
        "join retains root and ordered edge fields"
    );
    assert_eq!(
        seed.rows_as_words(),
        [vec![11, 11, 17], vec![11, 11, 19]],
        "the seed reaches both descendants"
    );
    let probed = select(ProbeMark::Probed(1.into()));
    let catalog = ops::operator_catalog::factory::new(
        operator_bindings::factory::new(kit.clone()),
        kit.clone(),
    );
    assert_eq!(
        catalog.shape(&probed, &[&roots, &edges]).unwrap(),
        operator_catalog::node_columns(&["root", "parent", "child"]),
        "catalog shape of the probed select"
    );
    let mut probed = run_factory::restore(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &probed,
        [relation(0.into()), relation(1.into())],
        &inputs,
        tables(),
        kit.clone(),
    )
    .unwrap();
    let NodeTable::Materialized(result) = run_factory::execute(&mut probed).unwrap() else {
        panic!("missing probed rows")
    };
    assert_eq!(
        result.rows_as_words(),
        [vec![11, 11, 17]],
        "the probe emits only its direct match"
    );
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["root".to_owned().into()],
        right_on: vec!["parent".to_owned().into()],
    });
    let mut anti = run_factory::restore(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &anti,
        [relation(0.into()), relation(1.into())],
        &inputs,
        tables(),
        kit.clone(),
    )
    .unwrap();
    assert!(
        matches!(run_factory::execute(&mut anti).unwrap(), NodeTable::Empty),
        "the matching root is excluded"
    );
    observe_render(kit, tables());
    observe_compare(kit);
}

/// An unsupported render context yields an empty result through the actual worker.
fn observe_render(kit: &impl Instruments, tables: Vec<TestTable>) {
    let inputs = tables
        .iter()
        .map(|table| table.shape().clone())
        .collect::<Vec<_>>();
    let render = OperatorCall::RenderSyntax(RenderSyntaxArguments {
        from: 0.into(),
        node: "root".to_owned().into(),
        context: "source".to_owned().into(),
        output: "text".to_owned().into(),
    });
    let mut render = run_factory::restore(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &render,
        [PlanInput::Relation(0.into())],
        &inputs,
        tables,
        kit.clone(),
    )
    .unwrap();
    assert!(
        matches!(run_factory::execute(&mut render).unwrap(), NodeTable::Empty),
        "the renderer declined the unsupported node"
    );
}

/// Compare uses the same observer as the file worker.
fn observe_compare(kit: &impl Instruments) {
    let compare = ryo_operators::compare::factory::new(
        ryo_operators::compare::concepts::evaluation_binding::factory::new(
            ryo_operators::compare::concepts::scalar_vm::factory::new(
                kit.clone(),
                scalar_selection::factory::new(kit.clone()),
            ),
            run_factory::globs(kit),
            kit.clone(),
        ),
        kit.clone(),
    );
    let starts = compare
        .bind(Function::StartsWith, b"d".as_slice().into())
        .unwrap();
    assert_eq!(
        compare.holds(&starts, b"django".as_slice().into()),
        PredicateOutcome::Holds,
        "the bound prefix matches the input"
    );
}

#[test]
fn operators_enters_every_point() {
    crate::recorder::operations_observed();
    crate::recorder::bindings_observed();
    crate::recorder::empty_observed();
    observe(&Off);
    let recorded = Recorder::default();
    observe(&recorded);
    let snapshot = recorded.snapshot().expect("all spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for (name, calls) in [
        ("operators.prepare", 4),
        ("operators.prepare.closure", 1),
        ("operators.prepare.select", 2),
        ("operators.compare.bind.starts_with", 1),
        ("operators.catalog.shape", 1),
        ("operators.run", 4),
        ("operators.stop", 4),
        ("operators.fill", 7),
        ("operators.kernel.select", 2),
        ("operators.kernel.antijoin", 1),
        ("operators.kernel.render-syntax", 1),
        ("operators.kernel.antijoin.probe", 1),
        ("operators.kernel.select.band", 1),
        ("operators.kernel.closure.adjacency", 1),
        ("operators.render", 1),
    ] {
        assert_eq!(
            points.get(name).map(|point| point.calls),
            Some(calls),
            "{name}"
        );
    }
    assert_eq!(points["operators.prepare"].counts["rows_in"], 5);
    assert_eq!(points["operators.prepare"].counts["rows_out"], 5);
    assert_eq!(points["operators.run"].counts["rows_out"], 3);
    assert_eq!(points["operators.stop"].outcomes["Proceed"], 4);
}

#[test]
fn run_enters_its_points() {
    let recorded = Recorder::default();
    let roots = operator_catalog::node_columns(&["root"]);
    let edges = operator_catalog::node_columns(&["parent", "child"]);
    let inputs = [roots.clone(), edges.clone()];
    let tables = vec![
        TestTable::from_rows(&roots, &[&[11]]),
        TestTable::from_rows(&edges, &[&[11, 17], &[17, 19]]),
    ];
    let graph = OperatorCall::Closure(EdgeArguments {
        edges: 0.into(),
        source: "parent".to_owned().into(),
        destination: "child".to_owned().into(),
        keys: EdgeKeys::Unwritten,
    });
    let relation = PlanInput::Relation;
    let mut work = run_factory::restore_graph(
        run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (&graph, &[relation(1.into())]),
            (
                &select(ProbeMark::Unmarked),
                &[relation(0.into()), PlanInput::Node(0.into())],
            ),
        ],
        &inputs,
        tables,
        recorded.clone(),
    )
    .unwrap();
    let NodeTable::Materialized(result) = run_factory::execute(&mut work).unwrap() else {
        panic!("missing reachable rows")
    };
    assert_eq!(result.rows_as_words(), [vec![11, 11, 17], vec![11, 11, 19]]);
    let snapshot = recorded.snapshot().expect("all spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.worker.run"].calls, 1);
    assert_eq!(points["operators.run"].calls, 1);
    assert_eq!(points["operators.stop"].calls, 1);
    assert_eq!(points["operators.kernel.select"].calls, 1);
    assert_eq!(points["operators.kernel.closure.adjacency"].calls, 1);
    assert_eq!(points["operators.run"].counts["rows_out"], 2);
    assert_eq!(points["operators.kernel.select"].counts["rows_out"], 2);
}

/// Interning during capture may outlive the reader that originally supplied this exact path.
#[test]
fn capture_handle_keeps_the_original_path_bytes_until_the_last_owner_drops() {
    let native = Arc::<Path>::from(Path::new("workspace/query.ryoql"));
    let lease = Arc::downgrade(&native);
    let address = native.as_os_str().as_encoded_bytes().as_ptr();
    let handle = CapturePath::from(native);
    let bytes: &[u8] = TextBytes::from(&handle).into();
    assert_eq!(bytes, b"workspace/query.ryoql");
    assert_eq!(bytes.as_ptr(), address);
    assert_eq!(lease.strong_count(), 1);
    let retained = handle.clone();
    drop(handle);
    assert_eq!(lease.strong_count(), 1);
    drop(retained);
    assert_eq!(lease.strong_count(), 0);
}

#[test]
fn scalar_projection_rejects_duplicate_caller_or_extra_writer() {
    const CAMEL: &str = "ryo_operators::compare::collections::functions::camel::item::write";
    let capture = Capture::load(&Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/compare/camel"),
    ))
    .unwrap();
    let caller = ProjectionKit::new(&RecordingKit::default());
    assert!(caller.verify_caller().is_err());
    caller.begin_run();
    caller.measure(SELECT.into(), || {
        caller.measure(OPEN.into(), || ());
        caller.measure(CAMEL.into(), || ());
    });
    caller.verify_caller().unwrap();
    caller.measure(SELECT.into(), || ());
    assert!(caller.verify_caller().is_err());
    for extra in [CAMEL, "unexpected.sibling"] {
        let recorder = RecordingKit::default();
        let kit = ProjectionKit::new(&recorder);
        kit.begin_run();
        kit.measure(SELECT.into(), || {
            kit.measure(OPEN.into(), || ());
            kit.measure(CAMEL.into(), || ());
            kit.measure(extra.into(), || ());
        });
        assert!(kit.verify_caller().is_err());
        let error = recorder
            .verify_points(&capture, OperationId::new("scalar.camel.write"))
            .unwrap_err();
        assert!(error.to_string().contains("observed 2"), "{error}");
    }
}

#[test]
fn scalar_writer_requires_one_completed_cursor_open_before_its_call() {
    const CAMEL: &str = "ryo_operators::compare::collections::functions::camel::item::write";
    for events in [
        &[CAMEL][..],
        &[CAMEL, OPEN],
        &[OPEN, OPEN, CAMEL],
        &[OPEN, "unexpected.sibling"],
        &[OPEN],
    ] {
        let kit = ProjectionKit::new(&RecordingKit::default());
        kit.begin_run();
        kit.measure(SELECT.into(), || {
            for &point in events {
                kit.measure(point.into(), || ());
            }
        });
        assert!(kit.verify_caller().is_err(), "{events:?}");
    }
}

#[test]
fn scalar_writer_must_run_inside_its_select_on_the_same_thread() {
    const CAMEL: &str = "ryo_operators::compare::collections::functions::camel::item::write";
    let kit = ProjectionKit::new(&RecordingKit::default());
    kit.measure(SELECT.into(), || {
        kit.measure(OPEN.into(), || ());
        kit.measure(CAMEL.into(), || ());
    });
    kit.begin_run();
    assert!(
        kit.verify_caller().is_err(),
        "preparation cannot supply the call"
    );
    kit.measure(SELECT.into(), || ());
    kit.measure(CAMEL.into(), || ());
    assert!(
        kit.verify_caller().is_err(),
        "a sibling writer is not a nested writer"
    );
    kit.begin_run();
    kit.measure(SELECT.into(), || {
        std::thread::scope(|scope| {
            scope
                .spawn(|| kit.measure(OPEN.into(), || ()))
                .join()
                .unwrap();
        });
        kit.measure(CAMEL.into(), || ());
    });
    assert!(
        kit.verify_caller().is_err(),
        "the selecting thread must open its own cursor"
    );
    kit.begin_run();
    kit.measure(SELECT.into(), || {
        kit.measure(OPEN.into(), || ());
        std::thread::scope(|scope| {
            scope
                .spawn(|| kit.measure(CAMEL.into(), || ()))
                .join()
                .unwrap();
        });
    });
    assert!(
        kit.verify_caller().is_err(),
        "another thread cannot satisfy the select"
    );
    kit.begin_run();
    kit.measure(SELECT.into(), || {
        kit.measure(OPEN.into(), || ());
        kit.measure(CAMEL.into(), || ());
    });
    kit.verify_caller().unwrap();
}

#[test]
fn kernel_rejects_a_selected_recipe_for_another_operator() {
    let mut work = crate::operations::workload(OperatorName::Rows, 1, Off).unwrap();
    let prepare = |substitute| {
        let catalog = ops::operator_catalog::factory::new(
            ReplacementOperators(Some(substitute), operator_bindings::factory::new(Off)),
            Off,
        );
        let compare = ryo_operators::compare::factory::new(
            run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
            Off,
        );
        let kernel_words = crate::kernel_fixture::symbols(Off);
        ryo_operators::kernels::factory::new::<Store, _, _, _>(
            Off,
            ryo_operators::kernels::concepts::recipe_binding::factory::new(
                &catalog,
                compare,
                ryo_operators::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
                Off,
                SelectionPolicies {
                    planner: ops::operator_catalog::concepts::select_execution::factory::new(Off),
                    access: ops::kernels::concepts::selection_access::factory::new(Off),
                },
                ops::kernels::concepts::select_uniqueness::factory::new(Off),
            ),
            run_factory::execution(Off, kernel_words),
        )
    };
    let valid = prepare(OperatorCall::Rows(
        RowsArguments {
            columns: vec![],
            rows: vec![],
        }
        .into(),
    ));
    let _bound = valid
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .expect("a selected implementation can delegate a rows recipe");
    let invalid = prepare(OperatorCall::Base(0_u32.into()));
    assert!(matches!(
        invalid.prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::WrongBinding)
    ));
}

#[test]
fn selected_collection_drives_catalog_graph_and_kernel_binding() {
    let call = OperatorCall::Rows(
        RowsArguments {
            columns: vec![],
            rows: vec![],
        }
        .into(),
    );
    let catalog = ops::operator_catalog::factory::new(
        ReplacementOperators(None, operator_bindings::factory::new(Off)),
        Off,
    );
    assert_eq!(catalog.inputs(&call), StepInputs(vec![7.into()]));
    assert_eq!(
        catalog.shape(&call, &[]),
        Ok(operator_catalog::node_columns(&["replacement"]))
    );

    let mut work = crate::operations::workload(OperatorName::Rows, 1, Off).unwrap();
    let primary = run_factory::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = primary.selected_functions().clone();
    let compare =
        ryo_operators::compare::factory::new(run_factory::evaluation(functions, &Off), Off);
    let kernel_words = crate::kernel_fixture::symbols(Off);
    let kernels = ryo_operators::kernels::factory::new(
        Off,
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &catalog,
            compare,
            ryo_operators::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
            Off,
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(Off),
                access: ops::kernels::concepts::selection_access::factory::new(Off),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        run_factory::execution(Off, kernel_words),
    );
    let swapped = ryo_operators::kernel_prepare::factory::new::<Store, _, _>(
        primary,
        OperatorName::Rows,
        kernels.clone(),
        Off,
    );
    let prepare = run_factory::planner(
        swapped,
        crate::kernel_fixture::symbols(Off),
        run_factory::relation_catalog(Off),
        run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    );
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let node = builder.node(
        &mut logical,
        LogicalNode {
            call: &call,
            inputs: PlanInputList(&[]),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), node, 0.into());
    let plan = prepare
        .prepare(&logical, &[], &mut work.context.dictionary)
        .unwrap();
    assert_eq!(
        PreparedNode::from((&plan, node)).shape,
        &operator_catalog::node_columns(&["replacement"])
    );

    assert!(matches!(
        kernels.prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::NotRun)
    ));
}

#[derive(Clone)]
struct SuffixInsteadOfPrefix<F> {
    functions: F,
    selections: Arc<AtomicUsize>,
}

fn replacement<F>(functions: F) -> SuffixInsteadOfPrefix<F> {
    SuffixInsteadOfPrefix {
        functions,
        selections: Arc::default(),
    }
}

impl<F: ScalarSelectionServicePort> ScalarSelectionServicePort for SuffixInsteadOfPrefix<F> {
    fn select(&self, function: Function) -> Function {
        let _previous = self.selections.fetch_add(1, Ordering::Relaxed);
        self.functions.select(if function == Function::StartsWith {
            Function::EndsWith
        } else if function == Function::EndsWith {
            Function::StartsWith
        } else if function == Function::Lower {
            Function::Pascal
        } else {
            function
        })
    }
}

#[test]
fn selected_scalar_implementation_changes_the_predicate_result() {
    let recorder = Recorder::default();
    let compare = ryo_operators::compare::factory::new(
        run_factory::evaluation(
            replacement(scalar_selection::factory::new(recorder.clone())),
            &recorder,
        ),
        recorder.clone(),
    );
    let predicate = compare
        .bind(Function::StartsWith, b"z".as_slice().into())
        .unwrap();
    let evaluate = |word: &[u8]| compare.holds(&predicate, word.into());
    assert_eq!(evaluate(b"az"), PredicateOutcome::Holds);
    assert_eq!(evaluate(b"za"), PredicateOutcome::Fails);
    let snapshot = recorder.snapshot().expect("balanced binder spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.compare.bind.ends_with"].calls, 1);
    assert!(!points.contains_key("operators.compare.bind.starts_with"));
}

/// Apply a stateless substitution before the standard scalar dispatch.
#[derive(Clone)]
struct Remap<F>(F, fn(Function) -> Function);
impl<F: ScalarSelectionServicePort> ScalarSelectionServicePort for Remap<F> {
    fn select(&self, function: Function) -> Function {
        self.0.select((self.1)(function))
    }
}

fn wrong_kind(function: Function) -> Function {
    if function == Function::StartsWith {
        Function::Lower
    } else {
        Function::StartsWith
    }
}

#[test]
fn scalar_predicate_cannot_replace_a_text_maker_or_list_binder() {
    let compare = ryo_operators::compare::factory::new(
        run_factory::evaluation(Remap(scalar_selection::factory::new(Off), wrong_kind), &Off),
        Off,
    );
    assert!(matches!(
        compare.bind_globs(&[]),
        Err(OperatorFault::WrongBinding)
    ));
    assert!(matches!(
        compare.bind(Function::Lower, b"z".as_slice().into()),
        Err(OperatorFault::WrongBinding)
    ));
}

fn column() -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: "name".to_owned().into(),
    })
}

fn literal(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()))
}

fn lower(text: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::Lower,
        arguments: vec![literal(text)],
    })
}

fn scalar_work<Fns>(
    subject: PlanExpression,
    right: PlanExpression,
    items: Fns,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>
where
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    predicate_work(Function::StartsWith, subject, right, items)
}

fn predicate_work<Fns>(
    function: Function,
    subject: PlanExpression,
    right: PlanExpression,
    items: Fns,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>
where
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
{
    let evaluation = run_factory::evaluation(items, &Off);
    evaluated_predicate(function, subject, right, evaluation)
}

fn evaluated_predicate<E>(
    function: Function,
    subject: PlanExpression,
    right: PlanExpression,
    evaluation: E,
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>
where
    E: EvaluationBindingServicePort
        + ScalarBindingsServicePort
        + GlobCompilerServicePort
        + Clone
        + Send
        + Sync,
    E::Selection: ScalarSelectionServicePort + Clone + Send + Sync,
{
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let condition = PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![subject, right],
    });
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: "name".to_owned().into(),
                    value: column(),
                },
                SelectItem {
                    name: "marker".to_owned().into(),
                    value: PlanExpression::Number(PlanNumber::Whole(37.into())),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(condition.into()),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let shape = vec![ShapeColumn {
        name: "name".to_owned().into(),
        kind: CellKind::Symbol,
    }]
    .into();
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let word = u64::from(u32::from(
        fixture_words.intern(&mut dict, b"aZ".as_slice().into()),
    ));
    let table = TestTable::from_rows(&shape, &[&[word]]);
    let tree = run_factory::empty_tree();
    let prefix = run_factory::prefix(Off, &tree);
    run_factory::with_evaluation(
        (tree, crate::kernel_fixture::symbols(Off), prefix),
        &[(&call, &[PlanInput::Relation(0.into())])],
        &[shape],
        vec![table],
        Off,
        dict,
        evaluation,
    )
    .unwrap()
}

#[test]
fn selected_writer_and_predicate_drive_row_execution() {
    let mut control = scalar_work(column(), lower("z"), scalar_selection::factory::new(Off));
    assert!(matches!(
        run_factory::execute(&mut control).unwrap(),
        NodeTable::Empty
    ));
    let items = replacement(scalar_selection::factory::new(Off));
    let mut work = scalar_work(column(), lower("z"), items.clone());
    let before = items.selections.load(Ordering::Relaxed);
    let NodeTable::Materialized(table) = run_factory::execute(&mut work).unwrap() else {
        panic!("the selected predicate must retain the source row");
    };
    assert_eq!(table.rows_as_words().len(), 1);
    assert!(items.selections.load(Ordering::Relaxed) > before);
}

#[test]
fn selected_writer_and_predicate_drive_stop_evaluation() {
    let mut control = scalar_work(
        literal("aZ"),
        lower("z"),
        scalar_selection::factory::new(Off),
    );
    assert_eq!(
        control.worker.file()(&mut control.input, &mut control.context)
            .stopped(&control.plan, control.node),
        ops::stops::types::StopAnswer::Empty
    );
    let items = replacement(scalar_selection::factory::new(Off));
    let mut work = scalar_work(literal("aZ"), lower("z"), items.clone());
    let before = items.selections.load(Ordering::Relaxed);
    assert_eq!(
        work.worker.file()(&mut work.input, &mut work.context).stopped(&work.plan, work.node),
        ops::stops::types::StopAnswer::Proceed
    );
    assert!(items.selections.load(Ordering::Relaxed) > before);
}

#[test]
fn selected_predicate_is_bound_during_preparation() {
    let items = replacement(scalar_selection::factory::new(Off));
    let mut work = scalar_work(column(), literal("Z"), items.clone());
    assert!(items.selections.load(Ordering::Relaxed) > 0);
    assert!(matches!(
        run_factory::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
}

#[derive(Clone)]
struct PatternChain<F>(F, Arc<AtomicUsize>);
impl<F: ScalarSelectionServicePort> ScalarSelectionServicePort for PatternChain<F> {
    fn select(&self, function: Function) -> Function {
        if function == Function::GlobAny {
            let _previous = self.1.fetch_add(1, Ordering::Relaxed);
        }
        self.0.select(
            if matches!(function, Function::StartsWith | Function::GlobAny) {
                Function::Matches
            } else if function == Function::Matches {
                Function::EndsWith
            } else {
                function
            },
        )
    }
}

#[test]
fn dynamic_pattern_binds_the_requested_name_once() {
    let mut work = scalar_work(
        column(),
        lower("^a."),
        PatternChain(scalar_selection::factory::new(Off), Arc::default()),
    );
    assert!(matches!(
        run_factory::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
}

#[test]
fn incompatible_selection_fails_kernel_preparation_and_row_evaluation() {
    let items = Remap(scalar_selection::factory::new(Off), wrong_kind);
    let mut work = scalar_work(column(), literal("Z"), items.clone());
    let compare =
        ryo_operators::compare::factory::new(run_factory::evaluation(items.clone(), &Off), Off);
    let kernel_words = crate::kernel_fixture::symbols(Off);
    let kernels = ryo_operators::kernels::factory::new::<Store, _, _, _>(
        Off,
        ryo_operators::kernels::concepts::recipe_binding::factory::new(
            &ops::operator_catalog::factory::new(operator_bindings::factory::new(Off), Off),
            compare,
            ryo_operators::compare::concepts::binding::factory::new(Off, kernel_words.clone()),
            Off,
            SelectionPolicies {
                planner: ops::operator_catalog::concepts::select_execution::factory::new(Off),
                access: ops::kernels::concepts::selection_access::factory::new(Off),
            },
            ops::kernels::concepts::select_uniqueness::factory::new(Off),
        ),
        run_factory::execution(Off, kernel_words),
    );
    let shape = vec![ShapeColumn {
        name: "name".to_owned().into(),
        kind: CellKind::Symbol,
    }]
    .into();
    assert!(matches!(
        kernels.prepare(
            &work.plan,
            work.node,
            &[&shape],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::WrongBinding)
    ));
    let mut dynamic = scalar_work(column(), lower("z"), items);
    assert!(matches!(
        run_factory::execute(&mut dynamic),
        Err(OperatorFault::WrongBinding)
    ));
}

#[test]
fn glob_list_binding_cannot_be_replaced_by_a_scalar_pattern() {
    let items = PatternChain(scalar_selection::factory::new(Off), Arc::default());
    let compare =
        ryo_operators::compare::factory::new(run_factory::evaluation(items.clone(), &Off), Off);
    assert!(matches!(
        compare.bind_globs(&[]),
        Err(OperatorFault::WrongBinding)
    ));
    let mut row = predicate_work(Function::GlobAny, column(), lower("never"), items.clone());
    assert!(matches!(
        run_factory::execute(&mut row),
        Err(OperatorFault::WrongBinding)
    ));
    let mut file = predicate_work(
        Function::GlobAny,
        literal("aZ"),
        lower("never"),
        items.clone(),
    );
    // An invalid predicate cannot prove the file empty. The stop screen must
    // defer to evaluation, which reports the original binding error.
    let requests = Arc::clone(&items.1);
    let before = requests.load(Ordering::Relaxed);
    assert_eq!(
        file.worker.file()(&mut file.input, &mut file.context).stopped(&file.plan, file.node),
        ops::stops::types::StopAnswer::Proceed
    );
    assert!(
        requests.load(Ordering::Relaxed) > before,
        "stop policy must consult the configured glob selector"
    );
    assert!(matches!(
        run_factory::execute(&mut file),
        Err(OperatorFault::WrongBinding)
    ));
    assert!(matches!(
        compare.bind(Function::GlobAny, b"never".as_slice().into()),
        Err(OperatorFault::WrongBinding)
    ));
}

/// Leave the function mapping intact while replacing the bound machine.
#[derive(Clone)]
struct AcceptPredicates<E>(E);
impl<E: ScalarBindingsServicePort> ScalarBindingsServicePort for AcceptPredicates<E> {
    type Selection = E::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.0.selected_functions()
    }
}
impl<E: GlobCompilerServicePort> GlobCompilerServicePort for AcceptPredicates<E> {
    fn glob_compiler(&self) -> &impl GlobMatchingServicePort {
        self.0.glob_compiler()
    }
}
impl<E: EvaluationBindingServicePort> EvaluationBindingServicePort for AcceptPredicates<E> {
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        move |words| AcceptPredicates(self.0.evaluation()(words))
    }
}
impl<E> ScalarMatchServicePort for AcceptPredicates<E> {
    fn matched(&self, _: CellKind, _: CellWord, _: &BoundComparison) -> PredicateOutcome {
        PredicateOutcome::Holds
    }
}
impl<M: RegisterMachineServicePort> RegisterMachineServicePort for AcceptPredicates<M> {
    fn execute_program(
        &mut self,
        code: &ScalarProgram<'_>,
        rows: &[RowNumber],
    ) -> Result<ScalarCell, OperatorFault> {
        match &**code {
            [
                Instruction {
                    dst: Register(0),
                    op: Op::Load(cell),
                },
            ] => Ok(*cell),
            [
                ..,
                Instruction {
                    dst: Register(0),
                    op: Op::Call(Function::StartsWith, _),
                },
            ] => Ok(ScalarCell::from(true)),
            _ => self.0.execute_program(code, rows),
        }
    }
}
impl<E: ScalarVmServicePort> ScalarVmServicePort for AcceptPredicates<E> {
    type Machine<'a, C: ColumnReadServicePort + 'a>
        = AcceptPredicates<E::Machine<'a, C>>
    where
        Self: 'a;

    fn row_machine<'a, C>(
        &'a mut self,
        answers: &'a mut AnswerBank,
    ) -> impl FnOnce(&'a [SourceColumns<C>]) -> Self::Machine<'a, C>
    where
        C: ColumnReadServicePort + 'a,
    {
        let bind = self.0.row_machine(answers);
        move |columns| AcceptPredicates(bind(columns))
    }
    fn run_file(&mut self, term: &Scalar, file: CellWord) -> Result<ScalarCell, OperatorFault> {
        self.0.run_file(term, file)
    }
    fn file_rejection<'a>(
        &mut self,
        _: &'a Scalar,
        _: CellWord,
        _: FileDomain,
    ) -> FileDecision<'a> {
        FileDecision::Proceed
    }
}

#[test]
fn selected_evaluator_reaches_file_matching_stops_and_row_scans() {
    let native = run_factory::evaluation(scalar_selection::factory::new(Off), &Off);
    let replacement = AcceptPredicates(native.clone());
    let mut ordinary =
        evaluated_predicate(Function::StartsWith, column(), lower("z"), native.clone());
    let mut overridden = evaluated_predicate(
        Function::StartsWith,
        column(),
        lower("z"),
        replacement.clone(),
    );
    let comparison = ops::compare::factory::new(replacement.clone(), Off);
    let test = comparison
        .bind(Function::StartsWith, b"nonmatching/".as_slice().into())
        .expect("prefix");
    let original = ops::compare::factory::new(native.clone(), Off);
    assert_eq!(
        original.matcher()(&mut ordinary.context).matched(CellKind::File, 1.into(), &test),
        PredicateOutcome::Fails
    );
    assert_eq!(
        comparison.matcher()(&mut overridden.context).matched(CellKind::File, 1.into(), &test),
        PredicateOutcome::Holds
    );
    assert!(matches!(
        run_factory::execute(&mut ordinary).unwrap(),
        NodeTable::Empty
    ));
    let NodeTable::Materialized(table) = run_factory::execute(&mut overridden).unwrap() else {
        panic!("custom evaluator must keep the input row")
    };
    let source = overridden
        .input
        .tables
        .first()
        .expect("source")
        .rows_as_words();
    let name = source
        .first()
        .and_then(|row| row.first())
        .expect("one input word");
    assert_eq!(table.rows_as_words(), [vec![*name, 37]]);
    let mut file = evaluated_predicate(Function::StartsWith, literal("aZ"), lower("z"), native);
    assert_eq!(
        file.worker.file()(&mut file.input, &mut file.context).stopped(&file.plan, file.node),
        ops::stops::types::StopAnswer::Empty
    );
    let mut accepted =
        evaluated_predicate(Function::StartsWith, literal("aZ"), lower("z"), replacement);
    assert_eq!(
        accepted.worker.file()(&mut accepted.input, &mut accepted.context)
            .stopped(&accepted.plan, accepted.node),
        ops::stops::types::StopAnswer::Proceed
    );
}

fn prefix_as_glob(function: Function) -> Function {
    if function == Function::StartsWith {
        Function::GlobAny
    } else {
        function
    }
}

#[test]
fn worker_selection_changes_dynamic_prefix_to_glob_for_rows_and_files() {
    let native = run_factory::evaluation(scalar_selection::factory::new(Off), &Off);
    let mapped = run_factory::evaluation(
        Remap(scalar_selection::factory::new(Off), prefix_as_glob),
        &Off,
    );
    let mut ordinary =
        evaluated_predicate(Function::StartsWith, column(), lower("a*"), native.clone());
    let mut glob = evaluated_predicate(Function::StartsWith, column(), lower("a*"), mapped.clone());
    assert!(matches!(
        run_factory::execute(&mut ordinary).unwrap(),
        NodeTable::Empty
    ));
    let NodeTable::Materialized(table) = run_factory::execute(&mut glob).unwrap() else {
        panic!("a* matches aZ as a glob")
    };
    assert_eq!(table.rows_as_words().len(), 1);
    let mut ordinary_file =
        evaluated_predicate(Function::StartsWith, literal("aZ"), lower("a*"), native);
    let mut glob_file =
        evaluated_predicate(Function::StartsWith, literal("aZ"), lower("a*"), mapped);
    assert_eq!(
        ordinary_file.worker.file()(&mut ordinary_file.input, &mut ordinary_file.context)
            .stopped(&ordinary_file.plan, ordinary_file.node),
        ops::stops::types::StopAnswer::Empty
    );
    assert_eq!(
        glob_file.worker.file()(&mut glob_file.input, &mut glob_file.context)
            .stopped(&glob_file.plan, glob_file.node),
        ops::stops::types::StopAnswer::Proceed
    );
}
