//! Per-file read and parse visit during a matched scan pass with full scan oracle checks.
use super::scan;
use super::scan::{ScanReplay, ScanSetup};
use crate::corpus::{self, Branch};
use crate::fake_store::{self, Store};
use crate::{graph, programs, screening, worker, workers};
use instrumentation::Off;
use ryo_engine::answers::types::AbsentWord;
use ryo_engine::demand;
use ryo_engine::demand::interface::DemandServicePort;
use ryo_engine::scan::concepts::catalog_snapshot;
use ryo_engine::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort;
use ryo_engine::scan::concepts::fact_access;
use ryo_engine::scan::concepts::fact_access::interface::FactAccessServicePort;
use ryo_engine::scan::concepts::file_inputs;
use ryo_engine::scan::concepts::file_inputs::interface::{
    CacheResetServicePort, CatalogFillServicePort, FileCacheServicePort,
    FileEvalSessionServicePort, FileInputsServicePort, FilePlanServicePort,
};
use ryo_engine::scan::concepts::file_inputs::types::{
    CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming, LazyFillState,
    LentProvider, ProviderLoan, RefusalSlot, RelationCoverage,
};
use ryo_engine::scan::concepts::file_relations;
use ryo_engine::scan::concepts::file_relations::interface::{
    FileRelationsServicePort, GroupCopyServicePort, NamedReadServicePort, RelationWriteServicePort,
};
use ryo_engine::scan::concepts::file_relations::types::{
    CatalogFillMeta, CatalogSnapshot, EngineFillRequest, EngineRelationKind, ExtentBounds,
    FillWordState, GroupTableCopy, NamedReadBuffers, NamedReadContext, WordTranslationCache,
};
use ryo_engine::scan::types::{
    ExecutablePermission, FileBytes, FileLanguage, FileRead, LanguageWalkSnapshot,
};
use ryo_engine::screen::types::{Completeness, ParseRecovery, PositionWords, ProjectionCoverage};
use ryo_language::author::types::{ByteSlice, Bytes, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as LanguageCatalogFill, FileFactsServicePort, NamedFillServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FactAnswer, FileColumn, FileCompleteness, FileRelation, FileRows, FillCompleteness, FillExtent,
    NamedRequest,
};
use ryo_language::{RenderOutcome, RenderRequest};
use ryo_operators::prepare::types::{Demand, RuleOrdinal};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::TraversalFieldWords;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort as _;
use ryo_programs::bind::types::{BindLanguage, BindRequest};
use ryo_programs::load::types::ProgramSymbolsView;
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::catalog::types::{NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, ReservedWords, RowCount, ShapeColumn,
};
use ryo_table::table_fill::interface::TableFillServicePort;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{FileColumns, Presence};
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;

/// Schema used to verify named relation shape and named reads in replay contracts.
static NAMED_COLUMNS: [FileColumn; 1] = [FileColumn {
    name: NameRef::literal("file"),
    kind: CellKind::File,
}];
/// Sample named relation schema exercised during `FileVisitReplay::prepare`.
static NAMED_SCHEMA: FileRelation = FileRelation {
    name: NameRef::literal("bench.named"),
    columns: &NAMED_COLUMNS,
};

/// Minimal authentic `FileFactsServicePort` double backing `FactAccessServicePort` and `NamedReadServicePort`.
struct VisitSampleFacts;

/// Writer adapter pairing `VisitSampleFacts` with a mutable sink or sink slice.
struct VisitFactSink<'a, W>(&'a mut VisitSampleFacts, W);

impl<'a, W> From<(&'a mut VisitSampleFacts, W)> for VisitFactSink<'a, W> {
    fn from((facts, sink): (&'a mut VisitSampleFacts, W)) -> Self {
        Self(facts, sink)
    }
}

impl<T: TableFillServicePort> LanguageCatalogFill for VisitFactSink<'_, &mut T> {
    fn fill(self, _: Relation, _: &Demand, _: &mut Dictionary) -> FactAnswer {
        let _comp = self.0.completeness();
        FactAnswer::Answered(FillExtent::Whole)
    }
}

