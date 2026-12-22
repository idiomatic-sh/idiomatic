//! Price literal binding, alternative globs, and evaluation of a prebound predicate.
use crate::fixtures::Services;
use crate::projection::ProjectionKit;
use crate::run_factory::{Context, Work};
use crate::tables::{Store, TestCursor, TestTable};
use crate::{fixtures, run_factory};
use divan::Bencher;
use glob_matching::interface::GlobMatchingServicePort as _;
use glob_pattern::interface::GlobPatternServicePort;
use glob_pattern::types::{GlobText, TextGlobProgram};
use instrumentation::Off;
use op::compare::collections::functions::interface::{
    FunctionInput, FunctionResult, FunctionsItem, PredicateInput as PredicateOperand,
};
use op::compare::collections::functions::starts_with;
use op::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use op::compare::concepts::glob_compiler::interface::GlobCompilerServicePort;
use op::compare::concepts::scalar_vm::interface::{
    RegisterMachineServicePort as _, ScalarVmServicePort as _,
};
use op::compare::concepts::{glob_matching, glob_pattern};
use op::compare::schema::FileDecision;
use op::compare::types::SourceColumns;
use op::compare::types::{AnswerBank, AnswerScope, Scalar};
use op::kernels::concepts::flat_eval;
use op::kernels::concepts::flat_eval::interface::{
    FlatCompilerServicePort as _, FlatEvalServicePort,
};
use op::match_binding::interface::MatchBindingServicePort;
use op::operands::types::FileDomain;
use op::scalar_match::interface::ScalarMatchServicePort as _;
use op::scalar_selection;
use ryo_operators as op;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    compare::interface::CompareServicePort, compare::types::BoundComparison,
    compare::types::ExpressionColumn, compare::types::Function, compare::types::PlanExpression,
    compare::types::PredicateOutcome, compare::types::SourceAlias, operands::types::CountMark,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, run::types::NodeTable,
};
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::hint;
use std::marker::PhantomData;
use std::path::Path;

/// Construct a scalar comparison service with instrumentation off.
pub(crate) fn compare_new(bencher: Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| {
        fixtures::repeat(size, || {
            op::compare::factory::new(
                op::compare::concepts::evaluation_binding::factory::new(
                    op::compare::concepts::scalar_vm::factory::new(
                        hint::black_box(Off),
                        scalar_selection::factory::new(Off),
                    ),
                    run_factory::globs(&Off),
                    hint::black_box(Off),
                ),
                hint::black_box(Off),
            )
        });
    });
}
/// Compile the authored regular expression.
pub(crate) fn compare_bind(bencher: Bencher<'_, '_>, size: u32) {
    let service = op::compare::factory::new(
        run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
        Off,
    );
    bencher.bench_local(|| {
        fixtures::repeat(size, || {
            fixtures::checked(
                service.bind(
                    Function::Matches,
                    hint::black_box(br"(?i)noqa:\s*E722".as_slice()).into(),
                ),
                "registered expression binds",
            )
        });
    });
}
/// Bind two alternative file patterns.
pub(crate) fn compare_bind_globs(bencher: Bencher<'_, '_>, size: u32) {
    let service = op::compare::factory::new(
        run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
        Off,
    );
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    bencher.bench_local(|| {
        fixtures::repeat(size, || {
            fixtures::checked(
                service.bind_globs(hint::black_box(&patterns)),
                "registered path globs bind",
            )
        });
    });
}
/// Evaluate alternating paths against prebound patterns.
pub(crate) fn compare_holds(bencher: Bencher<'_, '_>, size: u32) {
    let service = op::compare::factory::new(
        run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
        Off,
    );
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    let bound = fixtures::checked(service.bind_globs(&patterns), "registered path globs bind");
    let paths = [
        b"django/db/models/query.py".as_slice(),
        b"django/contrib/admin/__init__.py".as_slice(),
    ];
    bencher.bench_local(|| {
        for (text, _) in paths.iter().cycle().zip(0..size) {
            let _answer = hint::black_box(
                service.holds(hint::black_box(&bound), hint::black_box(*text).into()),
            );
        }
    });
}

/// The original affix contract's positive and negative cases, priced against build 139.
pub(crate) struct CompareReplay;

