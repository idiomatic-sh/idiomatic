//! Per-file read and parse visit during a matched scan pass with full scan oracle checks.
use super::file_lend::{self, NAMED_SCHEMA, VisitSampleFacts};
use super::scan::{self, ScanReplay, ScanSetup};
use crate::corpus::{self, Branch};
use crate::fake_store::{self, Store};
use crate::{graph, worker, workers};
use instrumentation::{Off, recording::Recorder};
use ryo_engine::answers::types::AbsentWord;
use ryo_engine::completeness::types::RulePartials;
use ryo_engine::demand::{self, interface::DemandServicePort};
use ryo_engine::scan::concepts::{
    catalog_snapshot::{self, interface::CatalogSnapshotServicePort},
    file_inputs::{
        self,
        interface::{
            CacheResetServicePort, CatalogFillServicePort, FileCacheServicePort,
            FileEvalSessionServicePort, FileInputsServicePort, FilePlanServicePort,
            LazyCatalogFillServicePort,
        },
        types::{
            CatalogFillRequest, FileFactCache, FileInputs, FileResources, FillTiming,
            LazyFillState, LentProvider, ProviderLoan, RefusalSlot, RelationCoverage,
        },
    },
    file_relations::{
        self,
        interface::{
            FileRelationsServicePort, GroupCopyServicePort, NamedReadServicePort,
            RelationWriteServicePort,
        },
        types::{
            CatalogFillMeta, CatalogSnapshot, EngineFillRequest, EngineRelationKind, FillWordState,
            GroupTableCopy, NamedReadBuffers, NamedReadContext, WordTranslationCache,
        },
    },
};
use ryo_engine::scan::errors::PartialCause;
use ryo_engine::scan::types::{
    ExecutablePermission, FileBytes, FileLanguage, FileRead, LanguageWalkSnapshot, PartialRead,
};
use ryo_engine::screen::types::{Completeness, ParseRecovery, PositionWords, ProjectionCoverage};
use ryo_language::author::types::SourcePath;
use ryo_operators::{
    file_resources::interface::FileResourcesServicePort as _,
    plan_inputs::interface::PlanInputsServicePort,
    prepare::types::{
        BoundObservationPlace, Demand, FrontierPlace, HostedNumber, InputNumber,
        ObservationBindingId, PreparedProgram, RuleOrdinal,
    },
    run::{
        interface::RunServicePort,
        types::{FactRows, HeldRows, NativeExtent, RunPhase, TraversalFieldWords},
    },
    steps::types::RelationInput,
    worker_frame::interface::WorkerFrameServicePort as _,
    worker_write::interface::WorkerWriteServicePort as _,
};
use ryo_plan::lower::types::StepNodes;
use ryo_programs::bind::types::{BoundParts, BoundPrograms, InputSource};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::row_writer::types::Missing;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::interface::TableServicePort as _;
use ryo_table::table::types::{CellWord, Count, ReservedWords, RowCount, WordMap};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::{FileColumns, Presence};
use ryo_tree::trees::interface::TreesServicePort;
use std::collections::BTreeMap;

/// Looks up translated text bytes in `dict` through a `WordMap` entry.
fn map_word<'d, R>(relations: &R, map: &WordMap, dict: &'d Dictionary, id: TextId) -> TextBytes<'d>
where
    R: FileRelationsServicePort,
{
    let translated = map[CellWord::from(u64::from(u32::from(id)))];
    FileRelationsServicePort::dictionaries(relations)
        .text(dict, TextId::from(u32::from(translated)))
}