impl<T: TableFillServicePort> NamedFillServicePort for VisitFactSink<'_, &mut [&mut T]> {
    fn named(self, _: NamedRequest<'_, '_>) -> Vec<Result<FileRows, WalkError>> {
        let _comp = self.0.fills_are_complete();
        for sink in self.1 {
            let mut col = sink.take();
            col.push(CellWord::from(0_u64));
            sink.column(col);
        }
        vec![Ok(FileRows::Complete)]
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

/// Verifies `FactAccessServicePort` and dot-dispatched `FileFactsServicePort`/`NamedFillServicePort` contracts.
fn verify_fact_access_contracts<D>(tree_cols: &FileColumns, dict_svc: &D) -> Result<(), ReplayError>
where
    D: InternServicePort<Instruments = Off> + Clone,
{
    let access = fact_access::factory::new(Off);
    let _instruments = FactAccessServicePort::instruments(&access);
    let mut facts = VisitSampleFacts;
    let mut reader = open_fact_reader(&access, &mut facts);
    if reader.completeness().syntax != SyntaxCompleteness::Complete
        || reader.fills_are_complete() != FillCompleteness::Complete
    {
        return Err(ReplayError::new(
            "fact_access completeness forwarding diverged",
        ));
    }
    let mut notes = Bytes::default();
    reader.notes(tree_cols, ByteSlice::from(b"".as_slice()), &mut notes);
    if <&[u8]>::from(ByteSlice::from(&notes)) != b"visit" {
        return Err(ReplayError::new("fact_access notes forwarding diverged"));
    }
    let relations = file_relations::factory::new(dict_svc.clone(), fake_store::table(Off), Off);
    let shape = FileRelationsServicePort::named_shape(&relations, &NAMED_SCHEMA);
    let stores = Store::default();
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let mut write_buf = runner.writes();
    let prepared = write_buf.prepare(&shape);
    let mut fill_sink = write_buf.write_filled(&prepared);
    let mut sinks = [&mut fill_sink];
    let mut named_dict = dict_svc.layer(&FrozenDictionary::default());
    let named_pipe = open_named_writer(&mut reader, &mut sinks);
    let rows = named_pipe.named(NamedRequest {
        relations: &[&NAMED_SCHEMA],
        words: &mut named_dict,
    });
    if rows.len() != 1 || !matches!(rows.first(), Some(Ok(FileRows::Complete))) {
        return Err(ReplayError::new(
            "fact_access named fill forwarding diverged",
        ));
    }
    Ok(())
}

/// Opens a measured `FileFactsServicePort` session over `facts`.
fn open_fact_reader<'a, A, F>(access: &'a A, facts: &'a mut F) -> A::File<'a, F>
where
    A: FactAccessServicePort,
    F: FileFactsServicePort + 'a,
{
    A::File::from((access, facts))
}

/// Opens a `NamedFillServicePort` writer over a file reader and table sink slice.
fn open_named_writer<'a, 'b, F, T>(
    reader: &'a mut F,
    sinks: &'a mut [&'b mut T],
) -> F::Named<'a, 'b, T>
where
    F: FileFactsServicePort,
    T: TableFillServicePort + 'b,
{
    F::Named::from((reader, sinks))
}

