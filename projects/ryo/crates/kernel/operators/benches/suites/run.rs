//! Construct a worker driver with its installed kernel and stop services.
use instrumentation::Off;
/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    let kernels = builder::kernels(Off);
    let stops = ryo_operators::StopsService::new(Off);
    bencher.bench_local(|| {
        crate::suites::repeat(size, || {
            ryo_operators::RunService::new(
                std::hint::black_box(kernels.clone()),
                stops.clone(),
                Off,
            )
        });
    });
}

/// Evaluate the actual projected file rows and release the previous frame.
pub(crate) fn run_project(bencher: divan::Bencher<'_, '_>, size: u32) {
    crate::kernels::measure(bencher, size, ryo_operators::OperatorName::Project);
}
/// Cover the excluded-file seam on two actual input partitions.
pub(crate) fn run_as_of_excluding(bencher: divan::Bencher<'_, '_>, size: u32) {
    use ryo_operators::{self as ops, Run as _};
    let mut work = crate::suites::checked(
        crate::test_operations::workload(ops::OperatorName::AsOf, size, Off),
        "as-of operands bind",
    );
    bencher.bench_local(|| {
        crate::suites::checked(
            work.driver.as_of_excluding(
                &work.plan,
                work.node,
                &[1.into()],
                &mut work.worker,
                &mut work.input,
                &mut work.context,
            ),
            "excluded-file as-of",
        );
        drop(std::hint::black_box(ops::run::service::table(
            &work.worker,
            work.node,
        )));
        ops::run::service::ended(&mut work.worker);
    });
}

use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct UnionReplay;
impl<I: Instruments> ReplayCase<I> for UnionReplay {
    const OPERATION: OperationId = OperationId::new("union");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit, false, <Self as ReplayCase<I>>::OPERATION)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Restore the materialized inputs of one bound projection or union and isolate its item.
pub(crate) struct BoundItemReplay<const PROJECT: bool>;
impl<const PROJECT: bool> ReplayCase<ryo_replay::RecordingKit> for BoundItemReplay<PROJECT> {
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "item.project"
    } else {
        "item.union"
    });
    type Prepared = builder::Work<ryo_replay::ComponentKit>;
    type Expected = crate::suites::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit.component(), PROJECT, Self::OPERATION)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Reuse the aggregate case's restored inputs and independent output oracle while timing only its item.
pub(crate) trait PhysicalItem: ReplayCase<ryo_replay::ComponentKit> {
    /// Individually runnable operation for the private owning source.
    const ITEM: OperationId;
}
impl PhysicalItem for crate::kernels::BandReplay {
    const ITEM: OperationId = OperationId::new("item.select");
}
impl PhysicalItem for crate::kernels::AxisReplay {
    const ITEM: OperationId = OperationId::new("item.axis");
}
impl PhysicalItem for crate::kernels::CaptureReplay {
    const ITEM: OperationId = OperationId::new("item.capture");
}
impl PhysicalItem for crate::kernels::AntijoinReplay {
    const ITEM: OperationId = OperationId::new("item.antijoin");
}

/// Run the measured production body below the regular kernel dispatch.
pub(crate) struct IsolatedReplay<T>(std::marker::PhantomData<T>);
impl<T: PhysicalItem> ReplayCase<ryo_replay::RecordingKit> for IsolatedReplay<T> {
    const OPERATION: OperationId = T::ITEM;
    type Prepared = T::Prepared;
    type Expected = T::Expected;
    type Output<'a>
        = T::Output<'a>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        T::prepare(capture, kit.component())
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        T::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        T::verify(expected, actual, checks);
    }
}

/// Typed selection of one kernel call preserved by the historical worker capture.
pub(crate) trait WorkerCase {
    /// Operation selected by the replay CLI.
    const OPERATION: OperationId;
    /// Real registered operator whose arguments must match the historical invocation.
    const KIND: op::OperatorName;
}

