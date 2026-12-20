//! Opening a per-file lending worker across a captured corpus with full scan oracle checks.
use super::scan::{self, ScanReplay, ScanSetup};
use crate::fake_store::{self, Store};
use crate::{corpus, graph, screening, worker, workers};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_engine::answers;
use ryo_engine::completeness;
use ryo_engine::demand;
use ryo_engine::file_lend;
use ryo_engine::file_lend::interface::FileLendServicePort;
use ryo_engine::scan::concepts::crossing_origins;
use ryo_engine::scan::concepts::evaluation;
use ryo_engine::scan::concepts::fact_access::{self, interface::FactAccessServicePort};
use ryo_engine::scan::concepts::file_inputs;
use ryo_engine::scan::concepts::file_relations;
use ryo_engine::scan::concepts::file_relations::interface::FileRelationsServicePort;
use ryo_engine::scan::concepts::file_relations::types::ExtentBounds;
use ryo_engine::scan::concepts::outcomes;
use ryo_engine::scan::concepts::rule_dispatch;
use ryo_engine::scan::concepts::rule_eval;
use ryo_engine::scan::concepts::screening_pass;
use ryo_engine::scan::concepts::upfront_fill;
use ryo_engine::scan::concepts::word_projection;
use ryo_language::author::types::{ByteSlice, Bytes, SyntaxCompleteness, ToolMessage};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as LanguageCatalogFill, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FactAnswer, FileColumn, FileCompleteness, FileRelation, FileRows, FillCompleteness, FillExtent,
    FillerSentence, NamedRequest, PartialOrigin, PartialRows,
};
use ryo_language::{RenderOutcome, RenderRequest};
use ryo_operators::prepare::types::Demand;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::Missing;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::{interface::InternServicePort, types::Dictionary};
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{CellKind, CellWord, Count};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::tree_read::types::FileColumns;
use ryo_tree::trees::interface::TreesServicePort as _;

/// Sample named relation schema exercised during `FileLendReplay` and `FileVisitReplay`.
pub(super) static NAMED_SCHEMA: FileRelation = FileRelation {
    name: NameRef::literal("bench.named"),
    columns: &[FileColumn {
        name: NameRef::literal("file"),
        kind: CellKind::File,
    }],
};

/// Zero-sized empty [`ExtentBounds`] for file 0 contract checks.
pub(super) fn zero_extent() -> ExtentBounds {
    ExtentBounds {
        home: FileId::from(0_u32),
        elements: Count::from(0_usize),
        bytes: Count::from(0_usize),
    }
}

/// Checks a predicate and converts `false` into a descriptive [`ReplayError`].
pub(super) fn expect_replay(cond: bool, msg: &'static str) -> Result<(), ReplayError> {
    cond.then_some(()).ok_or_else(|| ReplayError::new(msg))
}

/// Minimal authentic `FileFactsServicePort` double backing `FactAccessServicePort` and `NamedReadServicePort`.
pub(super) struct VisitSampleFacts;

/// Writer adapter pairing `VisitSampleFacts` with a mutable sink or sink slice.
pub(super) struct VisitFactSink<'a, W>(&'a mut VisitSampleFacts, W);

impl<'a, W> From<(&'a mut VisitSampleFacts, W)> for VisitFactSink<'a, W> {
    fn from((facts, sink): (&'a mut VisitSampleFacts, W)) -> Self {
        Self(facts, sink)
    }
}

impl<T: TableFillServicePort> LanguageCatalogFill for VisitFactSink<'_, &mut T> {
    fn fill(self, _: Relation, _: &Demand, _: &mut Dictionary) -> FactAnswer {
        let completeness = self.0.completeness();
        if completeness.syntax == SyntaxCompleteness::Complete
            && completeness.lexical == SyntaxCompleteness::Complete
        {
            FactAnswer::Answered(FillExtent::Whole)
        } else {
            FactAnswer::Partial(PartialRows {
                origin: PartialOrigin::Unspecified,
                cause: FillerSentence::from("incomplete".to_owned()),
                missing: Missing::Any,
            })
        }
    }
}

impl<T: TableFillServicePort> NamedFillServicePort for VisitFactSink<'_, &mut [&mut T]> {
    fn named(
        self,
        _: NamedRequest<'_, '_>,
    ) -> ryo_language::connection::concepts::facts::types::NamedFillOutcomes {
        let status = match self.0.fills_are_complete() {
            FillCompleteness::Complete => FileRows::Complete,
            FillCompleteness::Incomplete => {
                FileRows::Partial(ToolMessage::from("incomplete".to_owned()))
            }
        };
        for sink in self.1 {
            let mut col = sink.take();
            col.push(CellWord::from(0_u64));
            sink.column(col);
        }
        ryo_language::connection::concepts::facts::types::NamedFillOutcomes(vec![Ok(status)])
    }
}