/// Verifies `FileInputsServicePort`, `CacheResetServicePort`, `FilePlanServicePort`,
/// `FileCacheServicePort`, `FileRelationsServicePort`, and `NamedReadServicePort` contracts.
fn verify_file_inputs_and_relations<T, D>(
    tree_cols: &FileColumns,
    trees: &T,
    dict_svc: &D,
) -> Result<(), ReplayError>
where
    T: TreesServicePort,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let table_svc = fake_store::table(Off);
    let relations = file_relations::factory::new(dict_svc.clone(), table_svc.clone(), Off);
    let inputs_svc = file_inputs::factory::new(
        relations.clone(),
        trees.lookup().clone(),
        demand::factory::new(Off),
        Off,
    );
    let snapshot = CatalogSnapshotServicePort::capture(&catalog_snapshot::factory::new(
        graph::relations(Off),
        Off,
    ));
    let stores = Store::default();
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let mut word_cache = WordTranslationCache::default();
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut named_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut facts = VisitSampleFacts;
    let reserved = table_svc.reserved_words(CellWord::from(0_u64));
    let named_res = {
        let mut writes = runner.writes();
        let mut reader = open_named_reader(&relations, &mut writes, &mut facts);
        let ctx = NamedReadContext {
            language: &LanguageName::from("corpus".to_owned()),
            schemas: &[&NAMED_SCHEMA],
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(0_usize),
                bytes: Count::from(0_usize),
            },
        };
        let mut bufs = NamedReadBuffers {
            named_words: &mut named_dict,
            run_words: &mut run_dict,
            reserved: &reserved,
            named_cache: &mut word_cache,
        };
        NamedReadServicePort::read_named_tables(&mut reader, &ctx, &mut bufs)
    };
    if named_res.tables.len() != 1 || !named_res.errors.is_empty() {
        return Err(ReplayError::new("named read contract failed"));
    }
    FileRelationsServicePort::clear_file(&relations, &mut word_cache);
    FileRelationsServicePort::clear_all(&relations, &mut word_cache);
    if FileRelationsServicePort::count_lines(&relations, FileBytes::from(b"a\nb\n".as_slice()))
        != Count::from(2_usize)
    {
        return Err(ReplayError::new("count_lines contract failed"));
    }
    if DemandServicePort::demand_covers(
        FileInputsServicePort::demands(&inputs_svc),
        &Demand::Exists,
        &Demand::Exists,
    ) != Presence::Present
    {
        return Err(ReplayError::new("demands cover contract failed"));
    }
    verify_engine_and_group_copy(&relations, &stores, &mut runner, &snapshot, dict_svc)?;
    verify_catalog_fill_binding(&relations, &mut runner, &snapshot, dict_svc, &reserved)?;

    let mut fact_cache = FileFactCache::<Store>::from(Count::from(snapshot.all.len()));
    verify_catalog_fill_and_lazy_failure(
        &inputs_svc,
        &mut runner,
        &snapshot,
        &mut fact_cache,
        dict_svc,
        &reserved,
    )?;
    FileCacheServicePort::record_unavailable(&inputs_svc, &fact_cache, Relation::Function);
    let mut partials = Vec::new();
    if FileCacheServicePort::extend_partials_for(
        &inputs_svc,
        &fact_cache,
        Relation::Function,
        &mut partials,
    ) != Presence::Present
        || partials.len() != 1
    {
        return Err(ReplayError::new(
            "record_unavailable failed to record partial",
        ));
    }

    verify_plan_and_reset(
        &inputs_svc,
        &mut runner,
        &snapshot,
        &mut fact_cache,
        tree_cols,
        dict_svc,
    )
}

/// Builds the storage [`Shape`] for `relation` from the public relation catalog.
fn relation_shape(relation: Relation) -> Shape {
    let catalog = graph::relations(Off);
    let cols = CatalogServicePort::columns(&catalog, relation);
    Shape::from(
        cols.iter()
            .map(|&col| ShapeColumn {
                name: ColumnName::from(
                    <&str>::from(CatalogServicePort::column_name(&catalog, col)).to_owned(),
                ),
                kind: CatalogServicePort::kind(&catalog, col),
            })
            .collect::<Vec<ShapeColumn>>(),
    )
}

