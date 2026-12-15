//! Price literal binding, alternative globs, and evaluation of a prebound predicate.
use divan::Bencher;
use instrumentation::Off;
use ryo_operators::{CompareService, CompareServicePort as _, Function, compare::service::holds};
use std::hint::black_box;

/// Construct a scalar comparison service with instrumentation off.
pub(crate) fn compare_new(bencher: Bencher<'_, '_>, size: u32) {
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            CompareService::new(ryo_operators::FunctionItems::all(), black_box(Off))
        });
    });
}
/// Compile the authored regular expression.
pub(crate) fn compare_bind(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            crate::fixtures::checked(
                service.bind(
                    Function::Matches,
                    black_box(br"(?i)noqa:\s*E722".as_slice()).into(),
                ),
                "registered expression binds",
            )
        });
    });
}
/// Bind two alternative file patterns.
pub(crate) fn compare_bind_globs(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    bencher.bench_local(|| {
        crate::fixtures::repeat(size, || {
            crate::fixtures::checked(
                service.bind_globs(black_box(&patterns)),
                "registered path globs bind",
            )
        });
    });
}
/// Evaluate alternating paths against prebound patterns.
pub(crate) fn compare_holds(bencher: Bencher<'_, '_>, size: u32) {
    let service = CompareService::new(ryo_operators::FunctionItems::all(), Off);
    let patterns = [
        "django/{db,utils}/**".to_owned().into(),
        "*/tests/*.py".to_owned().into(),
    ];
    let bound =
        crate::fixtures::checked(service.bind_globs(&patterns), "registered path globs bind");
    let paths = [
        b"django/db/models/query.py".as_slice(),
        b"django/contrib/admin/__init__.py".as_slice(),
    ];
    bencher.bench_local(|| {
        for (text, _) in paths.iter().cycle().zip(0..size) {
            let _answer = black_box(holds(black_box(&bound), black_box(*text).into()));
        }
    });
}

use instrumentation::Instruments;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// The original affix contract's positive and negative cases, priced against build 139.
pub(crate) struct CompareReplay;

/// A scalar verdict has a stable check name even when its answer changes.
#[derive(Eq, PartialEq)]
pub(crate) struct NamedVerdict {
    /// Original comparison label.
    name: String,
    /// Independently recorded answer.
    holds: bool,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for NamedVerdict {
    fn change(&mut self) -> Result<(), ReplayError> {
        self.holds = !self.holds;
        Ok(())
    }
}

/// Decode the independent answers and raw operands for either phase of the scalar capture.
fn prefix_inputs(
    capture: &Capture,
    operation: OperationId,
) -> Result<(Vec<[String; 3]>, Vec<NamedVerdict>), ReplayError> {
    let rows: Vec<[String; 3]> =
        serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
    let expected = std::str::from_utf8(capture.file("expected.capture")?)
        .map_err(err)?
        .lines()
        .map(|line| {
            let (name, result) = line
                .split_once('\t')
                .ok_or_else(|| err("bad original scalar answer"))?;
            Ok(NamedVerdict {
                name: name.to_owned(),
                holds: result.parse::<bool>().map_err(err)?,
            })
        })
        .collect::<Result<Vec<_>, ReplayError>>()?;
    if u64::try_from(rows.len()).map_err(err)? != capture.operation_count(operation)?
        || expected.len() != rows.len()
    {
        return Err(err("original scalar case count differs"));
    }
    Ok((rows, expected))
}

impl<I: Instruments> ReplayCase<I> for CompareReplay {
    const OPERATION: OperationId = OperationId::new("compare-prefix");
    type Prepared = (CompareService<I>, Vec<[String; 3]>);
    type Expected = Vec<NamedVerdict>;
    type Output<'a>
        = Result<Vec<(String, bool)>, ryo_operators::OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, expected) = prefix_inputs(capture, <Self as ReplayCase<I>>::OPERATION)?;
        Ok(Preparation {
            prepared: (
                CompareService::new(ryo_operators::FunctionItems::all(), kit),
                rows,
            ),
            expected,
        })
    }
    fn run((service, rows): &mut Self::Prepared) -> Self::Output<'_> {
        rows.iter()
            .map(|[name, left, right]| {
                let bound = service.bind(Function::StartsWith, right.as_bytes().into())?;
                Ok((
                    name.clone(),
                    holds(&bound, left.as_bytes().into()) == ryo_operators::PredicateOutcome::Holds,
                ))
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Err(fault) => checks.check("bind-original-prefixes", Err(err(fault))),
            Ok(rows) => {
                checks.check(
                    "original-answer-count",
                    if rows.len() == expected.len() {
                        Ok(())
                    } else {
                        Err(err("scalar result length differs"))
                    },
                );
                for (want, got) in expected.iter().zip(rows) {
                    checks.check(
                        &want.name,
                        if want.name == got.0 && want.holds == got.1 {
                            Ok(())
                        } else {
                            Err(err("answer differs from the original executor"))
                        },
                    );
                }
            }
        }
    }
}

