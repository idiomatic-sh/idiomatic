//! Verify recipe binding, recovery from invalid shapes and worker instrumentation.
use super::interface::RecipeBindingServicePort;
use super::service::RecipeBindingService;
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::types::{
    ExpressionColumn, Function, FunctionCall, PlanConstant, PlanExpression, SourceAlias,
};
use crate::kernel_prepare::interface::{KernelPrepareServicePort, OperatorShapeServicePort};
use crate::kernel_prepare::types::{CompileScopeId, PreparedStep};
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::types::SelectionPolicies;
use crate::operands::types::{CountMark, ProbeMark, RowCondition, SelectSource, SelectedColumns};
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{
    OperatorCall, OperatorName, ProjectArguments, RowsArguments, SelectArguments,
};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::{
    LogicalNode, LogicalProgram, PlanInput, PlanInputList, PreparedProgram, StepScope,
};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use std::ops::Index;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Exercise private recipe decisions with the same collaborators used by the worker.
pub(crate) fn worker(
    words: impl InternServicePort,
    kit: impl Instruments,
) -> impl RecipeServicePort<OperatorCall> + SelectionCompilerServicePort + BindingWordsServicePort {
    selected(
        words,
        kit.clone(),
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: crate::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(kit),
    )
}

/// Allow unit checks to select a different planner, access path or uniqueness policy.
pub(crate) fn selected(
    words: impl InternServicePort,
    kit: impl Instruments,
    policies: SelectionPolicies<impl SelectExecutionServicePort, impl SelectionAccessServicePort>,
    uniqueness: impl SelectUniquenessServicePort,
) -> impl RecipeServicePort<OperatorCall> + SelectionCompilerServicePort + BindingWordsServicePort {
    RecipeBindingService::new(
        &crate::run_factory::operator_catalog(kit.clone()),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&kit), kit.clone()),
        crate::compare::concepts::binding::factory::new(kit.clone(), words),
        kit,
        policies,
        uniqueness,
    )
}

#[test]
fn maps_identity_and_binds_items() {
    let call = OperatorCall::Rows(
        RowsArguments {
            columns: Vec::new(),
            rows: Vec::new(),
        }
        .into(),
    );
    assert_eq!(OperatorName::from(&call), OperatorName::Rows);
    let mut symbols = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let kernels = worker(crate::kernel_fixture::symbols(Off), Off);
    let bound = kernels
        .bind_item(&call, &[], &mut symbols)
        .expect("empty rows bind");
    assert!(matches!(
        bound.as_ref().data,
        crate::kernels::concepts::recipe::types::BoundOperation::Rows(_)
    ));
}

#[test]
fn prepare_reports_missing_input_and_unknown_column_before_recovering() {
    let kit = Recorder::default();
    check(&super::factory::new(
        &crate::run_factory::operator_catalog(kit.clone()),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&kit), kit.clone()),
        crate::compare::concepts::binding::factory::new(
            kit.clone(),
            crate::kernel_fixture::symbols(Off),
        ),
        kit.clone(),
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(kit.clone()),
            access: crate::kernels::concepts::selection_access::factory::new(kit.clone()),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(kit.clone()),
    ));
    let snapshot = kit.snapshot().expect("all binding calls closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
    let step = &points["operators.prepare.project"];
    assert_eq!(step.calls, 3);
    assert_eq!(step.outcomes["Failed"], 2);
    assert_eq!(step.outcomes["Succeeded"], 1);
}

fn check(service: &impl RecipeBindingServicePort) {
    let mut work = crate::test_operations::workload(OperatorName::Project, 1, Off).unwrap();
    let shapes = &Index::index(work.plan.as_ref(), work.node).source_shapes;
    assert_eq!(
        service
            .bind(
                &work.plan,
                work.node,
                &[],
                &[],
                &mut work.context.dictionary
            )
            .map(|value| OperatorName::from(&value)),
        Err(OperatorFault::MissingInput)
    );
    let empty = Shape::from(Vec::new());
    assert!(matches!(
        service.bind(
            &work.plan,
            work.node,
            &[&empty],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::NoColumnNamed(_))
    ));
    assert_eq!(
        service
            .bind(
                &work.plan,
                work.node,
                &[&shapes[0]],
                &[],
                &mut work.context.dictionary,
            )
            .map(|value| OperatorName::from(&value)),
        Ok(OperatorName::Project)
    );
}