/// A scalar verdict has a stable check name even when its answer changes.
#[derive(Eq, PartialEq)]
pub(crate) struct NamedVerdict {
    /// Original comparison label.
    pub(super) name: String,
    /// Independently recorded answer.
    pub(super) holds: bool,
}

impl<Owner: ?Sized> Counterexample<Owner> for NamedVerdict {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.holds = !self.holds;
        Ok(())
    }
}

/// Decode the independent answers and raw operands for either phase of the scalar capture.
pub(super) fn prefix_inputs(
    capture: &Capture,
    operation: OperationId,
) -> Result<(Vec<[String; 3]>, Vec<NamedVerdict>), ReplayError> {
    let (rows, expected) = affix_rows(capture)?;
    if u64::try_from(rows.len()).map_err(fixtures::err)? != capture.operation_count(operation)? {
        return Err(fixtures::err("original scalar case count differs"));
    }
    Ok((rows, expected))
}

/// Keep row answers separate from any file decision the same inputs exercise.
pub(super) fn affix_rows(
    capture: &Capture,
) -> Result<(Vec<[String; 3]>, Vec<NamedVerdict>), ReplayError> {
    let rows: Vec<[String; 3]> =
        serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
    let expected = std::str::from_utf8(capture.file("expected.capture")?)
        .map_err(fixtures::err)?
        .lines()
        .map(|line| {
            let (name, result) = line
                .split_once('\t')
                .ok_or_else(|| fixtures::err("bad original scalar answer"))?;
            Ok(NamedVerdict {
                name: name.to_owned(),
                holds: result.parse::<bool>().map_err(fixtures::err)?,
            })
        })
        .collect::<Result<Vec<_>, ReplayError>>()?;
    if expected.len() != rows.len() {
        return Err(fixtures::err("original scalar answer count differs"));
    }
    Ok((rows, expected))
}

impl<C: CompareServicePort + 'static> ReplayCase<RecordingKit, C> for CompareReplay {
    const OPERATION: OperationId = OperationId::new("compare-prefix");
    type Prepared = (C, Vec<[String; 3]>);
    type Expected = Vec<NamedVerdict>;
    type Output<'a>
        = Result<Vec<(String, bool)>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: C,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, expected) =
            prefix_inputs(capture, <Self as ReplayCase<RecordingKit, C>>::OPERATION)?;
        Ok(Preparation {
            prepared: (kit, rows),
            expected,
        })
    }
    fn run((service, rows): &mut Self::Prepared) -> Self::Output<'_> {
        rows.iter()
            .map(|[name, left, right]| {
                let bound = service.bind(Function::StartsWith, right.as_bytes().into())?;
                Ok((
                    name.clone(),
                    service.holds(&bound, left.as_bytes().into()) == PredicateOutcome::Holds,
                ))
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Err(fault) => checks.check("bind-original-prefixes", Err(fixtures::err(fault))),
            Ok(rows) => {
                checks.check(
                    "original-answer-count",
                    if rows.len() == expected.len() {
                        Ok(())
                    } else {
                        Err(fixtures::err("scalar result length differs"))
                    },
                );
                for (want, got) in expected.iter().zip(rows) {
                    checks.check(
                        &want.name,
                        if want.name == got.0 && want.holds == got.1 {
                            Ok(())
                        } else {
                            Err(fixtures::err("answer differs from the original executor"))
                        },
                    );
                }
            }
        }
    }
}

/// Production operation that prepares the predicate for a captured set of subjects.
enum Binding {
    /// Exercise the worker's configured function table.
    Scalar,
    /// Measure the `starts_with` item independently of worker selection and dispatch.
    PrefixItem,
    /// Prepare one pattern for the Unicode interpreter.
    Interpreted,
    /// Compile all the alternatives in a brace expression.
    Compiled,
}

/// Typed selection shared by the capture, oracle and production caller.
trait ScalarCase {
    /// Closed compiler identifier supplied to the production port.
    const FUNCTION: Function;
    /// Independent replay selector.
    const OPERATION: OperationId;
    /// Bind through the scalar worker unless measuring a compiler directly.
    const BINDING: Binding = Binding::Scalar;
}