impl FileFactsServicePort for VisitSampleFacts {
    type Fill<'a, T>
        = VisitFactSink<'a, &'a mut T>
    where
        Self: 'a,
        T: TableFillServicePort + 'a;
    type Named<'a, 'b, T>
        = VisitFactSink<'a, &'a mut [&'b mut T]>
    where
        Self: 'a,
        'b: 'a,
        T: TableFillServicePort + 'b;
    fn completeness(&self) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn fills_are_complete(&self) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn notes(&mut self, _: &FileColumns, _: ByteSlice<'_>, out: &mut Bytes) {
        *out = Bytes::from(b"visit".to_vec());
    }
    fn render(
        &mut self,
        _: RenderRequest<'_>,
        _: &mut Dictionary,
    ) -> Result<RenderOutcome, WalkError> {
        Ok(RenderOutcome::NotApplicable)
    }
}

/// Opens a `NamedFillServicePort` writer session from a file-facts reader and column sinks.
fn named_writer<'a, 'b, F, T>(reader: &'a mut F, sinks: &'a mut [&'b mut T]) -> F::Named<'a, 'b, T>
where
    F: FileFactsServicePort,
    T: TableFillServicePort + 'b,
{
    F::Named::from((reader, sinks))
}

/// Checks `FactAccessServicePort` instrumentation, completeness, notes, and named fill forwarding.
fn check_fact_access_contracts<D, A>(
    access: &A,
    tree_cols: &FileColumns,
    dict_svc: &D,
) -> Result<(), ReplayError>
where
    D: InternServicePort<Instruments = Off> + Clone,
    A: FactAccessServicePort<Instruments = Recorder>,
{
    workers::verify_recorded_span(
        FactAccessServicePort::instruments(access),
        instrumentation::point_literal(b"file_visit.fact_access"),
        "file_visit.fact_access",
        "FactAccessServicePort",
    )?;
    let mut facts = VisitSampleFacts;
    let mut reader = A::File::from((access, &mut facts));
    expect_replay(
        reader.completeness().syntax == SyntaxCompleteness::Complete
            && reader.fills_are_complete() == FillCompleteness::Complete,
        "fact_access completeness forwarding diverged",
    )?;
    let mut notes = Bytes::default();
    reader.notes(tree_cols, ByteSlice::from(b"".as_slice()), &mut notes);
    expect_replay(
        <&[u8]>::from(ByteSlice::from(&notes)) == b"visit",
        "fact_access notes forwarding diverged",
    )?;
    let relations = file_relations::factory::new(dict_svc.clone(), fake_store::table(Off), Off);
    let shape = FileRelationsServicePort::named_shape(&relations, &NAMED_SCHEMA);
    let stores = Store::default();
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let mut write_buf = runner.writes();
    let prepared = write_buf.prepare(&shape);
    let mut fill_sink = write_buf.write_filled(&prepared);
    let mut sinks = [&mut fill_sink];
    let mut named_dict = dict_svc.layer(&FrozenDictionary::default());
    let rows = named_writer(&mut reader, &mut sinks).named(NamedRequest {
        relations: &[&NAMED_SCHEMA],
        words: &mut named_dict,
    });
    expect_replay(
        rows.len() == 1 && matches!(rows.first(), Some(Ok(FileRows::Complete))),
        "fact_access named fill forwarding diverged",
    )
}

/// Verifies `FactAccessServicePort` and dot-dispatched `FileFactsServicePort`/`NamedFillServicePort` contracts.
fn verify_fact_access_contracts<D>(tree_cols: &FileColumns, dict_svc: &D) -> Result<(), ReplayError>
where
    D: InternServicePort<Instruments = Off> + Clone,
{
    check_fact_access_contracts(
        &fact_access::factory::new(Recorder::default()),
        tree_cols,
        dict_svc,
    )
}

/// Verifies `FileLendServicePort::instruments` cleanly.
fn verify_file_lend_contracts() -> Result<(), ReplayError> {
    let kit = Recorder::default();
    let dicts = worker::dictionaries(Off);
    let trees = fake_store::trees(Off);
    let inputs = file_inputs::factory::new(
        file_relations::factory::new(dicts.clone(), fake_store::table(Off), Off),
        trees.lookup().clone(),
        demand::factory::new(Off),
        Off,
    );
    let upfront = upfront_fill::factory::new(inputs.clone(), kit.clone());
    let (screen, _, _) = screening::bind_screen(workers::bind(Off));
    let pass = screening_pass::factory::new(
        screen,
        ryo_language::author::concepts::symbol_table::factory::new(graph::terms(Off), Off),
        word_projection::factory::new(dicts, Off),
        upfront.clone(),
        kit.clone(),
    );
    let rule_eval = rule_eval::factory::new::<Store, _>(
        answers::factory::new(Off),
        completeness::factory::new(Off),
        graph::operators(Off),
        inputs,
        Off,
    );
    let dispatch = rule_dispatch::factory::new(
        rule_eval,
        outcomes::factory::new(Off),
        crossing_origins::factory::new(Off),
        Off,
    );
    let eval = evaluation::factory::new(pass, dispatch, upfront, kit.clone());
    let symbols =
        ryo_language::author::concepts::symbol_table::factory::new(graph::terms(Off), Off);
    let lend = file_lend::factory::new(eval, fact_access::factory::new(kit.clone()), symbols, kit);
    let lend_point = instrumentation::point_literal(b"file_lend.instruments_check");
    workers::verify_recorded_span(
        FileLendServicePort::instruments(&lend),
        lend_point,
        "file_lend.instruments_check",
        "FileLendServicePort",
    )
}

/// Time worker opening for file lending while retaining the full scan oracle.
pub(crate) struct FileLendReplay;

impl FileLendReplay {
    /// Bind the scan worker to record the worker opening point.
    pub(crate) fn bind(kit: &RecordingKit) -> impl ScanSetup<ComponentKit> + 'static + use<> {
        scan::bind_scan(workers::bind(kit.at_point("execute.open")))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for FileLendReplay
where
    Setup: ScanSetup<ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.execute.open");
    type Prepared = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Prepared;
    type Expected = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Expected;
    type Output<'a>
        = <ScanReplay as ReplayCase<ComponentKit, Setup>>::Output<'a>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: Setup,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, Setup>>::OPERATION,
            1,
        )?;
        verify_file_lend_contracts()?;
        let trees = fake_store::trees(Off);
        verify_fact_access_contracts(trees.empty().as_ref(), &worker::dictionaries(Off))?;
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::prepare(capture, kit)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ScanReplay as ReplayCase<ComponentKit, Setup>>::verify(expected, actual, checks);
    }
}