/// Verifies `NamedReadServicePort` and `FileRelationsServicePort::{snapshot, clear_file, clear_all}` contracts.
fn verify_named_and_word_cache<R, S, D>(
    relations: &R,
    runner: &mut S,
    word_cache: &mut WordTranslationCache,
    run_dict: &mut Dictionary,
    dict_svc: &D,
    reserved: &ReservedWords,
) -> Result<(), ReplayError>
where
    R: FileRelationsServicePort,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let mut named_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut facts = VisitSampleFacts;
    let named_res = {
        let mut writes = runner.writes();
        let mut reader = R::Named::from((relations, &mut writes, &mut facts));
        let ctx = NamedReadContext {
            language: &LanguageName::from("corpus".to_owned()),
            schemas: &[&NAMED_SCHEMA],
            bounds: file_lend::zero_extent(),
        };
        let mut bufs = NamedReadBuffers {
            named_words: &mut named_dict,
            run_words: run_dict,
            reserved,
            named_cache: word_cache,
        };
        NamedReadServicePort::read_named_tables(&mut reader, &ctx, &mut bufs)
    };
    file_lend::expect_replay(
        named_res.tables.len() == 1 && named_res.errors.is_empty(),
        "named read contract failed",
    )?;
    let mut base_words = dict_svc.layer(&FrozenDictionary::default());
    let base_word = dict_svc.intern(&mut base_words, TextBytes::from(b"base_sym".as_slice()));
    let frozen_base = dict_svc.freeze(base_words);
    let mut file_dict_1 = dict_svc.layer(&frozen_base);
    let own_1 = dict_svc.intern(&mut file_dict_1, TextBytes::from(b"own_alpha".as_slice()));
    let mut file_dict_2 = dict_svc.layer(&frozen_base);
    let own_2 = dict_svc.intern(&mut file_dict_2, TextBytes::from(b"own_beta".as_slice()));
    let map_1 =
        FileRelationsServicePort::snapshot(relations, word_cache, &file_dict_1, run_dict, reserved);
    file_lend::expect_replay(
        map_word(relations, &map_1, run_dict, base_word) == TextBytes::from(b"base_sym".as_slice())
            && map_word(relations, &map_1, run_dict, own_1)
                == TextBytes::from(b"own_alpha".as_slice()),
        "snapshot 1 translation mismatch",
    )?;
    FileRelationsServicePort::clear_file(relations, word_cache);
    let map_2 =
        FileRelationsServicePort::snapshot(relations, word_cache, &file_dict_2, run_dict, reserved);
    file_lend::expect_replay(
        map_word(relations, &map_2, run_dict, own_2) == TextBytes::from(b"own_beta".as_slice())
            && !matches!(
                dict_svc.find(run_dict, TextBytes::from(b"own_beta".as_slice())),
                ryo_symbols::lookup::types::TextLookup::Missing
            ),
        "clear_file failed to refresh file-local word translations",
    )?;
    FileRelationsServicePort::clear_all(relations, word_cache);
    let mut fresh_run_dict = dict_svc.layer(&FrozenDictionary::default());
    let offset_id = dict_svc.intern(
        &mut fresh_run_dict,
        TextBytes::from(b"offset_word".as_slice()),
    );
    file_lend::expect_replay(
        dict_svc.text(&fresh_run_dict, offset_id) == TextBytes::from(b"offset_word".as_slice()),
        "fresh run dictionary failed offset interning",
    )?;
    let map_3 = FileRelationsServicePort::snapshot(
        relations,
        word_cache,
        &file_dict_2,
        &mut fresh_run_dict,
        reserved,
    );
    let base_cell = CellWord::from(u64::from(u32::from(base_word)));
    file_lend::expect_replay(
        map_3[base_cell] != map_1[base_cell]
            && map_word(relations, &map_3, &fresh_run_dict, base_word)
                == TextBytes::from(b"base_sym".as_slice())
            && !matches!(
                dict_svc.find(&fresh_run_dict, TextBytes::from(b"base_sym".as_slice())),
                ryo_symbols::lookup::types::TextLookup::Missing
            ),
        "clear_all failed to clear cached base-prefix word translations",
    )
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
        Recorder::default(),
    );
    let snapshot = CatalogSnapshotServicePort::capture(&catalog_snapshot::factory::new(
        graph::relations(Off),
        Off,
    ));
    let stores = Store::default();
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let mut word_cache = WordTranslationCache::default();
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let reserved = table_svc.reserved_words(CellWord::from(0_u64));
    verify_named_and_word_cache(
        &relations,
        &mut runner,
        &mut word_cache,
        &mut run_dict,
        dict_svc,
        &reserved,
    )?;
    file_lend::expect_replay(
        FileRelationsServicePort::count_lines(&relations, FileBytes::from(b"a\nb\n".as_slice()))
            == Count::from(2_usize),
        "count_lines contract failed",
    )?;
    file_lend::expect_replay(
        DemandServicePort::demand_covers(
            FileInputsServicePort::demands(&inputs_svc),
            &Demand::Exists,
            &Demand::Exists,
        ) == Presence::Present,
        "demands cover contract failed",
    )?;
    verify_engine_and_group_copy(&relations, &stores, &mut runner, &snapshot, dict_svc)?;
    verify_catalog_fill_binding(&relations, &mut runner, &snapshot, dict_svc, &reserved)?;

    let mut fact_cache = FileFactCache::<Store>::from(Count::from(snapshot.all.len()));
    let mut lazy_cache = verify_catalog_fill_and_lazy_failure(
        &inputs_svc,
        &mut runner,
        &snapshot,
        &mut fact_cache,
        dict_svc,
        &reserved,
    )?;
    FileCacheServicePort::record_unavailable(&inputs_svc, &mut fact_cache, Relation::Function);
    FileCacheServicePort::record_partial(
        &inputs_svc,
        &mut fact_cache,
        Relation::Function,
        PartialRead {
            relation: Relation::Function.into(),
            cause: PartialCause::from("recorded partial".to_owned()),
            lacking: Missing::Any,
        },
    );
    let mut partials = RulePartials::default();
    file_lend::expect_replay(
        FileCacheServicePort::extend_partials_for(
            &inputs_svc,
            &fact_cache,
            Relation::Function,
            &mut partials,
        ) == Presence::Present
            && partials.0.len() == 2,
        "record_unavailable / record_partial failed to record partials",
    )?;

    verify_plan_contracts(
        &inputs_svc,
        &mut runner,
        &snapshot,
        &mut fact_cache,
        &mut lazy_cache,
        tree_cols,
        dict_svc,
    )?;
    verify_cache_resets(&inputs_svc, &mut runner, &snapshot, &mut fact_cache)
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
    let fs_line_shape = corpus::relation_shape(Relation::FilesystemLine);
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let engine_res = {
        let mut write_buf = runner.writes();
        let mut rel_writer = R::Write::from((relations, &mut write_buf));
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
    file_lend::expect_replay(
        StoredReadServicePort::rows(&runner.as_ref().read(&engine_res.table))
            == RowCount::from(2_usize),
        "fill_engine_relation row count mismatch",
    )?;
    let mut dst_runner = worker::runner(stores.worker(WorkerShare(Count::from(2))), Off);
    let mut dst_dict = dict_svc.layer(&FrozenDictionary::default());
    let copied = {
        let mut dst_writes = dst_runner.writes();
        let mut copier = R::Copy::from((relations, &mut dst_writes, runner.as_ref()));
        let copy_req = GroupTableCopy {
            src_table: &engine_res.table,
            shape: &fs_line_shape,
            src_dict: &run_dict,
            src_absent: AbsentWord::Missing,
            dst_absent: AbsentWord::Missing,
        };
        GroupCopyServicePort::copy_table_across_groups(&mut copier, &copy_req, &mut dst_dict)
    };
    file_lend::expect_replay(
        StoredReadServicePort::rows(&dst_runner.as_ref().read(&copied)) == RowCount::from(2_usize),
        "copy_table_across_groups row count mismatch",
    )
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
    let fn_shape = corpus::relation_shape(Relation::Function);
    let bound_tbl = {
        let mut write_buf = runner.writes();
        let prepared = write_buf.prepare(&fn_shape);
        let fill_sink = write_buf.write_filled(&prepared);
        let validated_fill = FillWriterServicePort::filled(fill_sink)
            .map_err(|err| ReplayError::new(format!("empty fill validation failed: {err:?}")))?;
        let mut rel_writer = R::Write::from((relations, &mut write_buf));
        RelationWriteServicePort::validate_and_bind_catalog_fill(
            &mut rel_writer,
            snapshot,
            &CatalogFillMeta {
                language: &LanguageName::from("corpus".to_owned()),
                relation: Relation::Function,
                bounds: file_lend::zero_extent(),
                reserved,
            },
            &validated_fill,
            &mut FillWordState {
                file_dict: &file_dict,
                run_dict: &mut run_dict,
                word_cache: &mut word_cache,
            },
        )
        .map_err(|err| {
            ReplayError::new(format!("validate_and_bind_catalog_fill failed: {err:?}"))
        })?
    };
    file_lend::expect_replay(
        StoredReadServicePort::rows(&runner.as_ref().read(&bound_tbl)) == RowCount::from(0_usize),
        "validate_and_bind_catalog_fill expected empty row count",
    )
}