/// Verifies `RelationWriteServicePort::fill_engine_relation` and `GroupCopyServicePort::copy_table_across_groups`.
fn verify_engine_and_group_copy<R, S, D>(
    relations: &R,
    stores: &Store,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    dict_svc: &D,
) -> Result<(), ReplayError>
where
    R: FileRelationsServicePort,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let fs_line_shape = relation_shape(Relation::FilesystemLine);
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let engine_res = {
        let mut write_buf = runner.writes();
        let mut rel_writer = open_relation_writer(relations, &mut write_buf);
        RelationWriteServicePort::fill_engine_relation(
            &mut rel_writer,
            snapshot,
            EngineFillRequest {
                kind: EngineRelationKind::Line,
                relation: Relation::FilesystemLine,
                file_id: FileId::from(0_u32),
                read: FileRead::Available {
                    bytes: FileBytes::from(b"one\ntwo".as_slice()),
                    executable: ExecutablePermission::NotExecutable,
                },
                executable: Ok(ExecutablePermission::NotExecutable),
            },
            &mut run_dict,
        )
    };
    if StoredReadServicePort::rows(&runner.as_ref().read(&engine_res.table))
        != RowCount::from(2_usize)
    {
        return Err(ReplayError::new("fill_engine_relation row count mismatch"));
    }
    let mut dst_runner = worker::runner(stores.worker(WorkerShare(Count::from(2))), Off);
    let mut dst_dict = dict_svc.layer(&FrozenDictionary::default());
    let copied = {
        let mut dst_writes = dst_runner.writes();
        let mut copier = open_group_copier(relations, &mut dst_writes, runner.as_ref());
        let copy_req = GroupTableCopy {
            src_table: &engine_res.table,
            shape: &fs_line_shape,
            src_dict: &run_dict,
            src_absent: AbsentWord::Missing,
            dst_absent: AbsentWord::Missing,
        };
        GroupCopyServicePort::copy_table_across_groups(&mut copier, &copy_req, &mut dst_dict)
    };
    if StoredReadServicePort::rows(&dst_runner.as_ref().read(&copied)) != RowCount::from(2_usize) {
        return Err(ReplayError::new(
            "copy_table_across_groups row count mismatch",
        ));
    }
    Ok(())
}

/// Verifies `RelationWriteServicePort::validate_and_bind_catalog_fill`.
fn verify_catalog_fill_binding<R, S, D>(
    relations: &R,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    dict_svc: &D,
    reserved: &ReservedWords,
) -> Result<(), ReplayError>
where
    R: FileRelationsServicePort,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let file_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut word_cache = WordTranslationCache::default();
    let fn_shape = relation_shape(Relation::Function);
    let bound_tbl = {
        let mut write_buf = runner.writes();
        let prepared = write_buf.prepare(&fn_shape);
        let fill_sink = write_buf.write_filled(&prepared);
        let validated_fill = FillWriterServicePort::filled(fill_sink)
            .map_err(|err| ReplayError::new(format!("empty fill validation failed: {err:?}")))?;
        let mut rel_writer = open_relation_writer(relations, &mut write_buf);
        let meta = CatalogFillMeta {
            language: &LanguageName::from("corpus".to_owned()),
            relation: Relation::Function,
            bounds: ExtentBounds {
                home: FileId::from(0_u32),
                elements: Count::from(0_usize),
                bytes: Count::from(0_usize),
            },
            reserved,
        };
        let mut words = FillWordState {
            file_dict: &file_dict,
            run_dict: &mut run_dict,
            word_cache: &mut word_cache,
        };
        RelationWriteServicePort::validate_and_bind_catalog_fill(
            &mut rel_writer,
            snapshot,
            &meta,
            &validated_fill,
            &mut words,
        )
        .map_err(|err| {
            ReplayError::new(format!("validate_and_bind_catalog_fill failed: {err:?}"))
        })?
    };
    if StoredReadServicePort::rows(&runner.as_ref().read(&bound_tbl)) != RowCount::from(0_usize) {
        return Err(ReplayError::new(
            "validate_and_bind_catalog_fill expected empty row count",
        ));
    }
    Ok(())
}