/// Inputs read from the pre-instrumentation worker.
#[derive(serde::Deserialize)]
struct WorkerInput {
    /// Full debug representation written by the original typed call.
    call: String,
    /// Contents of the original open source file.
    source: String,
    /// Symbol spellings in original intern order.
    symbols: Vec<String>,
    /// Original source tables in argument order.
    tables: Vec<crate::suites::CapturedTable>,
}
/// Full returned relation and dictionary from the original worker.
#[derive(serde::Deserialize)]
pub(crate) struct WorkerAnswer {
    /// All column names in order.
    names: Vec<String>,
    /// All physical column kinds in order.
    kinds: Vec<String>,
    /// Every row in the original order.
    rows: Vec<Vec<u64>>,
    /// Complete output dictionary binding word identities to file-independent spellings.
    symbols: std::collections::BTreeMap<u32, String>,
}

/// Restore, run and observe one actual bound worker call using the component recorder.
pub(crate) struct HistoricalWorkerReplay<T>(std::marker::PhantomData<T>);
impl<T: WorkerCase> ReplayCase<ryo_replay::RecordingKit> for HistoricalWorkerReplay<T> {
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = builder::Work<ryo_replay::ComponentKit>;
    type Expected = WorkerAnswer;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a ryo_symbols::Dictionary), op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use crate::suites::err;
        use op::OperatorCatalog as _;
        use ryo_symbols::Intern as _;
        if capture.operation_count(T::OPERATION)? != 1 {
            return Err(err("expected one historical worker invocation"));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?;
        if expected.rows.is_empty()
            || expected.names.len() != expected.kinds.len()
            || expected
                .rows
                .iter()
                .any(|row| row.len() != expected.names.len())
        {
            return Err(err(
                "historical worker answer must contain complete, nonempty rows",
            ));
        }
        let catalog = op::OperatorCatalogService::new(Off);
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| catalog.name(call) == T::KIND)
            .ok_or_else(|| err("missing original worker call"))?;
        // A base relation has no upstream query steps, but opens its provider table directly.
        let table_count = if T::KIND == op::OperatorName::Base {
            1
        } else {
            catalog.inputs(&call).0.len()
        };
        if format!("{call:?}") != input.call || input.tables.len() != table_count {
            return Err(err(
                "typed call or its input count differs from the original capture",
            ));
        }
        let mut dictionary =
            ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
        for (id, word) in input.symbols.iter().enumerate() {
            if u32::from(dictionary.intern(word.as_bytes().into()))
                != u32::try_from(id).map_err(err)?
            {
                return Err(err("captured dictionaries must preserve word identity"));
            }
        }
        let mut shapes = Vec::new();
        let mut tables = Vec::new();
        for table in input.tables {
            let (shape, data) =
                crate::suites::source(&table.columns, &table.names, &table.kinds, table.rows)?;
            shapes.push(shape);
            tables.push(data);
        }
        let count = u32::try_from(tables.len()).map_err(err)?;
        let sources = (0..count)
            .map(|id| op::PlanInput::Relation(id.into()))
            .collect::<Vec<_>>();
        let mut prepared = builder::using_dictionary(
            &[(&call, &sources)],
            &shapes,
            tables,
            kit.component(),
            dictionary,
        )
        .map_err(err)?;
        prepared.context.bytes = input.source.into_bytes();
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state).map(|table| (table, &state.context.dictionary))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use crate::suites::err;
        use ryo_symbols::Lookup as _;
        use ryo_table::StoredRead as _;
        checks.check(
            "ordered-table-and-dictionary",
            actual.map_err(err).and_then(|(table, dictionary)| {
                let NodeTable::Materialized(table) = table else {
                    return Err(err("expected a materialized worker output"));
                };
                if !table.names().eq(expected.names.iter().map(String::as_str))
                    || table.rows_as_words() != expected.rows
                {
                    return Err(err(
                        "column names or returned row words differ from the historical answer",
                    ));
                }
                let reader = table.reader();
                for (ordinal, kind) in expected.kinds.iter().enumerate() {
                    let index = u32::try_from(ordinal).map_err(err)?;
                    if format!("{:?}", reader.kind(index.into())) != *kind {
                        return Err(err("returned column kinds differ"));
                    }
                }
                let count = u64::from(dictionary.count());
                if count != u64::try_from(expected.symbols.len()).map_err(err)?
                    || expected.symbols.iter().any(|(&index, spelling)| {
                        u64::from(index) >= count
                            || <&[u8]>::from(dictionary.text(index.into())) != spelling.as_bytes()
                    })
                {
                    return Err(err(
                        "decoded output dictionary differs from the historical answer",
                    ));
                }
                Ok(())
            }),
        );
    }
}