#[test]
fn worker_records_selection_vocabulary() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 1, Off).unwrap();
    let kit = Recorder::default();
    let worker = crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), kit.clone());
    let shapes = &Index::index(work.plan.as_ref(), work.node).source_shapes;
    let inputs: Vec<_> = shapes.iter().collect();
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &inputs,
            &[1_u64.into(), 2_u64.into()],
            &mut work.context.dictionary,
        )
        .unwrap();
    assert_eq!(step.as_ref().name, OperatorName::Select);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let select = &points["operators.prepare.select"];
    assert_eq!(select.counts["kind_words"], 2);
    assert_eq!(select.calls, 1);
    assert_eq!(select.outcomes["Succeeded"], 1);
    assert_eq!(select.outcomes.len(), 1);
}

/// Build a `Select` call testing `matches(name, pattern)` against relation 0.
fn matches_select(pattern: &str) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Call(FunctionCall {
                function: Function::Matches,
                arguments: vec![
                    PlanExpression::Column(ExpressionColumn {
                        alias: SourceAlias::Unwritten,
                        column: "name".to_owned().into(),
                    }),
                    PlanExpression::Literal(PlanConstant::Text(pattern.to_owned().into())),
                ],
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Relation schema with a single symbol `name` column.
fn name_shape() -> Shape {
    Shape::from(vec![ShapeColumn {
        name: "name".to_owned().into(),
        kind: CellKind::Symbol,
    }])
}

/// Shared recipe binder wrapper allowing test hooks around `KernelPrepareServicePort::prepare`.
struct HookedPrepare<R, F> {
    binder: Arc<R>,
    on_prepare: Arc<F>,
}

impl<R, F> Clone for HookedPrepare<R, F> {
    fn clone(&self) -> Self {
        Self {
            binder: Arc::clone(&self.binder),
            on_prepare: Arc::clone(&self.on_prepare),
        }
    }
}

impl<R: RecipeBindingServicePort, F: Send + Sync> OperatorShapeServicePort<OperatorCall>
    for HookedPrepare<R, F>
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.binder.shape_of(call, inputs)
    }
}

impl<R, F> KernelPrepareServicePort for HookedPrepare<R, F>
where
    R: RecipeBindingServicePort,
    F: Fn(PlanNodeId) + Send + Sync,
{
    fn begin_compile_scope(&self) -> CompileScopeId {
        self.binder.begin_compile_scope()
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        self.binder.end_compile_scope(scope);
    }

    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let step = self.binder.bind(program, node, inputs, kind_words, symbols);
        (self.on_prepare)(node);
        step
    }
}

/// Build a two-node logical program applying `call` twice to `inputs[0]`.
fn two_select_program<'a>(
    call: &'a OperatorCall,
    inputs: &'a [PlanInput<'a>; 1],
) -> LogicalProgram<'a> {
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut program = LogicalProgram::default();
    builder.input(&mut program, inputs[0], name_shape());
    let _first = builder.node(
        &mut program,
        LogicalNode {
            call,
            inputs: PlanInputList(inputs),
            scope: StepScope::PerFile,
        },
    );
    let _second = builder.node(
        &mut program,
        LogicalNode {
            call,
            inputs: PlanInputList(inputs),
            scope: StepScope::PerFile,
        },
    );
    program
}

#[test]
fn faulted_last_node_and_unwound_prepare_clean_up_compile_cache() {
    let words = crate::kernel_fixture::symbols(Off);
    let binder = Arc::new(RecipeBindingService::new(
        &crate::run_factory::operator_catalog(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&Off), Off),
        crate::compare::concepts::binding::factory::new(Off, words.clone()),
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
            access: crate::kernels::concepts::selection_access::factory::new(Off),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
    ));
    let prepare = crate::run_factory::planner(
        HookedPrepare {
            binder: Arc::clone(&binder),
            on_prepare: Arc::new(|_node| {}),
        },
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words.clone(), Off),
        Off,
    );
    let logical_builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    let rel = PlanInput::Relation(0.into());
    let rel_inputs = [rel];
    logical_builder.input(&mut logical, rel, name_shape());
    let sel = matches_select("^alpha$");
    let first = logical_builder.node(
        &mut logical,
        LogicalNode {
            call: &sel,
            inputs: PlanInputList(&rel_inputs),
            scope: StepScope::PerFile,
        },
    );
    // Trailing node faults statically during `build_graph`, so `bind_steps` skips it.
    let bad_last = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["missing".to_owned().into()],
    });
    let first_inputs = [PlanInput::Node(first)];
    let _last = logical_builder.node(
        &mut logical,
        LogicalNode {
            call: &bad_last,
            inputs: PlanInputList(&first_inputs),
            scope: StepScope::PerFile,
        },
    );
    let mut dict = words.layer(&FrozenDictionary::default());
    let _program = prepare
        .prepare(&logical, &[], &mut dict)
        .expect("prepare with statically faulted trailing node succeeds");
    assert_eq!(
        usize::from(binder.compile_cache_len()),
        0,
        "faulted trailing node must still release the compile cache immediately"
    );

    // Now unwind midway through a 2-node prepare (before final_node is reached).
    let panicked_prepare = crate::run_factory::planner(
        HookedPrepare {
            binder: Arc::clone(&binder),
            on_prepare: Arc::new(|node| {
                assert_ne!(
                    node,
                    PlanNodeId::from(0),
                    "simulated unwind after first node"
                );
            }),
        },
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words.clone(), Off),
        Off,
    );
    let two_node = two_select_program(&sel, &rel_inputs);
    let unwound = panic::catch_unwind(AssertUnwindSafe(|| {
        drop(panicked_prepare.prepare(&two_node, &[], &mut dict));
    }));
    let payload = unwound.expect_err("prepare must unwind after first node");
    let message = payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied());
    assert!(
        message.is_some_and(|text| text.contains("simulated unwind after first node")),
        "unexpected panic payload: {message:?}"
    );
    assert_eq!(
        usize::from(binder.compile_cache_len()),
        0,
        "RAII scope guard must release the compile cache immediately on panic unwind"
    );
    let _recovered = prepare
        .prepare(&two_node, &[], &mut dict)
        .expect("subsequent prepare succeeds after unwind");
    assert_eq!(usize::from(binder.compile_cache_len()), 0);
}