use crate::{builder, fixtures::err, tables::TestTable};
use ryo_operators as op;
use ryo_replay::{ComponentKit, RecordingKit, Suite};
use std::{marker::PhantomData, path::Path};

/// Typed selection shared by the capture, oracle and production caller.
trait ScalarCase {
    /// Closed compiler identifier supplied to the production port.
    const FUNCTION: Function;
    /// Independent replay selector.
    const OPERATION: OperationId;
    /// A nested production service selected independently from its scalar operation.
    const POINT: Option<&'static str> = None;
}

/// Price interpreted pattern preparation and check both Unicode subjects.
struct InterpretedGlob;
impl ScalarCase for InterpretedGlob {
    const FUNCTION: Function = Function::GlobAny;
    const OPERATION: OperationId = OperationId::new("compare.interpreted-glob");
    const POINT: Option<&'static str> =
        Some("ryo_operators::compare::concepts::glob_pattern::service::prepare_pattern");
}

/// Price compiled brace alternatives against independent historical verdicts.
struct GlobCompiler;
impl ScalarCase for GlobCompiler {
    const FUNCTION: Function = Function::GlobAny;
    const OPERATION: OperationId = OperationId::new("compare.compile-globs");
    const POINT: Option<&'static str> =
        Some("ryo_operators::compare::concepts::glob_matching::service::compile_globs");
}

/// One binding and the subjects on which its result must be correct.
#[derive(serde::Deserialize)]
struct PredicateInput {
    /// Constant right operand.
    right: String,
    /// Subjects evaluated against the completed binding.
    subjects: Vec<String>,
}

/// Bind once with the selected kit. Evaluate the resulting predicate on independent subject spellings.
struct PredicateReplay<T>(PhantomData<T>);
impl<T: ScalarCase> ReplayCase<RecordingKit> for PredicateReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (CompareService<ComponentKit>, PredicateInput);
    type Expected = Vec<bool>;
    type Output<'a> = Result<Vec<bool>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input: PredicateInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected: Vec<bool> =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?;
        if input.subjects.is_empty() || input.subjects.len() != expected.len() {
            return Err(err(
                "every captured scalar subject needs an expected verdict",
            ));
        }
        Ok(Preparation {
            prepared: (
                CompareService::new(
                    ryo_operators::FunctionItems::all(),
                    T::POINT.map_or_else(|| kit.component(), |point| kit.at_point(point)),
                ),
                input,
            ),
            expected,
        })
    }
    fn run((service, input): &mut Self::Prepared) -> Self::Output<'_> {
        let bound = service.bind(T::FUNCTION, input.right.as_bytes().into())?;
        Ok(input
            .subjects
            .iter()
            .map(|value| holds(&bound, value.as_bytes().into()) == op::PredicateOutcome::Holds)
            .collect())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "bound-verdicts",
            actual.map_err(err).and_then(|actual| {
                if &actual == expected {
                    Ok(())
                } else {
                    Err(err(format!("expected {expected:?}, got {actual:?}")))
                }
            }),
        );
    }
}

use crate::projection::ProjectionKit;
/// Restore one real select projection on materialized symbol columns so the kernel calls its text writer.
struct TextReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ProjectionKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: ScalarCase,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for TextReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        builder::Work<ProjectionKit, Tree, Words, Prefix>,
        ProjectionKit,
    );
    type Expected = String;
    type Output<'a> = (
        Result<
            (
                op::NodeTable<TestTable>,
                &'a ryo_symbols::intern::types::Dictionary,
            ),
            op::OperatorFault,
        >,
        &'a ProjectionKit,
    );
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let operands: Vec<String> =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected: String =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?;
        let mut dictionary =
            dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        let mut columns = Vec::new();
        let mut row = Vec::new();
        let mut arguments = Vec::new();
        for (index, operand) in operands.iter().enumerate() {
            let name: ryo_table::table::types::ColumnName = format!("operand{index}").into();
            columns.push(ryo_table::table::types::ShapeColumn {
                name: name.clone(),
                kind: ryo_table::table::types::CellKind::Symbol,
            });
            row.push(u64::from(u32::from(
                dictionaries.intern(&mut dictionary, operand.as_bytes().into()),
            )));
            arguments.push(op::PlanExpression::Column(op::ExpressionColumn {
                alias: op::SourceAlias::Unwritten,
                column: name,
            }));
        }
        let shape = ryo_table::table::schema::Shape::from(columns);
        let table = TestTable::from_rows(&shape, &[&row]);
        let call = op::OperatorCall::Select(op::SelectArguments {
            sources: vec![op::SelectSource {
                step: 0.into(),
                alias: op::SourceAlias::Unwritten,
            }],
            columns: op::SelectedColumns::Items(
                vec![op::SelectItem {
                    value: op::PlanExpression::Call(op::FunctionCall {
                        function: T::FUNCTION,
                        arguments,
                    }),
                    name: "answer".to_owned().into(),
                }]
                .into(),
            ),
            condition: op::RowCondition::Every,
            probe: op::ProbeMark::Unmarked,
            count: op::CountMark::Unmarked,
        });
        let observer = ProjectionKit::new(&kit);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        let prepared = builder::using_dictionary_bound(
            file_tree,
            dictionaries.clone(),
            &[(&call, &[op::PlanInput::Supplied(0.into())])],
            &[shape],
            vec![table],
            observer.clone(),
            dictionary,
        )
        .map_err(err)?;
        Ok(Preparation {
            prepared: (prepared, observer),
            expected,
        })
    }
    fn run((state, observer): &mut Self::Prepared) -> Self::Output<'_> {
        observer.begin_run();
        (
            builder::execute(state).map(|table| (table, &state.context.dictionary)),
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
            actual.map_err(err).and_then(|(output, dictionary)| {
                let op::NodeTable::Materialized(table) = output else {
                    return Err(err("missing scalar output"));
                };
                let rows = table.rows_as_words();
                let [row] = rows.as_slice() else {
                    return Err(err("expected exactly one scalar output row"));
                };
                let [word] = row.as_slice() else {
                    return Err(err("expected exactly one scalar output column"));
                };
                let value = u32::try_from(*word).map_err(err)?;
                if u64::from(value)
                    >= u64::from(ryo_symbols::lookup::types::TextCount::from(dictionary))
                {
                    return Err(err("scalar returned an unknown symbol"));
                }
                let spelling: &[u8] =
                    ryo_symbols::lookup::types::TextBytes::from(&dictionary[value.into()]).into();
                if table.names().eq(["answer"]) && spelling == expected.as_bytes() {
                    Ok(())
                } else {
                    Err(err(format!(
                        "expected {expected:?}, decoded {:?}",
                        String::from_utf8_lossy(spelling)
                    )))
                }
            }),
        );
    }
}