/// Register each selectable native operation with its own checked historical capture.
pub(crate) fn historical_worker_replays(
    suite: &mut ryo_replay::Suite,
    directory: &std::path::Path,
) -> Result<(), ReplayError> {
    macro_rules! worker_case {
        ($case:ident, $kind:ident, $operation:literal, $capture:literal) => {
            struct $case;
            impl WorkerCase for $case {
                const OPERATION: OperationId = OperationId::new($operation);
                const KIND: op::OperatorName = op::OperatorName::$kind;
            }
            suite.run::<HistoricalWorkerReplay<$case>>(&Capture::manifest(
                &directory.join($capture),
            ))?;
        };
    }
    worker_case!(ExtendReplay, Extend, "item.extend", "extend");
    worker_case!(OrderReplay, Order, "item.order", "order");
    worker_case!(
        SpanBetweenReplay,
        SpanBetween,
        "item.span-between",
        "span-between"
    );
    worker_case!(
        SpanBoundsReplay,
        SpanBounds,
        "item.span-bounds",
        "span-bounds"
    );
    worker_case!(ReplaceReplay, Replace, "item.replace", "replace");
    worker_case!(
        GroupCountReplay,
        GroupCount,
        "item.group-count",
        "group-count"
    );
    worker_case!(
        GroupOrdinalReplay,
        GroupOrdinal,
        "item.group-ordinal",
        "group-ordinal"
    );
    worker_case!(
        GroupDigestReplay,
        GroupDigest,
        "item.group-digest",
        "group-digest"
    );
    worker_case!(PrefixesReplay, Prefixes, "item.prefixes", "prefixes");
    worker_case!(WordsReplay, Words, "item.words", "words");
    worker_case!(RankReplay, Rank, "item.rank", "rank");
    worker_case!(
        SourceMatchesReplay,
        SourceMatches,
        "item.source-matches",
        "source-matches"
    );
    worker_case!(
        FitsRenderedReplay,
        FitsRendered,
        "item.fits-rendered",
        "fits-rendered"
    );
    worker_case!(GroupMinReplay, GroupMin, "item.group-min", "group-min");
    worker_case!(GroupMaxReplay, GroupMax, "item.group-max", "group-max");
    worker_case!(
        DifferenceReplay,
        Difference,
        "item.difference",
        "difference"
    );
    worker_case!(
        IntersectionReplay,
        Intersection,
        "item.intersection",
        "intersection"
    );
    worker_case!(AsOfReplay, AsOf, "item.as-of", "as-of");
    worker_case!(
        OrderedMatchReplay,
        OrderedMatch,
        "item.ordered-match",
        "ordered-match"
    );
    worker_case!(RowsReplay, Rows, "item.rows", "rows");
    worker_case!(ClosureReplay, Closure, "item.closure", "closure");
    worker_case!(CyclesReplay, Cycles, "item.cycles", "cycles");
    worker_case!(FollowReplay, Follow, "item.follow", "follow");
    worker_case!(
        OrderedDfsReplay,
        OrderedDfs,
        "item.ordered-dfs",
        "ordered-dfs"
    );
    worker_case!(WorklistReplay, Worklist, "item.worklist", "worklist");
    worker_case!(
        SubtreeClassReplay,
        SubtreeClass,
        "item.subtree-class",
        "subtree-class"
    );
    worker_case!(BaseReplay, Base, "item.base", "base");
    Ok(())
}
