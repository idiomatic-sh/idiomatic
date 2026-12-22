//! Construct the observer-backed stop service.
use super::compare;
use crate::run_factory::{Context, Work};
use ryo_operators::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use ryo_operators::compare::concepts::scalar_vm::interface::{
    RegisterMachineServicePort as _, ScalarVmServicePort as _,
};
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::FileDecision;
use ryo_operators::compare::types::Scalar;
use ryo_operators::compare::types::SourceColumns;
use ryo_operators::compare::types::{AnswerBank, AnswerScope, Function, PredicateOutcome};
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
use ryo_operators::frame_owner::types::FrameLoan;
use ryo_operators::kernels::concepts::flat_eval;
use ryo_operators::kernels::concepts::flat_eval::interface::FlatCompilerServicePort as _;
use ryo_operators::operands::types::FileDomain;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::{BoundNode, PreparedProgram};
use ryo_operators::stops::concepts::sets::interface::SetsServicePort;
use ryo_operators::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use ryo_operators::stops::types::FactPredicate;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::BTreeMap;

use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::stop_file::interface::StopFileServicePort as _;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_operators::{
    operator_catalog::types::OperatorCall, operator_catalog::types::ProjectArguments,
    prepare::types::PlanInput, scalar_selection,
    scalar_selection::interface::ScalarSelectionServicePort, stops::types::StopAnswer,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
/// Construct the stop service with its observer.
pub(crate) fn stops_new(bencher: Bencher<'_, '_>, size: u32) {
    let prefix = crate::run_factory::prefix(Off, &crate::run_factory::empty_tree());
    bencher
        .with_inputs(|| {
            vec![
                prefix.clone();
                crate::fixtures::checked(usize::try_from(size), "bounded growth fixture")
            ]
        })
        .bench_local_refs(|prefixes| {
            for scan in prefixes.drain(..) {
                drop(std::hint::black_box(ryo_operators::stops::factory::new::<
                    _,
                    Store,
                    _,
                    _,
                >(
                    ryo_operators::stops::concepts::decision::factory::new(
                        ryo_operators::compare::concepts::evaluation_binding::factory::new(
                            ryo_operators::compare::concepts::scalar_vm::factory::new(
                                std::hint::black_box(Off),
                                scalar_selection::factory::new(Off),
                            ),
                            crate::run_factory::globs(&Off),
                            std::hint::black_box(Off),
                        ),
                        ryo_operators::stops::concepts::sets::factory::new(std::hint::black_box(
                            Off,
                        )),
                        std::hint::black_box(Off),
                    ),
                    scan,
                    &std::hint::black_box(Off),
                )));
            }
        });
}

/// Observe known-empty and present producers through the same public stop service.
pub(crate) fn stopped(bencher: Bencher<'_, '_>, size: u32, empty: bool) {
    let call = OperatorCall::Project(ProjectArguments {
        from: 0.into(),
        columns: vec!["node".to_owned().into()],
    });
    let schema = crate::test_operations::schema();
    let row = [0; 10];
    let populated = [row.as_slice()];
    let data = TestTable::from_rows(&schema, if empty { &[] } else { &populated });
    let ext = [PlanInput::Relation(0.into())];
    let node = [PlanInput::Node(0.into())];
    let mut work = crate::fixtures::checked(
        crate::run_factory::restore_graph(
            crate::run_factory::empty_tree(),
            crate::kernel_fixture::symbols(Off),
            &[(&call, &ext), (&call, &node)],
            &[schema],
            vec![data],
            Off,
        ),
        "two projections bind",
    );
    drop(crate::fixtures::checked(
        crate::run_factory::at(&mut work, 0.into()),
        "driver publishes producer rows",
    ));
    let mut answer =
        || work.worker.file()(&mut work.input, &mut work.context).stopped(&work.plan, work.node);
    assert_eq!(
        answer(),
        if empty {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        },
        "stop decision agrees with the producer rows"
    );
    bencher.bench_local(|| crate::fixtures::repeat(size, &mut answer));
}
/// Read the stop decision for a known empty source.
pub(crate) fn stops_empty(bencher: Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, true);
}
/// Read the stop decision for a populated source.
pub(crate) fn stops_proceed(bencher: Bencher<'_, '_>, size: u32) {
    stopped(bencher, size, false);
}