/// Verifies `CatalogFillServicePort::fill_catalog_relation` and `FileCacheServicePort::record_lazy_failure`.
fn verify_catalog_fill_and_lazy_failure<I, S, D>(
    inputs_svc: &I,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    fact_cache: &mut FileFactCache<Store>,
    dict_svc: &D,
    reserved: &ReservedWords,
) -> Result<FileFactCache<Store>, ReplayError>
where
    I: FileInputsServicePort<Instruments = Recorder>,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let mut lazy_cache = FileFactCache::<Store>::from(Count::from(snapshot.all.len()));
    let mut file_words = dict_svc.layer(&FrozenDictionary::default());
    let mut run_dict = dict_svc.layer(&FrozenDictionary::default());
    let mut facts = VisitSampleFacts;
    let mut word_cache = WordTranslationCache::default();
    let mut writes = runner.writes();
    let mut provider = LentProvider {
        facts: &mut facts,
        file_words: &mut file_words,
        language: &LanguageName::from("corpus".to_owned()),
        bounds: file_lend::zero_extent(),
        reserved,
        word_cache: &mut word_cache,
    };
    let mut filler = I::Fill::from((inputs_svc, &mut writes, &mut provider));
    CatalogFillServicePort::fill_catalog_relation(
        &mut filler,
        &CatalogFillRequest {
            catalog: snapshot,
            relation: Relation::Function,
            demand: &Demand::Exists,
            timing: FillTiming::Lazy,
        },
        (&mut lazy_cache).into(),
        &mut run_dict,
    )
    .map_err(|err| ReplayError::new(format!("fill_catalog_relation failed: {err:?}")))?;
    file_lend::expect_replay(
        RelationCoverage::from((&lazy_cache, Relation::Function)) == RelationCoverage::Complete,
        "fill_catalog_relation failed to cache Complete slot",
    )?;
    file_lend::expect_replay(
        LazyFillState::from(&*fact_cache) == LazyFillState::Clean,
        "expected Clean lazy state before failure",
    )?;
    FileCacheServicePort::record_lazy_failure(inputs_svc, fact_cache, Relation::Function);
    file_lend::expect_replay(
        LazyFillState::from(&*fact_cache) == LazyFillState::Failed,
        "record_lazy_failure did not record failed state",
    )?;
    Ok(lazy_cache)
}