/// Verifies `CatalogFillServicePort::fill_catalog_relation` and `FileCacheServicePort::record_lazy_failure`.
fn verify_catalog_fill_and_lazy_failure<I, S, D>(
    inputs_svc: &I,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    fact_cache: &mut FileFactCache<Store>,
    dict_svc: &D,
    reserved: &ReservedWords,
) -> Result<(), ReplayError>
where
    I: FileInputsServicePort,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let lazy_cache = FileFactCache::<Store>::from(Count::from(snapshot.all.len()));
    let mut file_words = dict_svc.layer(&FrozenDictionary::default());
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut facts = VisitSampleFacts;
    let mut word_cache = WordTranslationCache::default();
    let mut writes = runner.writes();
    let mut provider = LentProvider {
        facts: &mut facts,
        file_words: &mut file_words,
        language: &LanguageName::from("corpus".to_owned()),
        bounds: ExtentBounds {
            home: FileId::from(0_u32),
            elements: Count::from(0_usize),
            bytes: Count::from(0_usize),
        },
        reserved,
        word_cache: &mut word_cache,
    };
    let mut filler = open_catalog_filler(inputs_svc, &mut writes, &mut provider);
    CatalogFillServicePort::fill_catalog_relation(
        &mut filler,
        &CatalogFillRequest {
            catalog: snapshot,
            relation: Relation::Function,
            demand: &Demand::Exists,
            facts: &lazy_cache,
            timing: FillTiming::Lazy,
        },
        &mut run_dict,
    )
    .map_err(|err| ReplayError::new(format!("fill_catalog_relation failed: {err:?}")))?;
    if RelationCoverage::from((&lazy_cache, Relation::Function)) != RelationCoverage::Complete {
        return Err(ReplayError::new(
            "fill_catalog_relation failed to cache Complete slot",
        ));
    }
    if LazyFillState::from(&*fact_cache) != LazyFillState::Clean {
        return Err(ReplayError::new("expected Clean lazy state before failure"));
    }
    FileCacheServicePort::record_lazy_failure(inputs_svc, fact_cache, Relation::Function);
    if LazyFillState::from(&*fact_cache) != LazyFillState::Failed {
        return Err(ReplayError::new(
            "record_lazy_failure did not record failed state",
        ));
    }
    Ok(())
}

/// Opens a `RelationWriteServicePort` writer from `FileRelationsServicePort`.
fn open_relation_writer<'a, R, W>(relations: &'a R, writes: &'a mut W) -> R::Write<'a, W>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort + 'a,
{
    R::Write::from((relations, writes))
}

/// Opens a `GroupCopyServicePort` writer from `FileRelationsServicePort`.
fn open_group_copier<'a, R, W>(
    relations: &'a R,
    writes: &'a mut W,
    src_store: &'a W::Store,
) -> R::Copy<'a, W, W::Store>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort + 'a,
{
    R::Copy::from((relations, writes, src_store))
}

/// Opens a `CatalogFillServicePort` writer from `FileInputsServicePort`.
fn open_catalog_filler<'a, 'f, I, W, F>(
    inputs: &'a I,
    writes: &'a mut W,
    provider: &'a mut LentProvider<'f, F>,
) -> I::Fill<'a, 'f, W, F>
where
    I: FileInputsServicePort,
    W: WorkerWriteServicePort + 'a,
    F: FileFactsServicePort + 'f,
    'f: 'a,
{
    I::Fill::from((inputs, writes, provider))
}

/// Opens a `NamedReadServicePort` session from `FileRelationsServicePort`.
fn open_named_reader<'a, R, W, F>(
    relations: &'a R,
    writes: &'a mut W,
    facts: &'a mut F,
) -> R::Named<'a, W, F>
where
    R: FileRelationsServicePort,
    W: WorkerWriteServicePort + 'a,
    F: FileFactsServicePort + 'a,
{
    R::Named::from((relations, writes, facts))
}