/// Reuse the full dispatch capture to isolate the selected item on identical operands.
struct PrefixItem;
impl ScalarCase for PrefixItem {
    const FUNCTION: Function = Function::StartsWith;
    const OPERATION: OperationId = OperationId::new("compare.bind-prefix-item");
    const BINDING: Binding = Binding::PrefixItem;
}

/// Price interpreted pattern preparation and check both Unicode subjects.
struct InterpretedGlob;
impl ScalarCase for InterpretedGlob {
    const FUNCTION: Function = Function::GlobAny;
    const OPERATION: OperationId = OperationId::new("compare.interpreted-glob");
    const BINDING: Binding = Binding::Interpreted;
}

/// Price compiled brace alternatives against independent historical verdicts.
struct GlobCompiler;
impl ScalarCase for GlobCompiler {
    const FUNCTION: Function = Function::GlobAny;
    const OPERATION: OperationId = OperationId::new("compare.compile-globs");
    const BINDING: Binding = Binding::Compiled;
}

/// One binding and the subjects on which its result must be correct.
#[derive(serde::Deserialize)]
pub(super) struct PredicateInput {
    /// Constant right operand.
    pub(super) right: String,
    /// Subjects evaluated against the completed binding.
    pub(super) subjects: Vec<String>,
}

/// Exactly one implementation is installed for a captured predicate.
enum PredicateTarget<P, I> {
    /// Dispatch through the configured comparison worker.
    Worker,
    /// Directly measure an item whose full dispatch is covered by a separate replay.
    Item(I),
    /// Interpret a pattern using the supplied Unicode interpreter.
    Pattern(P),
    /// Compile brace alternatives with the worker's compiler.
    Compiler,
}

/// Bind once with the selected kit. Evaluate the resulting predicate on independent subject spellings.
struct PredicateReplay<T>(PhantomData<T>);
impl<
    T: ScalarCase,
    C: CompareServicePort + GlobCompilerServicePort + 'static,
    P: GlobPatternServicePort + 'static,
    I: FunctionsItem + 'static,
> ReplayCase<RecordingKit, (C, PredicateTarget<P, I>)> for PredicateReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (C, PredicateTarget<P, I>, PredicateInput);
    type Expected = Vec<bool>;
    type Output<'a> = Result<Vec<bool>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        (service, target): (C, PredicateTarget<P, I>),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input: PredicateInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected: Vec<bool> =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if input.subjects.is_empty() || input.subjects.len() != expected.len() {
            return Err(fixtures::err(
                "every captured scalar subject needs an expected verdict",
            ));
        }
        Ok(Preparation {
            prepared: (service, target, input),
            expected,
        })
    }
    fn run((service, target, input): &mut Self::Prepared) -> Self::Output<'_> {
        let bound = match target {
            PredicateTarget::Worker => service.bind(T::FUNCTION, input.right.as_bytes().into())?,
            PredicateTarget::Item(item) => {
                if I::NAME != T::FUNCTION {
                    return Err(OperatorFault::WrongBinding);
                }
                let right = PredicateOperand::Single(input.right.as_bytes().into());
                let FunctionResult::Bound(bound) = item.apply(FunctionInput::Bind(right))? else {
                    return Err(OperatorFault::WrongTest);
                };
                bound
            }
            PredicateTarget::Pattern(patterns) => {
                let pattern = patterns.prepare_pattern(GlobText(&input.right));
                BoundComparison::from(TextGlobProgram::from(pattern))
            }
            PredicateTarget::Compiler => BoundComparison::from(
                service
                    .glob_compiler()
                    .compile_globs([GlobText(&input.right)]),
            ),
        };
        Ok(input
            .subjects
            .iter()
            .map(|value| service.holds(&bound, value.as_bytes().into()) == PredicateOutcome::Holds)
            .collect())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "bound-verdicts",
            actual.map_err(fixtures::err).and_then(|actual| {
                if &actual == expected {
                    Ok(())
                } else {
                    Err(fixtures::err(format!(
                        "expected {expected:?}, got {actual:?}"
                    )))
                }
            }),
        );
    }
}