/// Exercises `FileEvalSessionServicePort::{lookup, LazyFill}` on an absent provider loan.
fn verify_absent_lazy_fill<I, S>(
    session: &I::Eval<'_, VisitSampleFacts>,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    bound: &BoundPrograms,
    fact_cache: &mut FileFactCache<Store>,
    words: &mut Dictionary,
    tree_cols: &FileColumns,
) -> Result<(), ReplayError>
where
    I: FileInputsServicePort<Instruments = Recorder>,
    S: RunServicePort<Store>,
{
    workers::verify_recorded_span(
        FileEvalSessionServicePort::instruments(session),
        instrumentation::point_literal(b"file_inputs.eval_instruments_check"),
        "file_inputs.eval_instruments_check",
        "FileEvalSessionServicePort",
    )?;
    let lookup_empty = FileEvalSessionServicePort::lookup(session)
        .kinds(tree_cols)
        .next()
        .is_none();
    let mut writes = runner.writes();
    let mut lazy_filler =
        <I::Eval<'_, VisitSampleFacts> as FileEvalSessionServicePort>::LazyFill::from((
            session,
            &mut writes,
        ));
    let lazy_status = LazyCatalogFillServicePort::fill_lazy_relation(
        &mut lazy_filler,
        &CatalogFillRequest {
            catalog: snapshot,
            relation: Relation::Function,
            demand: &Demand::Exists,
            timing: FillTiming::Lazy,
        },
        bound,
        fact_cache.into(),
        words,
    )
    .map_err(|err| ReplayError::new(format!("fill_lazy_relation failed: {err:?}")))?;
    file_lend::expect_replay(
        lookup_empty && lazy_status == Presence::Absent,
        "FileEvalSessionServicePort lookup or absent lazy fill mismatched",
    )
}