#[test]
fn interleaved_scopes_on_shared_binder_do_not_evict_each_other() {
    let words = crate::kernel_fixture::symbols(Off);
    let kit = Recorder::default();
    let binder = Arc::new(RecipeBindingService::new(
        &crate::run_factory::operator_catalog(Off),
        crate::compare::factory::new(crate::run_factory::native_evaluation(&kit), kit.clone()),
        crate::compare::concepts::binding::factory::new(Off, words.clone()),
        Off,
        SelectionPolicies {
            planner: crate::operator_catalog::concepts::select_execution::factory::new(Off),
            access: crate::kernels::concepts::selection_access::factory::new(Off),
        },
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
    ));
    let rel = PlanInput::Relation(0.into());
    let rel_inputs = [rel];
    let alpha = matches_select("^alpha$");
    let beta = matches_select("^beta$");
    let prog_a = two_select_program(&alpha, &rel_inputs);

    let peak_scopes = Arc::new(AtomicUsize::new(0));
    let nested_ran = Arc::new(AtomicBool::new(false));
    let binder_for_inner = Arc::clone(&binder);
    let peak_for_inner = Arc::clone(&peak_scopes);
    let words_for_inner = words.clone();
    let nested_flag = Arc::clone(&nested_ran);
    let outer_prepare = crate::run_factory::planner(
        HookedPrepare {
            binder: Arc::clone(&binder),
            on_prepare: Arc::new(move |node| {
                if node == PlanNodeId::from(0) && !nested_flag.swap(true, Ordering::SeqCst) {
                    // Run a second independent PrepareService against a CLONE of the binder mid-prepare.
                    let cloned_binder = Arc::new((*binder_for_inner).clone());
                    let binder_peak = Arc::clone(&binder_for_inner);
                    let peak = Arc::clone(&peak_for_inner);
                    let inner_prepare = crate::run_factory::planner(
                        HookedPrepare {
                            binder: cloned_binder,
                            on_prepare: Arc::new(move |_inner_node| {
                                let live = usize::from(binder_peak.compile_cache_len());
                                let _previous = peak.fetch_max(live, Ordering::SeqCst);
                            }),
                        },
                        words_for_inner.clone(),
                        crate::run_factory::relation_catalog(Off),
                        crate::run_factory::prefix_compiler(words_for_inner.clone(), Off),
                        Off,
                    );
                    let inner_inputs = [rel];
                    let prog_b = two_select_program(&beta, &inner_inputs);
                    let mut inner_dict = words_for_inner.layer(&FrozenDictionary::default());
                    drop(
                        inner_prepare
                            .prepare(&prog_b, &[], &mut inner_dict)
                            .expect("interleaved inner prepare succeeds"),
                    );
                }
            }),
        },
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words.clone(), Off),
        Off,
    );

    let mut dict = words.layer(&FrozenDictionary::default());
    drop(
        outer_prepare
            .prepare(&prog_a, &[], &mut dict)
            .expect("outer prepare succeeds"),
    );
    assert!(nested_ran.load(Ordering::SeqCst));
    assert_eq!(
        peak_scopes.load(Ordering::SeqCst),
        2,
        "both concurrent scopes must coexist on the shared binder"
    );
    assert_eq!(usize::from(binder.compile_cache_len()), 0);
    let snapshot = kit.snapshot().expect("all compare spans closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["operators.compare.bind.matches"].calls, 2,
        "each of ^alpha$ and ^beta$ must compile once across interleaved scopes"
    );
}