/// The original projection produced fifteen rows, so its source must pass admission.
pub(crate) struct StopsReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StopsReplay
{
    const OPERATION: OperationId = OperationId::new("stop-project");
    type Prepared = Work<Tree, Words, D>;
    type Expected = StopAnswer;
    type Output<'a>
        = StopAnswer
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let kit = kit.at_point("operators.stop");
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        let result = crate::fixtures::prepare(
            file_tree,
            dictionaries,
            capture,
            kit,
            true,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let answer = if result.expected.rows == 0 {
            return Err(crate::fixtures::err(
                "the reference projection must have emitted rows",
            ));
        } else {
            StopAnswer::Proceed
        };
        Ok(Preparation {
            prepared: result.prepared,
            expected: answer,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.worker.file()(&mut state.input, &mut state.context).stopped(&state.plan, state.node)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "original-nonempty-source-proceeds",
            if &actual == expected {
                Ok(())
            } else {
                Err(crate::fixtures::err("nonempty original was stopped"))
            },
        );
    }
}

impl Counterexample<StopsReplay> for StopAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Empty => Self::Proceed,
            Self::Proceed => Self::Empty,
        };
        Ok(())
    }
}

/// One fresh input per sample. Cloning the selected policies would time
/// an operation that the production constructor never performs.
pub(crate) enum StopStage<F, P> {
    /// Worker construction remains to be measured.
    Construct(Option<F>),
    /// The worker is ready before the binding measurement starts.
    Bind(P),
}

/// Keep admission checks for newly constructed workers outside the sample.
pub(crate) enum StopSample<'a, P, W> {
    /// The constructed worker and the file used to observe its behavior.
    Worker(Option<P>, &'a mut W, FrameLoan<&'a mut FileBuffers<Store>>),
    /// Admission on the file with an existing empty projection.
    Bound(StopAnswer),
}

/// Exercise worker construction on the original projection, and file binding
/// on a derived empty result. Each replay measures only its own production point.
pub(crate) struct StopBindingReplay<const POLICY: bool>;
impl<
    const POLICY: bool,
    Create: FnOnce() -> Policy + 'static,
    Frame: FrameOwnerServicePort<Store = Store> + 'static,
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
    Policy: StopsServicePort<Store> + 'static,
> ReplayCase<I, (I, Words, (Tree, Bind), (Create, Frame))> for StopBindingReplay<POLICY>
{
    const OPERATION: OperationId = OperationId::new(if POLICY {
        "stop-policy-project"
    } else {
        "stop-bind-project"
    });
    type Prepared = (Work<Tree, Words, D>, StopStage<Create, Policy>, Frame);
    type Expected = StopAnswer;
    type Output<'a>
        = StopSample<'a, Policy, Work<Tree, Words, D>>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind), (Create, Frame)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind), (policy, mut frame)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        let result = crate::fixtures::prepare(
            file_tree,
            dictionaries,
            capture,
            kit,
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind), (Create, Frame))>>::OPERATION,
        )?;
        if result.expected.rows == 0 {
            return Err(crate::fixtures::err(
                "the unseeded projection must admit rows",
            ));
        }
        let work = result.prepared;
        let (selected, expected) = if POLICY {
            (StopStage::Construct(Some(policy)), StopAnswer::Proceed)
        } else {
            let shape = PreparedNode::from((&work.plan, work.node)).shape;
            frame.seed(work.node, TestTable::from_rows(shape, &[]));
            (StopStage::Bind(policy()), StopAnswer::Empty)
        };
        Ok(Preparation {
            prepared: (work, selected, frame),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (work, action, frame) = state;
        match action {
            StopStage::Construct(create) => {
                StopSample::Worker(create.take().map(|build| build()), work, frame.lend())
            }
            StopStage::Bind(policy) => StopSample::Bound(
                crate::file_loans::new(&*policy, frame.lend(), &work.input, &mut work.context)
                    .stopped(&work.plan, work.node),
            ),
        }
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let actual = match actual {
            StopSample::Worker(None, ..) => {
                checks.check(
                    "selected-policy-admits-original",
                    Err(crate::fixtures::err("worker setup needs a fresh sample")),
                );
                return;
            }
            StopSample::Worker(Some(policy), work, loan) => {
                crate::file_loans::new(&policy, loan, &work.input, &mut work.context)
                    .stopped(&work.plan, work.node)
            }
            StopSample::Bound(answer) => answer,
        };
        checks.check(
            if POLICY {
                "selected-policy-admits-original"
            } else {
                "bound-frame-seeded-empty-stops"
            },
            if &actual == expected {
                Ok(())
            } else {
                Err(crate::fixtures::err(if POLICY {
                    "selected policy rejected the nonempty projection"
                } else {
                    "binding lost the installed empty projection"
                }))
            },
        );
    }
}

