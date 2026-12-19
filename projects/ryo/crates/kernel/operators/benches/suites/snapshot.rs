//! Restore worker and file snapshots and verify their captured outputs.
use super::prefix::{self, PrefixTarget};
use super::run_driver::WorkerCase;
use crate::fixtures::CapturedTable;
use crate::fixtures::{Oracle, Services};
use crate::run_factory::Work;
use crate::tables::{Store, TestTable};
use crate::{fixtures, run_factory};
use instrumentation::Off;
use ryo_operators::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_operators::snapshot::types::PreparedRestoreFault;
use ryo_operators::{
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    prepare::types::PlanInput, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::Counterexample;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Extract a compiled graph, reconstruct it and check the restored graph's actual rows.
pub(crate) struct SnapshotReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    S: SnapshotServicePort + 'static,
    F: FnOnce(ComponentKit) -> S,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: PrefixTarget,
> ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)> for SnapshotReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (Work<Tree, Words, D>, S);
    type Expected = Oracle;
    type Output<'a> = Result<Result<NodeTable<TestTable>, OperatorFault>, PreparedRestoreFault>;
    fn prepare(
        capture: &Capture,
        kit: ((RecordingKit, Words, (Tree, Bind)), F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let ((kit, dictionaries, (file, bind)), snapshots) = kit;
        let (input, expected) = prefix::prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, ((RecordingKit, Words, (Tree, Bind)), F)>>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let work =
            prefix::compile_prefix(file_tree, dictionaries.clone(), &input, observer.clone())
                .map_err(fixtures::err)?;
        Ok(Preparation {
            prepared: (work, snapshots(observer)),
            expected,
        })
    }
    fn run((work, snapshots): &mut Self::Prepared) -> Self::Output<'_> {
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(snapshot)?;
        prefix::activate_prefix(work);
        Ok(run_factory::execute(work))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(fixtures::err(format!("{fault:?}")))),
        }
    }
}

/// Inputs read from the pre-instrumentation worker.
#[derive(serde::Deserialize)]
pub(super) struct WorkerInput {
    /// Context-specific outcomes returned by the captured syntax renderer.
    #[serde(default)]
    rendered: BTreeMap<String, Vec<Option<String>>>,
    /// Full debug representation written by the original typed call.
    pub(super) call: String,
    /// Contents of the original open source file.
    source: String,
    /// Symbol spellings in original intern order.
    pub(super) symbols: Vec<String>,
    /// Original source tables in argument order.
    pub(super) tables: Vec<CapturedTable>,
}
/// Full returned relation and dictionary from the original worker.
#[derive(serde::Deserialize, Eq, PartialEq)]
pub(crate) struct WorkerAnswer {
    /// All column names in order.
    pub(super) names: Vec<String>,
    /// All physical column kinds in order.
    pub(super) kinds: Vec<String>,
    /// Every row in the original order.
    pub(super) rows: Vec<Vec<u64>>,
    /// Complete output dictionary binding word identities to file-independent spellings.
    pub(super) symbols: BTreeMap<u32, String>,
}

/// Restore, run and observe one actual bound worker call using the selected recorder.
pub(crate) struct HistoricalWorkerReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(T::Observer, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: WorkerCase,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for HistoricalWorkerReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = Work<Tree, Words, D>;
    type Expected = WorkerAnswer;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a Dictionary), OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let expected_calls = T::CALLS.get();
        if capture.operation_count(T::OPERATION)? != expected_calls {
            return Err(fixtures::err(
                "unexpected operation count for the captured worker invocation",
            ));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if expected.rows.is_empty()
            || expected.names.len() != expected.kinds.len()
            || expected
                .rows
                .iter()
                .any(|row| row.len() != expected.names.len())
        {
            return Err(fixtures::err(
                "historical worker answer must contain complete, nonempty rows",
            ));
        }
        let catalog = run_factory::operator_catalog(Off);
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| catalog.name(call) == T::KIND)
            .ok_or_else(|| fixtures::err("missing original worker call"))?;
        // A base relation has no upstream query steps, but opens its provider table directly.
        let table_count = if T::KIND == OperatorName::Base {
            1
        } else {
            catalog.inputs(&call).0.len()
        };
        if format!("{call:?}") != input.call || input.tables.len() != table_count {
            return Err(fixtures::err(
                "typed call or its input count differs from the original capture",
            ));
        }
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        for (id, word) in input.symbols.iter().enumerate() {
            if u32::from(dictionaries.intern(&mut dictionary, word.as_bytes().into()))
                != u32::try_from(id).map_err(fixtures::err)?
            {
                return Err(fixtures::err(
                    "captured dictionaries must preserve word identity",
                ));
            }
        }
        let mut shapes = Vec::new();
        let mut tables = Vec::new();
        for table in input.tables {
            let (shape, data) =
                fixtures::source(&table.columns, &table.names, &table.kinds, table.rows)?;
            shapes.push(shape);
            tables.push(data);
        }
        if let OperatorCall::Worklist(arguments) = &call {
            let output = catalog
                .shape(&call, &shapes.iter().collect::<Vec<_>>())
                .map_err(fixtures::err)?;
            super::run_driver::check_worklist(
                &run_factory::worklist(Off),
                &run_factory::paired_columns(Off),
                arguments,
                &shapes,
                &tables,
                &output,
                &expected.rows,
            )?;
        }
        let count = u32::try_from(tables.len()).map_err(fixtures::err)?;
        let sources = (0..count)
            .map(|id| PlanInput::Relation(id.into()))
            .collect::<Vec<_>>();
        let observer = T::observer(kit);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let projection = T::SEED_CLOSURE.then(seed_projection);
        let root = (&call, sources.as_slice());
        let join_sources = [PlanInput::Relation(0.into()), PlanInput::Node(0.into())];
        let steps: &[_] = if let Some(select) = &projection {
            &[root, (select, join_sources.as_slice())]
        } else {
            &[root]
        };
        let mut prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            steps,
            &shapes,
            tables,
            observer,
            dictionary,
        )
        .map_err(fixtures::err)?;
        prepared.context.bytes = input.source.into_bytes();
        prepared.context.rendered = input.rendered;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state).map(|table| (table, &state.context.dictionary))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-table-and-dictionary",
            actual
                .map_err(fixtures::err)
                .and_then(|(table, dictionary)| {
                    let NodeTable::Materialized(table) = table else {
                        return Err(fixtures::err("expected a materialized worker output"));
                    };
                    if !table.names().eq(expected.names.iter().map(String::as_str))
                        || table.rows_as_words() != expected.rows
                    {
                        return Err(fixtures::err(
                            "column names or returned row words differ from the historical answer",
                        ));
                    }
                    let reader = table.reader();
                    for (ordinal, kind) in expected.kinds.iter().enumerate() {
                        let index = u32::try_from(ordinal).map_err(fixtures::err)?;
                        if format!("{:?}", reader.kind(index.into())) != *kind {
                            return Err(fixtures::err("returned column kinds differ"));
                        }
                    }
                    let count = u64::from(TextCount::from(dictionary));
                    if count != u64::try_from(expected.symbols.len()).map_err(fixtures::err)?
                        || expected.symbols.iter().any(|(&index, spelling)| {
                            u64::from(index) >= count
                                || <&[u8]>::from(TextBytes::from(&dictionary[index.into()]))
                                    != spelling.as_bytes()
                        })
                    {
                        return Err(fixtures::err(
                            "decoded output dictionary differs from the historical answer",
                        ));
                    }
                    Ok(())
                }),
        );
    }
}