/// Restore one real select projection on materialized symbol columns so the kernel calls its text writer.
struct TextReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ProjectionKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: ScalarCase,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for TextReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (Work<Tree, Words, D>, ProjectionKit);
    type Expected = String;
    type Output<'a> = (
        Result<(NodeTable<TestTable>, &'a Dictionary), OperatorFault>,
        &'a ProjectionKit,
    );
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let operands: Vec<String> =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected: String =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut columns = Vec::new();
        let mut row = Vec::new();
        let mut arguments = Vec::new();
        for (index, operand) in operands.iter().enumerate() {
            let name: ColumnName = format!("operand{index}").into();
            columns.push(ShapeColumn {
                name: name.clone(),
                kind: CellKind::Symbol,
            });
            row.push(u64::from(u32::from(
                dictionaries.intern(&mut dictionary, operand.as_bytes().into()),
            )));
            arguments.push(PlanExpression::Column(ExpressionColumn {
                alias: SourceAlias::Unwritten,
                column: name,
            }));
        }
        let shape = Shape::from(columns);
        let table = TestTable::from_rows(&shape, &[&row]);
        let call = OperatorCall::Select(SelectArguments {
            sources: vec![op::operands::types::SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::Items(
                vec![op::operands::types::SelectItem {
                    value: PlanExpression::Call(op::compare::types::FunctionCall {
                        function: T::FUNCTION,
                        arguments,
                    }),
                    name: "answer".to_owned().into(),
                }]
                .into(),
            ),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        let observer = ProjectionKit::new(&kit);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            &[(&call, &[PlanInput::Supplied(0.into())])],
            &[shape],
            vec![table],
            observer.clone(),
            dictionary,
        )
        .map_err(fixtures::err)?;
        Ok(Preparation {
            prepared: (prepared, observer),
            expected,
        })
    }
    fn run((state, observer): &mut Self::Prepared) -> Self::Output<'_> {
        observer.begin_run();
        (
            run_factory::execute(state).map(|table| (table, &state.context.dictionary)),
            observer,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (actual, observer) = actual;
        checks.check("one-enclosing-select", observer.verify_caller());
        checks.check(
            "projected-spelling",
            actual
                .map_err(fixtures::err)
                .and_then(|(output, dictionary)| {
                    let NodeTable::Materialized(table) = output else {
                        return Err(fixtures::err("missing scalar output"));
                    };
                    let rows = table.rows_as_words();
                    let [row] = rows.as_slice() else {
                        return Err(fixtures::err("expected exactly one scalar output row"));
                    };
                    let [word] = row.as_slice() else {
                        return Err(fixtures::err("expected exactly one scalar output column"));
                    };
                    let value = u32::try_from(*word).map_err(fixtures::err)?;
                    if u64::from(value) >= u64::from(TextCount::from(dictionary)) {
                        return Err(fixtures::err("scalar returned an unknown symbol"));
                    }
                    let spelling: &[u8] = TextBytes::from(&dictionary[value.into()]).into();
                    if table.names().eq(["answer"]) && spelling == expected.as_bytes() {
                        Ok(())
                    } else {
                        Err(fixtures::err(format!(
                            "expected {expected:?}, decoded {:?}",
                            String::from_utf8_lossy(spelling)
                        )))
                    }
                }),
        );
    }
}

/// Bind the public comparison port with the measured scalar or its selected compiler.
fn predicate<T>(
    kit: &RecordingKit,
) -> (
    impl CompareServicePort + GlobCompilerServicePort + use<T>,
    PredicateTarget<impl GlobPatternServicePort + use<T>, impl FunctionsItem + use<T>>,
)
where
    T: ScalarCase,
{
    let observer = match T::BINDING {
        Binding::Scalar | Binding::PrefixItem => kit.component(),
        Binding::Interpreted => {
            kit.at_point("ryo_operators::compare::concepts::glob_pattern::service::prepare_pattern")
        }
        Binding::Compiled => {
            kit.at_point("ryo_operators::compare::concepts::glob_matching::service::compile_globs")
        }
    };
    let patterns = glob_pattern::factory::new(observer.clone());
    let compiler = glob_matching::factory::new(observer.clone(), patterns.clone());
    let service = op::compare::factory::new(
        op::compare::concepts::evaluation_binding::factory::new(
            op::compare::concepts::scalar_vm::factory::new(
                observer.clone(),
                scalar_selection::factory::new(observer.clone()),
            ),
            compiler,
            observer.clone(),
        ),
        observer,
    );
    let target = match T::BINDING {
        Binding::PrefixItem => PredicateTarget::Item(starts_with::factory::new(service.clone())),
        Binding::Scalar => PredicateTarget::Worker,
        Binding::Interpreted => PredicateTarget::Pattern(patterns),
        Binding::Compiled => PredicateTarget::Compiler,
    };
    (service, target)
}