/// Exercises `FilePlanServicePort::take_demanded_catalog` and `CacheResetServicePort::{release_all, reset}`.
fn verify_plan_and_reset<I, R, D>(
    inputs_svc: &I,
    runner: &mut R,
    snapshot: &CatalogSnapshot,
    fact_cache: &mut FileFactCache<Store>,
    tree_cols: &FileColumns,
    dict_svc: &D,
) -> Result<(), ReplayError>
where
    I: FileInputsServicePort,
    R: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let programs = programs::build_engine_programs("target");
    let mut words = dict_svc.seeded(ProgramSymbolsView::from(&programs).0);
    let linked = screening::bench_linked_language();
    let rules = [WorkerRule {
        rule: RuleOrdinal::from(0_u32),
        given: Vec::new(),
        binding: BindingNumber(Count::from(0_usize)),
        slice: BindingSlice::Ordinary,
    }];
    let bound = screening::build_binder(dict_svc.clone(), dict_svc.clone()).bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &rules,
            kind_words: &[],
        },
        &mut words,
    );
    let absent = dict_svc.reserve(&mut words, TextBytes::from(b"".as_slice()));
    let empty_host = BTreeMap::new();
    let empty_walk = LanguageWalkSnapshot::default();
    {
        let mut session = I::Eval::from((
            inputs_svc,
            FileInputs {
                file: FileId::from(0_u32),
                path: SourcePath::from("sample.rs"),
                source: FileBytes::from(b"".as_slice()),
                tree: tree_cols,
                parse: ParseRecovery::Whole,
                completeness: Completeness {
                    kinds: ProjectionCoverage::Complete,
                    fields: ProjectionCoverage::Complete,
                    words: ProjectionCoverage::Complete,
                },
                position_words: PositionWords::NotProjected,
                kind_words: &[],
                field_words: TraversalFieldWords::Fixed(&[]),
                text_kinds: &[],
                bound: &bound,
                catalog: snapshot,
                cache: fact_cache,
                hosted: &empty_host,
                binding_hosted: &[],
                named_tables: &[],
                named_errors: &[],
                project_tables: &[],
                refusal_out: RefusalSlot::Ignored,
                walk: &empty_walk,
                file_language: FileLanguage::Unclaimed,
            },
            FileResources {
                symbols: &mut words,
                paths: &[],
                absent,
                source: FileBytes::from(b"".as_slice()),
            },
            ProviderLoan::<VisitSampleFacts>::Absent,
        ));
        let parts = FileEvalSessionServicePort::split(&mut session);
        if !FilePlanServicePort::take_demanded_catalog(&parts.plan).is_empty() {
            return Err(ReplayError::new(
                "unused plan reported unexpected demanded catalog",
            ));
        }
    }
    let mut reset_writes = runner.writes();
    let mut reset = I::Reset::from((inputs_svc, &mut reset_writes));
    CacheResetServicePort::release_all(&mut reset, fact_cache);
    CacheResetServicePort::reset(&mut reset, fact_cache, Count::from(snapshot.all.len()));
    Ok(())
}

/// Runs all `file_visit` / `fact_access` / `file_inputs` / `file_relations` contract checks with `Off`.
fn verify_file_visit_contracts() -> Result<(), ReplayError> {
    let trees = fake_store::trees(Off);
    let mut tree = trees.empty();
    let writer = tree.writer(Count::from(16));
    let _done = writer.finished();
    let dict_svc = worker::dictionaries(Off);
    verify_fact_access_contracts(tree.as_ref(), &dict_svc)?;
    verify_file_inputs_and_relations(tree.as_ref(), &trees, &dict_svc)
}

/// Time per-file visit reading and parsing while retaining the full scan oracle.
pub(crate) struct FileVisitReplay;

impl FileVisitReplay {
    /// Bind the scan worker to record the read-parse visit point.
    pub(crate) fn bind(kit: &RecordingKit) -> impl ScanSetup<ComponentKit> + 'static + use<> {
        scan::bind_scan(workers::bind(kit.at_point("execute.scan.read_parse")))
    }
}

impl<Setup> ReplayCase<RecordingKit, Setup> for FileVisitReplay
where
    Setup: ScanSetup<ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.scan.read");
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
        verify_file_visit_contracts()?;
        scan::branch_case(capture, kit, Branch::Match)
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