impl<const POLICY: bool> Counterexample<StopBindingReplay<POLICY>> for StopAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Empty => Self::Proceed,
            Self::Proceed => Self::Empty,
        };
        Ok(())
    }
}

/// Track worker policy dispatch separately from the isolated production stop clocks.
#[derive(Clone)]
struct Admission<T>(T, RecordingKit);
/// Share the syntax worker while observing the decision and exclusion checks.
pub(super) fn observed<F>(
    prefix: impl PrefixServicePort,
    selection: F,
    kit: RecordingKit,
) -> impl StopsServicePort<Store, Selection = F>
where
    F: ScalarSelectionServicePort + Clone + Send + Sync,
{
    let sets = Admission(
        ryo_operators::stops::concepts::sets::factory::new(Off),
        kit.clone(),
    );
    let check = ryo_operators::stops::concepts::decision::factory::new(
        crate::run_factory::evaluation(selection, &Off),
        sets,
        Off,
    );
    Admission(ryo_operators::stops::factory::new(check, prefix, &Off), kit)
}
impl<T: StopsServicePort<Store>> StopsServicePort<Store> for Admission<T> {
    type Prefix = T::Prefix;
    type Selection = T::Selection;
    type Decision = T::Decision;
    type File<'a, P, R>
        = T::File<'a, P, R>
    where
        Self: 'a,
        Store: 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
    fn prefix(&self) -> &Self::Prefix {
        self.0.prefix()
    }
    fn decision(&self) -> &Self::Decision {
        self.1
            .measure("operators.admission.decision".into(), || self.0.decision())
    }
}
impl<T: SetsBindingServicePort> SetsBindingServicePort for Admission<T> {
    type Policy = Self;
    fn probe_policy(&self) -> &Self {
        self
    }
    type Probe<'a, S, P, F>
        = Admission<T::Probe<'a, S, P, F>>
    where
        Self: 'a,
        F: ScalarSelectionServicePort + 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
impl<
    'a,
    F: ScalarSelectionServicePort + 'a,
    T: SetsBindingServicePort,
    S: Tables + 'a,
    P: PlanInputsServicePort<S> + 'a,
> From<(&'a Admission<T>, &'a F, &'a FileBuffers<S>, &'a P)> for Admission<T::Probe<'a, S, P, F>>
{
    fn from(
        (worker, functions, buffers, inputs): (&'a Admission<T>, &'a F, &'a FileBuffers<S>, &'a P),
    ) -> Self {
        Self(
            (worker.0.probe_policy(), functions, buffers, inputs).into(),
            worker.1.clone(),
        )
    }
}
/// Distinguish an attempted exclusion from one that actually drops a file.
fn exclusion(
    kit: &RecordingKit,
    name: &'static str,
    call: impl FnOnce() -> StopAnswer,
) -> StopAnswer {
    let point = name.into();
    kit.measure(point, || {
        let answer = call();
        let outcome = match answer {
            StopAnswer::Proceed => "Proceed",
            StopAnswer::Empty => "Empty",
        };
        kit.outcome(point, outcome.into());
        answer
    })
}
impl<T: SetsServicePort> SetsServicePort for Admission<T> {
    fn excludes_kinds(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        test: &Scalar,
    ) -> StopAnswer {
        exclusion(&self.1, "operators.admission.kinds", || {
            self.0.excludes_kinds(program, bound, test)
        })
    }
    fn excludes_facts(
        &self,
        program: &PreparedProgram,
        bound: &BoundNode,
        predicate: FactPredicate<'_>,
    ) -> StopAnswer {
        exclusion(&self.1, "operators.admission.facts", || {
            self.0.excludes_facts(program, bound, predicate)
        })
    }
}

/// Reference decisions for row-dependent and constant subjects, respectively.
#[derive(serde::Deserialize, Eq, PartialEq)]
pub(crate) enum Gate {
    /// The file may still contain a matching row.
    Proceed,
    /// This term rules out the entire file.
    Rejected,
}
impl<Owner: ?Sized> Counterexample<Owner> for Gate {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Proceed => Self::Rejected,
            Self::Rejected => Self::Proceed,
        };
        Ok(())
    }
}