/// The captured edge table has exactly one row per parent in traversal order.
/// Drive from those same rows so the frozen full closure remains the exact oracle.
fn seed_projection() -> OperatorCall {
    let alias = |text: &str| SourceAlias::Written(text.to_owned().into());
    let column = |source, field: &str| {
        PlanExpression::Column(ExpressionColumn {
            alias: alias(source),
            column: field.to_owned().into(),
        })
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: alias("driver"),
                step: 0.into(),
            },
            SelectSource {
                alias: alias("reach"),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: "parent".to_owned().into(),
                    value: column("driver", "parent"),
                },
                SelectItem {
                    name: "child".to_owned().into(),
                    value: column("reach", "child"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(column("driver", "parent")),
                right: Box::new(column("reach", "parent")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

impl<Owner: ?Sized> Counterexample<Owner> for WorkerAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Some(cell) = self.rows.first_mut().and_then(|row| row.last_mut()) {
            <u64 as Counterexample<Owner>>::change(cell)?;
        } else {
            <Vec<String> as Counterexample<Owner>>::change(&mut self.names)?;
        }
        Ok(())
    }
}

/// Original source and two element boundaries from the file-worker case.
#[derive(serde::Deserialize)]
struct FileInput {
    /// Source containing CRLF, a multibyte character and CR.
    source: String,
    /// Start byte of the token.
    start: u32,
    /// Exclusive end of the token.
    end: u32,
    /// Decoded token payload.
    decoded: String,
    /// Exclusive end of the root.
    root_end: u32,
    /// Distinct fallback values that expose accidental provider reads.
    supplied: [u64; 9],
}

/// Measure native projection independently of graph preparation and base execution.
pub(crate) struct PlacesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PlacesReplay
{
    const OPERATION: OperationId = OperationId::new("run.native-places");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (mut storage, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )? != 1
        {
            return Err(fixtures::err("expected one native projection"));
        }
        let file: FileInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let shape = Shape::from(
            (0..file.supplied.len())
                .map(|number| ShapeColumn {
                    name: format!("column{number}").into(),
                    kind: CellKind::Number,
                })
                .collect::<Vec<_>>(),
        );
        let fallback = TestTable::from_rows(&shape, &[&file.supplied]);
        let tree = TreeInput {
            relation: 0.into(),
            catalog: Relation::SyntaxTree,
            slot: 0.into(),
            form: TreeForm::Places,
            columns: &[],
        };
        {
            let writer = storage.writer(2.into());
            writer.enter_node(0.into(), 0.into(), 0.into());
            writer.decoded_token(
                1.into(),
                1.into(),
                file.start.into(),
                file.end.into(),
                file.decoded.as_str().into(),
            );
            writer.leave_node(file.root_end.into());
            let _root = writer.finished();
        }
        let observer =
            kit.at_point("ryo_operators::run::concepts::native_tables::service::materialize");
        let services = bind(observer.clone(), &storage, dictionaries.clone());
        let file_tree = (storage, services);
        let mut prepared = fixtures::restore_graph_bound(
            file_tree,
            dictionaries.clone(),
            &[(&OperatorCall::Base(0.into()), &[PlanInput::Tree(tree)])],
            &[shape],
            vec![fallback],
            observer,
        )
        .map_err(fixtures::err)?;
        prepared.context.bytes = file.source.into_bytes();
        prepared.input.extent = NativeExtent::Whole;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