/// Exercises `FileEvalSessionServicePort`, `FilePlanServicePort`, `LazyCatalogFillServicePort`,
/// and `FileResourcesServicePort`.
fn verify_plan_contracts<I, S, D>(
    inputs_svc: &I,
    runner: &mut S,
    snapshot: &CatalogSnapshot,
    fact_cache: &mut FileFactCache<Store>,
    filled_cache: &mut FileFactCache<Store>,
    tree_cols: &FileColumns,
    dict_svc: &D,
) -> Result<(), ReplayError>
where
    I: FileInputsServicePort<Instruments = Recorder>,
    S: RunServicePort<Store>,
    D: InternServicePort<Instruments = Off> + Clone,
{
    let mut words = dict_svc.seeded(&FrozenDictionary::default());
    let bound_with_input = BoundPrograms::from(BoundParts {
        plan: PreparedProgram::default(),
        nodes: StepNodes::from(BTreeMap::new()),
        inputs: vec![InputSource::Filled(Relation::Function)],
        bindings: Vec::new(),
    });
    let absent = dict_svc.reserve(&mut words, TextBytes::from(b"".as_slice()));
    let empty_host = BTreeMap::new();
    let empty_walk = LanguageWalkSnapshot::default();
    let cov = ProjectionCoverage::Complete;
    let inputs = FileInputs {
        file: FileId::from(0_u32),
        path: SourcePath::from("sample.rs"),
        source: FileBytes::from(b"".as_slice()),
        tree: tree_cols,
        parse: ParseRecovery::Whole,
        completeness: Completeness {
            kinds: cov,
            fields: cov,
            words: cov,
        },
        position_words: PositionWords::NotProjected,
        kind_words: &[],
        field_words: TraversalFieldWords::Fixed(&[]),
        text_kinds: &[],
        bound: &bound_with_input,
        catalog: snapshot,
        hosted: &empty_host,
        binding_hosted: &[],
        named_tables: &[],
        named_errors: &[],
        project_tables: &[],
        refusal_out: RefusalSlot::Ignored,
        walk: &empty_walk,
        file_language: FileLanguage::Unclaimed,
    };
    let session = I::Eval::from((inputs_svc, ProviderLoan::<VisitSampleFacts>::Absent));
    verify_absent_lazy_fill::<I, S>(
        &session,
        runner,
        snapshot,
        &bound_with_input,
        fact_cache,
        &mut words,
        tree_cols,
    )?;
    let mut filled_plan = FileEvalSessionServicePort::plan(&session, &inputs, filled_cache);
    file_lend::expect_replay(
        matches!(
            PlanInputsServicePort::facts(&filled_plan, RelationInput::from(0_u32)),
            FactRows::Lent(_)
        ) && FilePlanServicePort::take_demanded_catalog(&mut filled_plan).0
            == vec![Relation::Function],
        "fill_catalog_relation did not populate Relation::Function slot",
    )?;
    drop(filled_plan);
    let mut plan = FileEvalSessionServicePort::plan(&session, &inputs, fact_cache);
    let resources = FileEvalSessionServicePort::resources(
        &session,
        FileResources {
            paths: &[],
            absent,
            source: FileBytes::from(b"".as_slice()),
        },
        &mut words,
    );
    file_lend::expect_replay(
        resources.absent_word() == absent
            && FilePlanServicePort::take_demanded_catalog(&mut plan)
                .0
                .is_empty(),
        "file resources or fresh plan state mismatched",
    )?;
    verify_plan_queries(&mut plan)
}