/// Each selected operation has a distinct typed case and digest-pinned input/output.
/// Select the fixture storage for projections and keep pure predicates independent.
macro_rules! scalar_case {
    ($suite:ident,TextReplay,$case:ident,$manifest:expr) => {
        $suite.run_with::<TextReplay<$case>, _>($manifest, |kit| {
            crate::fixtures::bind_scan(
                crate::run_factory::empty_tree(),
                crate::fixtures::bind_words(kit),
                crate::fixtures::services,
            )
        })
    };
    ($suite:ident,PredicateReplay,$case:ident,$manifest:expr) => {
        $suite.run_with::<PredicateReplay<$case>, _>($manifest, |kit| predicate::<$case>(&kit))
    };
}
/// Declare scalar replays and register their workload directories.
macro_rules! scalar_cases {
    ($($case:ident($variant:ident, $directory:ident, $action:ident)),+ $(,)?) => {
        $(struct $variant;
        impl ScalarCase for $variant {
            const FUNCTION: Function = Function::$variant;
            const OPERATION: OperationId = OperationId::new(concat!("scalar.", stringify!($directory), ".", stringify!($action)));
        })+
        pub(crate) fn register(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
            suite.run_with::<CellReplay,_>(&Capture::manifest(&root.join("affix")), |kit| {
                let (kit, words) = fixtures::bind_words(kit);
                let observer = kit.at_batch_point(
                    "ryo_operators::compare::concepts::scalar_vm::service::matched",
                );
                (op::compare::factory::new(run_factory::evaluation(scalar_selection::factory::new(observer.clone()), &observer), observer), words)
            })?;
            suite.run_with::<EvaluationReplay,_>(&Capture::manifest(&root.join("affix")), |kit| {
                let (kit, words) = fixtures::bind_words(kit);
                let observer = kit.at_batch_point(
                    "ryo_operators::compare::concepts::evaluation_binding::service::evaluation",
                );
                (op::compare::factory::new(run_factory::evaluation(scalar_selection::factory::new(observer.clone()), &observer), observer), words)
            })?;
            suite.run_with::<PredicateReplay<PrefixItem>, _>(Capture::manifest(&root.join("starts_with")), |kit| predicate::<PrefixItem>(&kit))?;
            suite.run_with::<PredicateReplay<InterpretedGlob>, _>(Capture::manifest(&root.join("glob_any")), |kit| predicate::<InterpretedGlob>(&kit))?;
            suite.run_with::<PredicateReplay<GlobCompiler>, _>(Capture::manifest(&root.join("glob_compiled")), |kit| predicate::<GlobCompiler>(&kit))?;
            $(scalar_case!(suite,$case,$variant,Capture::manifest(&root.join(stringify!($directory))))?;)+
            Ok(())
        }
    };
}
scalar_cases!(
    TextReplay(Camel, camel, write),
    TextReplay(Concat, concat, write),
    TextReplay(Kebab, kebab, write),
    TextReplay(Lower, lower, write),
    TextReplay(Pascal, pascal, write),
    TextReplay(Snake, snake, write),
    PredicateReplay(StartsWith, starts_with, bind),
    PredicateReplay(EndsWith, ends_with, bind),
    PredicateReplay(FloatTextGreaterOrEqual, float_text_gte, bind),
    PredicateReplay(NumericGreaterOrEqual, numeric_gte, bind),
    PredicateReplay(IntegerSuccessor, integer_successor, bind),
    PredicateReplay(NaturalLess, natural_lt, bind),
    PredicateReplay(GlobAny, glob_any, bind),
    PredicateReplay(Matches, matches, bind),
);