/// Each selected operation has a distinct typed case and digest-pinned input/output.
/// Select the fixture storage for projections and keep pure predicates independent.
macro_rules! scalar_case {
    ($suite:ident,TextReplay,$case:ident,$manifest:expr) => {
        $suite.run_with::<TextReplay<$case>, _>($manifest, |kit| {
            crate::fixtures::bind_scan(crate::builder::empty_tree(), kit, crate::builder::prefix)
        })
    };
    ($suite:ident,PredicateReplay,$case:ident,$manifest:expr) => {
        $suite.run::<PredicateReplay<$case>>($manifest)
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
            suite.run_with::<CellReplay,_>(&Capture::manifest(&root.join("affix")), crate::fixtures::bind_words)?;
            suite.run::<PredicateReplay<InterpretedGlob>>(Capture::manifest(&root.join("glob_any")))?;
            suite.run::<PredicateReplay<GlobCompiler>>(Capture::manifest(&root.join("glob_compiled")))?;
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
impl<W: ryo_symbols::intern::interface::InternServicePort>
    ReplayCase<RecordingKit, (RecordingKit, W)> for CellReplay
{
    const OPERATION: OperationId = OperationId::new("compare.match-cell");
    type Prepared = (
        CompareService<ComponentKit>,
        builder::Context<W>,
        Vec<(
            String,
            ryo_table::table::types::CellWord,
            op::BoundComparison,
        )>,
    );
    type Expected = Vec<NamedVerdict>;
    type Output<'a>
        = Vec<(String, bool)>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries): (RecordingKit, W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, expected) = prefix_inputs(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, W)>>::OPERATION,
        )?;
        let mut dictionary =
            dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        let kit = kit.at_batch_point(
            "ryo_operators::compare::concepts::scalar_evaluation::service::matched",
        );
        let service = CompareService::new(op::FunctionItems::all(), kit);
        let mut cells = Vec::with_capacity(rows.len());
        for [name, left, right] in rows {
            let id = dictionaries.intern(&mut dictionary, left.as_bytes().into());
            let bound = service
                .bind(Function::StartsWith, right.as_bytes().into())
                .map_err(err)?;
            cells.push((name, u64::from(u32::from(id)).into(), bound));
        }
        let context = builder::Context {
            dictionaries,
            dictionary,
            rendered: std::collections::BTreeMap::new(),
            bytes: Vec::new(),
        };
        Ok(Preparation {
            prepared: (service, context, cells),
            expected,
        })
    }
    fn run((service, context, cells): &mut Self::Prepared) -> Self::Output<'_> {
        use op::{
            match_binding::interface::MatchBindingServicePort as _,
            scalar_match::interface::ScalarMatchServicePort as _,
        };
        let matcher = service.matcher(context);
        cells
            .iter()
            .map(|(name, word, bound)| {
                let answer =
                    matcher.matched(ryo_table::table::types::CellKind::Symbol, *word, bound);
                (name.clone(), answer == op::PredicateOutcome::Holds)
            })
            .collect()
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <CompareReplay as ReplayCase<Off>>::verify(expected, Ok(actual), checks);
    }
}