/// Verifies `FilePlanServicePort::{instruments, take_demanded_catalog, fact_cache}` and `PlanInputsServicePort`.
fn verify_plan_queries<P>(plan: &mut P) -> Result<(), ReplayError>
where
    P: PlanInputsServicePort<Store> + FilePlanServicePort<Store, Instruments = Recorder>,
{
    workers::verify_recorded_span(
        FilePlanServicePort::instruments(plan),
        instrumentation::point_literal(b"file_inputs.plan_instruments_check"),
        "file_inputs.plan_instruments_check",
        "FilePlanServicePort",
    )?;
    let before_partials = Count::from(FilePlanServicePort::fact_cache(plan));
    let (facts, phase, hosted, supplied, extent) = (
        PlanInputsServicePort::facts(plan, RelationInput::from(0_u32)),
        PlanInputsServicePort::phase(plan),
        PlanInputsServicePort::hosted(plan, HostedNumber::from(0_u32)),
        PlanInputsServicePort::supplied(plan, InputNumber::from(0_usize)),
        PlanInputsServicePort::native_extent(plan, RelationInput::from(0_u32)),
    );
    let frontier = PlanInputsServicePort::frontier(
        plan,
        FrontierPlace {
            rule: RuleOrdinal::from(0_u32),
            input: InputNumber::from(0_usize),
        },
    );
    let obs = PlanInputsServicePort::observation(
        plan,
        BoundObservationPlace {
            rule: RuleOrdinal::from(0_u32),
            input: ObservationBindingId::from(0_u32),
        },
    );
    file_lend::expect_replay(
        matches!(facts, FactRows::Refused(_))
            && matches!(phase, RunPhase::File(w) if w == CellWord::from(0_u64))
            && matches!(frontier, HeldRows::Withheld(_))
            && matches!(hosted, HeldRows::Withheld(_))
            && matches!(supplied, HeldRows::Withheld(_))
            && matches!(obs, HeldRows::Withheld(_))
            && matches!(extent, NativeExtent::Filled)
            && Count::from(FilePlanServicePort::fact_cache(plan)) == before_partials
            && FilePlanServicePort::take_demanded_catalog(plan).0 == vec![Relation::Function]
            && FilePlanServicePort::take_demanded_catalog(plan)
                .0
                .is_empty(),
        "plan facts demand recording and draining mismatched",
    )
}

/// Verifies `CacheResetServicePort::{release_all, reset}` clears partials and lazy-fill state.
fn verify_cache_resets<I, R>(
    inputs_svc: &I,
    runner: &mut R,
    snapshot: &CatalogSnapshot,
    fact_cache: &mut FileFactCache<Store>,
) -> Result<(), ReplayError>
where
    I: FileInputsServicePort,
    R: RunServicePort<Store>,
{
    file_lend::expect_replay(
        LazyFillState::from(&*fact_cache) == LazyFillState::Failed
            && Count::from(&*fact_cache) != Count::from(0_usize),
        "expected recorded partial and lazy failure before release_all",
    )?;
    let mut reset_writes = runner.writes();
    let mut reset = I::Reset::from((inputs_svc, &mut reset_writes));
    CacheResetServicePort::release_all(&mut reset, fact_cache);
    file_lend::expect_replay(
        Count::from(&*fact_cache) == Count::from(0_usize)
            && LazyFillState::from(&*fact_cache) == LazyFillState::Clean
            && RelationCoverage::from((&*fact_cache, Relation::Function))
                == RelationCoverage::Complete,
        "release_all failed to clear partials and lazy-fill state",
    )?;
    FileCacheServicePort::record_unavailable(inputs_svc, fact_cache, Relation::Function);
    FileCacheServicePort::record_lazy_failure(inputs_svc, fact_cache, Relation::Function);
    file_lend::expect_replay(
        Count::from(&*fact_cache) == Count::from(1_usize)
            && LazyFillState::from(&*fact_cache) == LazyFillState::Failed,
        "failed to re-populate dirty state before CacheResetServicePort::reset",
    )?;
    CacheResetServicePort::reset(&mut reset, fact_cache, Count::from(snapshot.all.len()));
    let mut after_partials = RulePartials::default();
    file_lend::expect_replay(
        Count::from(&*fact_cache) == Count::from(0_usize)
            && LazyFillState::from(&*fact_cache) == LazyFillState::Clean
            && FileCacheServicePort::extend_partials_for(
                inputs_svc,
                fact_cache,
                Relation::Function,
                &mut after_partials,
            ) == Presence::Absent
            && after_partials.0.is_empty(),
        "CacheResetServicePort::reset failed to clear cache and partials",
    )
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
        let trees = fake_store::trees(Off);
        let mut tree = trees.empty();
        file_lend::expect_replay(
            tree.writer(Count::from(16))
                .finished()
                .kind_codes()
                .is_empty(),
            "empty tree writer finished with non-empty kind codes",
        )?;
        let dict_svc = worker::dictionaries(Off);
        verify_file_inputs_and_relations(tree.as_ref(), &trees, &dict_svc)?;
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