/// Direct scalar component replay. No admission or worker dispatch is timed.
pub(crate) struct FileGateReplay;
impl<C: CompareServicePort + EvaluationBindingServicePort + 'static, W: InternServicePort>
    ReplayCase<RecordingKit, (C, W, RecordingKit)> for FileGateReplay
{
    const OPERATION: OperationId = OperationId::new("compare.file-rejection");
    type Prepared = (C, Context<W>, Vec<(String, [Scalar; 2])>, RecordingKit);
    type Expected = BTreeMap<String, [Gate; 2]>;
    type Output<'a>
        = Result<BTreeMap<String, [Gate; 2]>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (service, dictionaries, kit): (C, W, RecordingKit),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, answers) = compare::affix_rows(capture)?;
        let expected: Self::Expected =
            serde_json::from_slice(capture.file("file-decisions.capture")?)
                .map_err(crate::fixtures::err)?;
        let operation = <Self as ReplayCase<RecordingKit, (C, W, RecordingKit)>>::OPERATION;
        if expected.len() != rows.len()
            || u64::try_from(rows.len() * 2).map_err(crate::fixtures::err)?
                != capture.operation_count(operation)?
        {
            return Err(crate::fixtures::err(
                "each affix requires two file decisions",
            ));
        }
        let dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut context = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: Vec::new(),
        };
        let mut cases = Vec::new();
        for ([name, left, right], answer) in rows.into_iter().zip(answers) {
            let id = context
                .dictionaries
                .intern(&mut context.dictionary, left.as_bytes().into());
            let word = u64::from(u32::from(id));
            let bind = |subject| {
                service
                    .bind(Function::StartsWith, right.as_bytes().into())
                    .map(|bound| Scalar::Test(bound, Box::new(subject), AnswerScope::Shared))
                    .map_err(crate::fixtures::err)
            };
            let row = bind(Scalar::Column(0.into(), 0.into(), CellKind::Symbol))?;
            let constant = bind(Scalar::Value(CellKind::Symbol, word.into()))?;
            // Validate the row independently of the gate, including the false row that must proceed.
            let (_, table) =
                crate::fixtures::source(&[vec![word]], &["text".into()], &["Symbol".into()], 1)?;
            let reader = table.reader();
            let columns = [SourceColumns(vec![reader.column(0.into())])];
            let flat = flat_eval::factory::new(Off);
            let compiler = compare::compiler(&flat, &columns);
            let value = service.evaluation()(&mut context).row_machine(&mut AnswerBank::default())(
                &columns,
            )
            .execute_program(&compiler.compile_value(&row), &[0.into()])
            .map_err(crate::fixtures::err)?;
            if name != answer.name
                || (PredicateOutcome::from(value) == PredicateOutcome::Holds) != answer.holds
            {
                return Err(crate::fixtures::err(
                    "row-dependent operand differs from captured predicate",
                ));
            }
            cases.push((name, [row, constant]));
        }
        Ok(Preparation {
            prepared: (service, context, cases, kit),
            expected,
        })
    }
    fn run((service, context, cases, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let mut evaluator = service.evaluation()(context);
        let point = "operators.compare.file_rejection".into();
        let mut decide = |term: &Scalar| {
            kit.measure(point, || {
                let decision = evaluator.file_rejection(term, 1_u64.into(), FileDomain::General);
                match decision {
                    FileDecision::Proceed => {
                        kit.outcome(point, "Proceed".into());
                        Ok(Gate::Proceed)
                    }
                    FileDecision::Rejected(cause) if std::ptr::eq(cause, term) => {
                        kit.outcome(point, "Rejected".into());
                        Ok(Gate::Rejected)
                    }
                    FileDecision::Rejected(_) => Err(OperatorFault::WrongBinding),
                }
            })
        };
        cases
            .iter()
            .map(|(name, [row, constant])| Ok((name.clone(), [decide(row)?, decide(constant)?])))
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "file-decisions",
            if actual.as_ref() == Ok(expected) {
                Ok(())
            } else {
                Err(crate::fixtures::err(
                    "row-dependent or constant file decision differs",
                ))
            },
        );
    }
}