/// Match the same two historical symbol cells after the predicate and dictionary are ready.
struct CellReplay;
impl<W: InternServicePort, C: CompareServicePort + MatchBindingServicePort + 'static>
    ReplayCase<RecordingKit, (C, W)> for CellReplay
{
    const OPERATION: OperationId = OperationId::new("compare.match-cell");
    type Prepared = (C, Context<W>, Vec<(String, CellWord, BoundComparison)>);
    type Expected = Vec<NamedVerdict>;
    type Output<'a>
        = Vec<(String, bool)>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (service, dictionaries): (C, W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, expected) = prefix_inputs(
            capture,
            <Self as ReplayCase<RecordingKit, (C, W)>>::OPERATION,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut cells = Vec::with_capacity(rows.len());
        for [name, left, right] in rows {
            let id = dictionaries.intern(&mut dictionary, left.as_bytes().into());
            let bound = service
                .bind(Function::StartsWith, right.as_bytes().into())
                .map_err(fixtures::err)?;
            cells.push((name, u64::from(u32::from(id)).into(), bound));
        }
        let context = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: Vec::new(),
        };
        Ok(Preparation {
            prepared: (service, context, cells),
            expected,
        })
    }
    fn run((service, context, cells): &mut Self::Prepared) -> Self::Output<'_> {
        let matcher = service.matcher()(context);
        cells
            .iter()
            .map(|(name, word, bound)| {
                let answer = matcher.matched(CellKind::Symbol, *word, bound);
                (name.clone(), answer == PredicateOutcome::Holds)
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CompareReplay as ReplayCase<RecordingKit, C>>::verify(expected, Ok(actual), checks);
    }
}

/// Resolve the historical predicate as a row, file expression and rejection gate.
struct EvaluationReplay;
impl<W: InternServicePort, C: CompareServicePort + EvaluationBindingServicePort + 'static>
    ReplayCase<RecordingKit, (C, W)> for EvaluationReplay
{
    const OPERATION: OperationId = OperationId::new("compare.evaluate-cell");
    type Prepared = (C, Context<W>, Vec<(String, Scalar)>);
    type Expected = Vec<NamedVerdict>;
    type Output<'a>
        = Result<Vec<(String, bool)>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (service, dictionaries): (C, W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, expected) = prefix_inputs(
            capture,
            <Self as ReplayCase<RecordingKit, (C, W)>>::OPERATION,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut cells = Vec::with_capacity(rows.len());
        for [name, left, right] in rows {
            let id = dictionaries.intern(&mut dictionary, left.as_bytes().into());
            let bound = service
                .bind(Function::StartsWith, right.as_bytes().into())
                .map_err(fixtures::err)?;
            let subject = Scalar::Value(CellKind::Symbol, u64::from(u32::from(id)).into());
            cells.push((
                name,
                Scalar::Test(bound, Box::new(subject), AnswerScope::Shared),
            ));
        }
        let context = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: Vec::new(),
        };
        Ok(Preparation {
            prepared: (service, context, cells),
            expected,
        })
    }
    fn run((service, context, cells): &mut Self::Prepared) -> Self::Output<'_> {
        let columns: &[SourceColumns<TestCursor<'_>>] = &[];
        let flat = flat_eval::factory::new(Off);
        let compiler = compiler(&flat, columns);
        let mut answers = AnswerBank::default();
        cells
            .iter()
            .map(|(name, term)| {
                let mut evaluator = service.evaluation()(context);
                let file = 1_u64.into();
                let value = evaluator.row_machine(&mut answers)(columns)
                    .execute_program(&compiler.compile_value(term), &[])?;
                let holds = PredicateOutcome::from(value) == PredicateOutcome::Holds;
                let accepted = matches!(
                    evaluator.file_rejection(term, file, FileDomain::General),
                    FileDecision::Proceed
                );
                if evaluator.run_file(term, file)? != value || holds != accepted {
                    return Err(OperatorFault::WrongBinding);
                }
                Ok((name.clone(), holds))
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CompareReplay as ReplayCase<RecordingKit, C>>::verify(expected, actual, checks);
    }
}

/// Borrow the same open columns as the scan for the duration of a replay.
pub(super) fn compiler<'a, W, C>(
    worker: &'a W,
    columns: &'a [SourceColumns<C>],
) -> W::Compiler<'a, C>
where
    W: FlatEvalServicePort,
    C: ColumnReadServicePort,
{
    W::Compiler::from((worker, columns))
}
