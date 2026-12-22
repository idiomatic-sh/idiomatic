//! Bind caller-selected engine, language, and loader collaborators together with workflow
//! configuration and instrumentation to construct the unified [`QueryUseCase`].

use crate::application::budget::factory as budget_factory;
use crate::application::budget::types::BudgetLimit;
use crate::application::pipeline::concepts::slot_observer::factory as slot_observer_factory;
use crate::application::pipeline::factory as pipeline_factory;
use crate::application::pipeline::types::SchedulerVerification;
use crate::application::pipeline::types::{
    CorePipelineParts, Engines, Inventory, Loading, PipelineAdmission, PipelineAnswers,
    PipelineDomain, PipelineRouting, Planning, Reporting, RuleSelection, ScopeKeys, SelectedCache,
    SelectedCorpus, SelectedRefusal, SelectedRuntime, SelectedSessionReport, SelectedStorage,
    UnclaimedPolicy,
};
use crate::application::spread::factory as spread_factory;
use crate::application::spread::types::ShardCap;
use crate::domain::admit::factory as admit_factory;
use crate::domain::admit::interface::AdmitServicePort;
use crate::domain::answer_codec::concepts::key_inputs::factory as key_inputs_factory;
use crate::domain::answer_codec::concepts::key_inputs::interface::KeyInputsServicePort;
use crate::domain::answer_codec::factory as answer_codec_factory;
use crate::domain::answer_codec::interface::AnswerCodecServicePort;
use crate::domain::decode::concepts::batch_decode::factory as batch_decode_factory;
use crate::domain::decode::concepts::batch_decode::interface::BatchDecodeServicePort;
use crate::domain::decode::factory as decode_factory;
use crate::domain::pack_cache::concepts::frame_codec::interface::FrameCodecServicePort;
use crate::domain::pack_cache::concepts::pack_key::interface::PackKeyServicePort;
use crate::domain::pack_cache::concepts::{
    call_args_codec, call_codec, frame_codec, operator_codec, pack_key, pack_wire, prefix_codec,
    prefix_pattern_codec, prepared_codec, program_codec, step_codec,
};
use crate::domain::pack_cache::types::{
    CachedPackRule, EncodedPack, PackBuildIdentity, PackBundle, PackGroup, PackGroupKey,
    PackVersion,
};
use crate::domain::route::concepts::engine_plan::factory as engine_plan_factory;
use crate::domain::route::concepts::engine_plan::interface::EnginePlanServicePort;
use crate::domain::route::factory as route_factory;
use crate::domain::route::interface::RouteServicePort;
use crate::inbound::use_cases::query::errors::QueryError;
use crate::inbound::use_cases::query::factory as query_use_case_factory;
use crate::inbound::use_cases::query::interface::QueryUseCase;
use crate::inbound::use_cases::query::types::{
    Boundary, QueryBuildIdentity, QueryCacheKeepOutcome, QueryCacheSnapshot, QueryKeptScopes,
    QueryLookup, QueryStore,
};
use crate::inbound::use_cases::query::types::{
    CachePolicy, CacheSelection, CorpusSelection, MemoryPolicy, MemorySelection, QueryConfig,
    QueryCrossFileWiring, QueryDiagnostic, QueryEvaluateWiring, QueryEvaluation, QueryFiles,
    QueryHeadingsSelection, QueryLanguages, QueryLocations, QueryPacks, QueryPrograms,
    QueryProjects, QueryReaders, QuerySources, QueryTransfer, QueryWiring, QueryWorkersSetup,
    RefusalAttribution, RefusalSelection, SchedulerSelection, SelectedHeadings,
    SessionReportSelection,
};
use crate::outbound::cache::adapters::{
    discard::factory as discard_cache, file::factory as file_cache, memory::factory as memory_cache,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::Kept;
use crate::outbound::corpus::adapters::{
    ignore::factory as ignore_corpus, memory::factory as memory_corpus,
};
use crate::outbound::corpus::interface::CorpusOutboundPort;
use crate::outbound::corpus::types::{CorpusFile, SkippedDirectories};
use crate::outbound::load::adapters::programs::factory as programs_load;
use crate::outbound::load::interface::LoadOutboundPort;
use crate::outbound::load::types::{
    LoadBuildIdentity, LoadGroup, LoadGroupKey, LoadPackBytes, LoadPackFault, PackCachePolicy,
    PackKeyBytes,
};
use crate::outbound::memory::adapters::sysinfo::factory as sysinfo_memory;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::SelectedMemory;
use crate::outbound::path_globs::adapters::globset::factory as globset_globs;
use crate::outbound::query_headings::adapters::empty::factory as empty_headings;
use crate::outbound::refusal::adapters::unspanned::factory as unspanned_refusal;
use crate::outbound::refusal::interface::RefusalOutboundPort;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::adapters::{
    rayon_over::factory as rayon_scheduler, sequential::factory as sequential_scheduler,
};
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::{SchedulerFailure, SelectedScheduler, WorkersAsked};
use crate::outbound::session_report::adapters::{
    check_session_line::factory as check_session_line_report,
    node_counters_event::factory as node_counters_event_report, off::factory as off_session_report,
};
use crate::outbound::session_report::interface::SessionReportOutboundPort;
use core::ops::Deref;
use instrumentation::Instruments;
use ryo_engine::answers::interface::AnswersServicePort;
use ryo_engine::completeness::interface::CompletenessServicePort;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::carry::interface::CarryServicePort;
use ryo_engine::cross_file::concepts::evaluate::factory as evaluate_factory;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use ryo_engine::cross_file::concepts::readiness::interface::ReadinessServicePort;
use ryo_engine::cross_file::concepts::repeats::interface::RepeatsServicePort;
use ryo_engine::cross_file::types::CrossFileWorkers;

use ryo_engine::file_lend::interface::FileLendServicePort;
use ryo_engine::file_visit::interface::FileVisitServicePort;
use ryo_engine::scan::concepts::catalog_snapshot::interface::CatalogSnapshotServicePort as _;
use ryo_engine::whole_file_openers::interface::WholeFileOpenersServicePort;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{LoadRequest, LoadedRules, Programs};
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::program_snapshot::types::{ProgramsRestoreFault, ProgramsSnapshot};
use ryo_relations::catalog::interface::CatalogServicePort;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::ColumnName;
use ryo_table::tables::interface::TablesServicePort;
use ryo_tree::locate::interface::LocateServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;
use std::sync::OnceLock;

/// Build the unified query workflow bound to caller-selected engine, language, and loader
/// services, pure-data adapter selections, optional refusal/heading callbacks, and instruments.
///
/// The implementation and its constructor are private.
///
/// ```compile_fail,E0603
/// use ryo_query::inbound::use_cases::query::use_case::QueryUseCaseImpl;
/// ```
#[must_use = "invoke the constructed QueryUseCase"]
pub fn new<
    A,
    Stores,
    Visit,
    Lend,
    Openers,
    Population,
    Transfer,
    Collect,
    Frame,
    EvalFrame,
    Validation,
    Reuse,
    Answers,
    R,
    W,
    Policy,
    Op,
    OpRef,
    Locate,
    Trees,
    Readers,
    Dictionaries,
    Language,
    Load,
    Snapshots,
    Rf,
    Hd,
    I,
>(
    wiring: Inputs<Visit, Lend, Openers, Population, Dictionaries, Language, Load, Snapshots>,
    cross_wiring: TransferInputs<A, Transfer, Collect, Frame, Readers>,
    evaluate: EvaluatorInputs<
        Stores,
        EvalFrame,
        Validation,
        Reuse,
        Answers,
        R,
        Policy,
        OpRef,
        Locate,
        Trees,
    >,
    config: QueryConfig,
    refusal: RefusalSelection<Rf>,
    headings: QueryHeadingsSelection<Hd>,
    kit: I,
) -> impl QueryUseCase
where
    I: Instruments,
    A: Deref<Target = Stores> + Send + Sync,
    Stores: TablesServicePort + Send + Sync,
    Population: PopulationServicePort<Instruments = I> + Send + Sync,
    Population::Population: 'static,
    Transfer: CarryServicePort<Dictionaries>,
    Collect: ProjectCollectServicePort,
    Frame: FramingServicePort<I>,
    EvalFrame: FramingServicePort<I>,
    Validation: ReadinessServicePort,
    Reuse: RepeatsServicePort,
    Answers: AnswersServicePort + Send + Sync,
    R: Fn(Stores::Store) -> W + Send + Sync,
    W: RunServicePort<Stores::Store>,
    Policy: CompletenessServicePort + Send + Sync,
    Op: OperatorCatalogServicePort,
    OpRef: Deref<Target = Op> + Send + Sync,
    Locate: LocateServicePort + Clone + Send + Sync,
    Trees: TreesServicePort,
    Readers: LastReaderServicePort,
    Dictionaries: InternServicePort<Instruments = I> + Clone,
    Visit: FileVisitServicePort<Stores>,
    Visit::Locate: Clone + Send + Sync,
    Lend: FileLendServicePort<Stores::Store, I>,
    Openers: WholeFileOpenersServicePort<Instruments = I> + Send + Sync,
    Language: LanguagePortServicePort<Instruments = I>,
    Load: LoadServicePort + Send + Sync,
    Snapshots: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    Rf: Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync,
    Hd: Fn(&RyoQlQuery) -> Result<Vec<ColumnName>, QueryDiagnostic> + Send + Sync,
{
    let memory_probe = build_memory_probe(config.memory, kit.clone());
    let budget = budget_factory::new(memory_probe.memory, memory_probe.limit, kit.clone());
    let evaluate = evaluate_factory::new(
        evaluate.engine.services,
        evaluate.engine.completeness,
        evaluate.source.locate,
        budget.clone(),
        kit.clone(),
        wiring.programs.languages.dictionaries.clone(),
        evaluate.source.trees,
    );
    let cross_file_workers = CrossFileWorkers {
        stores: cross_wiring.transfer.stores,
        carry: cross_wiring.transfer.carry,
        project_collect: cross_wiring.projects.project_collect,
        framing: cross_wiring.projects.readers.framing,
        evaluate,
        last_reader: cross_wiring.projects.readers.last_reader,
    };
    let scheduler = build_scheduler(config.scheduler, kit.clone());
    let spread = spread_factory::new(
        scheduler.clone(),
        ShardCap::from(config.closed_workers),
        kit.clone(),
    );
    let cross_file = ryo_engine::cross_file::factory::new(
        wiring.files.sources.population,
        cross_file_workers,
        wiring.programs.languages.dictionaries,
        spread,
        kit.clone(),
    );
    let route = route_factory::new::<Stores, Population::Population, Visit::Locate, Openers, I>(
        wiring.files.sources.openers,
        kit.clone(),
    );
    let scan = ryo_engine::factory::new(
        ryo_engine::demand::factory::new(kit.clone()),
        wiring.files.workers.visit,
        wiring.files.workers.lend,
        route.scan_family(),
        kit.clone(),
    );
    let load = build_load_adapter(
        wiring.programs.packs.load,
        wiring.programs.packs.snapshots,
        PackCachePolicy::from(config.pack_cache),
        kit.clone(),
    );
    let refusal = select_refusal(refusal, kit.clone());
    let headings = match headings {
        QueryHeadingsSelection::Empty => SelectedHeadings::Port(empty_headings::new(kit.clone())),
        QueryHeadingsSelection::Custom(resolve_headings) => {
            SelectedHeadings::Custom(resolve_headings)
        }
    };
    let domain = build_pipeline_domain(route, kit.clone());
    let core = CorePipelineParts {
        engines: Engines { scan, cross_file },
        rules: RuleSelection {
            language: wiring.programs.languages.language,
            loading: Loading {
                load,
                path_globs: globset_globs::new(kit.clone()),
            },
        },
    };
    let corpus = Arc::new(build_corpus(config.corpus, kit.clone()));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.admission.keys.answer_codec),
        kit.clone(),
    );
    let storage = SelectedStorage {
        inventory: Inventory {
            corpus,
            observer_host,
        },
        cache: build_cache(config.cache, kit.clone()),
    };
    let runtime = SelectedRuntime {
        reporting: Reporting {
            session_report: build_session_report(config.session_report, kit.clone()),
            refusal,
        },
        scheduler,
    };
    let pipeline = pipeline_factory::new(
        core,
        storage,
        runtime,
        domain,
        config.row_keeping,
        UnclaimedPolicy::from(config.unclaimed),
        kit.clone(),
    );
    let decode = decode_factory::new(ryo_engine::answers::factory::new(kit.clone()), kit.clone());
    query_use_case_factory::new(pipeline, headings, decode, budget, kit)
}

/// Single memory probe and effective cap shared across the entire query session.
struct ConfiguredMemory<M> {
    /// Memory probe or deterministic fixed readings wrapped once inside `BudgetService`.
    memory: SelectedMemory<M>,
    /// Fixed or probe-resolved resident-memory cap.
    limit: BudgetLimit,
}

/// Builds the selected scheduler adapter bundle.
fn build_scheduler(
    selection: SchedulerSelection,
    kit: impl Instruments,
) -> SelectedScheduler<Arc<impl SchedulerOutboundPort>, Arc<impl SchedulerOutboundPort>> {
    match selection {
        SchedulerSelection::Sequential => {
            SelectedScheduler::Sequential(Arc::new(sequential_scheduler::new(kit)))
        }
        SchedulerSelection::Rayon(workers) => SelectedScheduler::Rayon(Arc::new(
            rayon_scheduler::new(WorkersAsked::from(workers.0), kit),
        )),
        SchedulerSelection::Unavailable(reason) => {
            SelectedScheduler::Unavailable(SchedulerFailure::from(reason.0))
        }
    }
}

/// Builds the selected corpus adapter bundle.
fn build_corpus(
    selection: CorpusSelection,
    kit: impl Instruments,
) -> SelectedCorpus<impl CorpusOutboundPort, impl CorpusOutboundPort> {
    match selection {
        CorpusSelection::Disk {
            root,
            beside,
            skipped_directories,
        } => SelectedCorpus::Disk(
            ignore_corpus::new(
                root.clone(),
                beside.into_iter().map(CorpusFile::from).collect(),
                SkippedDirectories(skipped_directories),
                kit,
            ),
            root,
        ),
        CorpusSelection::DynamicDisk {
            beside,
            skipped_directories,
        } => SelectedCorpus::DynamicDisk(ignore_corpus::new(
            RootPath::from(String::new()),
            beside.into_iter().map(CorpusFile::from).collect(),
            SkippedDirectories(skipped_directories),
            kit,
        )),
        CorpusSelection::Memory { files, inventory } => SelectedCorpus::Memory(memory_corpus::new(
            files.into_iter().map(CorpusFile::from).collect(),
            inventory,
            kit,
        )),
    }
}

/// Builds the selected cache adapter bundle.
fn build_cache(
    selection: CacheSelection,
    kit: impl Instruments,
) -> SelectedCache<impl CacheOutboundPort, impl CacheOutboundPort, impl CacheOutboundPort> {
    match CachePolicy::from(selection) {
        CachePolicy::Discard => SelectedCache::Discard(discard_cache::new(kit)),
        CachePolicy::Memory => SelectedCache::Memory(memory_cache::new(kit)),
        CachePolicy::File(location) => SelectedCache::File(file_cache::new(location, kit)),
    }
}

/// Builds the selected session-report adapter bundle.
fn build_session_report(
    selection: SessionReportSelection,
    kit: impl Instruments,
) -> SelectedSessionReport<
    impl SessionReportOutboundPort,
    impl SessionReportOutboundPort,
    impl SessionReportOutboundPort,
> {
    match selection {
        SessionReportSelection::Off => SelectedSessionReport::Off(off_session_report::new(kit)),
        SessionReportSelection::CheckSessionLine => {
            SelectedSessionReport::CheckSessionLine(check_session_line_report::new(kit))
        }
        SessionReportSelection::NodeCountersEvent => {
            SelectedSessionReport::NodeCountersEvent(node_counters_event_report::new(kit))
        }
    }
}

/// Builds the single memory probe and effective limit shared across all query operations.
fn build_memory_probe(
    selection: MemorySelection,
    kit: impl Instruments,
) -> ConfiguredMemory<impl MemoryOutboundPort> {
    let policy = MemoryPolicy::from(selection);
    let memory = match policy.memory {
        SelectedMemory::Port(budget) => SelectedMemory::Port(sysinfo_memory::new(budget, kit)),
        SelectedMemory::Fixed { budget, resident } => SelectedMemory::Fixed { budget, resident },
    };
    ConfiguredMemory {
        memory,
        limit: policy.limit,
    }
}

/// Assembles the domain services bundle shared by one query pipeline session.
fn build_pipeline_domain<Rt, I>(
    route: Rt,
    kit: I,
) -> PipelineDomain<
    PipelineAdmission<
        impl AdmitServicePort,
        ScopeKeys<Arc<impl AnswerCodecServicePort>, impl KeyInputsServicePort>,
    >,
    QueryPlanning<
        Rt,
        impl EnginePlanServicePort,
        impl CatalogServicePort + Send + Sync,
        impl BatchDecodeServicePort<Kit = I>,
    >,
>
where
    Rt: RouteServicePort + Clone,
    I: Instruments,
{
    let cat = build_catalog(kit.clone());
    let admit = admit_factory::new(kit.clone());
    let answer_codec = Arc::new(answer_codec_factory::new(kit.clone()));
    let key_inputs = key_inputs_factory::new(answer_codec_factory::new(kit.clone()), kit.clone());
    let batch_decode = batch_decode_factory::new(
        decode_factory::new(ryo_engine::answers::factory::new(kit.clone()), kit.clone()),
        kit.clone(),
    );
    let engine_plan = engine_plan_factory::new(
        build_catalog(kit.clone()),
        ryo_relations::description::factory::new(kit.clone()),
        admit_factory::new(kit.clone()),
        route.clone(),
        kit.clone(),
    );
    let catalog_snapshot =
        ryo_engine::scan::concepts::catalog_snapshot::factory::new(build_catalog(kit.clone()), kit)
            .capture();
    PipelineDomain {
        admission: PipelineAdmission {
            admit,
            keys: ScopeKeys {
                answer_codec,
                key_inputs,
            },
        },
        planning: Planning {
            routing: PipelineRouting { route, engine_plan },
            answers: PipelineAnswers {
                catalog: cat,
                batch_decode,
                catalog_snapshot,
            },
        },
    }
}

/// Builds the static relation catalog bound to `kit`.
fn build_catalog(kit: impl Instruments) -> impl CatalogServicePort + Send + Sync {
    let desc = ryo_relations::description::factory::new(kit.clone());
    let vocab = ryo_relations::terms::factory::new(
        kit.clone(),
        ryo_relations::terms::collections::vocabularies::declaration_kind::factory::new(
            kit.clone(),
        ),
        ryo_relations::terms::collections::vocabularies::parameter_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::value_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::mapping_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_kind::factory::new(kit.clone()),
        ryo_relations::terms::collections::vocabularies::dependency_origin::factory::new(
            kit.clone(),
        ),
    );
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let writer = ryo_relations::row_writer::factory::new(kit.clone());
    let form = ryo_relations::form::factory::new(cells.clone(), writer.clone(), kit.clone());
    ryo_relations::factory::new(desc, vocab, cells, writer, form, kit)
}

/// Wires the programs load adapter together with the domain `.ryopack` key and frame codecs.
fn build_load_adapter<Load, Snap, I>(
    loader: Load,
    snapshots: Snap,
    policy: PackCachePolicy,
    kit: I,
) -> impl LoadOutboundPort
where
    Load: LoadServicePort + Send + Sync,
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let pack_version = pack_frame_version(&snapshots, &kit);
    programs_load::new(
        wrap_programs_loader(loader),
        policy,
        build_pack_key_fn(pack_version, kit.clone()),
        build_pack_encode_fn(snapshots.clone(), kit.clone()),
        build_pack_decode_fn(snapshots, kit.clone()),
        kit,
    )
}

/// Builds the `.ryopack` key closure locally so its mangled type carries only `<I>`.
fn build_pack_key_fn(
    pack_version: PackVersion,
    kit: impl Instruments,
) -> impl Fn(&LoadBuildIdentity, &LoadGroup<'_>) -> PackKeyBytes + Send + Sync {
    let pack_keys =
        pack_key::factory::new(build_catalog(kit.clone()), build_catalog(kit.clone()), kit);
    move |build, group| compute_outbound_group_key(&pack_keys, pack_version, build, group)
}

/// Builds the `.ryopack` encoder closure locally so its mangled type carries only `<Snap, I>`.
fn build_pack_encode_fn<Snap, I>(
    snapshots: Snap,
    kit: I,
) -> impl Fn(&LoadBuildIdentity, LoadGroupKey, &Programs) -> Result<LoadPackBytes, LoadPackFault>
+ Send
+ Sync
where
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let encoder = build_pack_frame_codec(snapshots, kit);
    move |build, key, programs| match encoder.encode_pack(
        &PackBuildIdentity(build.0.clone()),
        PackGroupKey(key.0),
        programs,
    ) {
        Ok(pack) => Ok(LoadPackBytes(pack.0)),
        Err(fault) => Err(LoadPackFault::from(fault)),
    }
}

/// Builds the `.ryopack` decoder closure locally so its mangled type carries only `<Snap, I>`.
fn build_pack_decode_fn<Snap, I>(
    snapshots: Snap,
    kit: I,
) -> impl Fn(LoadPackBytes, &LoadBuildIdentity, LoadGroupKey) -> Result<Programs, LoadPackFault>
+ Send
+ Sync
where
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let decoder = build_pack_frame_codec(snapshots, kit);
    move |bytes, build, key| match decoder.decode_pack(
        EncodedPack(bytes.0),
        &PackBuildIdentity(build.0.clone()),
        PackGroupKey(key.0),
    ) {
        Ok(loaded) => Ok(loaded),
        Err(fault) => Err(LoadPackFault::from(fault)),
    }
}

/// Resolves the active `.ryopack` schema version without expanding `FrameCodecService` into callers.
fn pack_frame_version<Snap, I>(snapshots: &Snap, kit: &I) -> PackVersion
where
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let codec = build_pack_frame_codec(snapshots.clone(), kit.clone());
    frame_codec_version(&codec)
}

/// Bind the refusal policy before constructing the batch.
fn select_refusal<Rf>(
    refusal: RefusalSelection<Rf>,
    kit: impl Instruments,
) -> SelectedRefusal<
    impl RefusalOutboundPort,
    impl Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync,
>
where
    Rf: Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync,
{
    match refusal {
        RefusalSelection::Unspanned => SelectedRefusal::Port(unspanned_refusal::new(kit)),
        RefusalSelection::Custom(explain) => {
            SelectedRefusal::Custom(move |query: &RyoQlQuery, hosted: &[HostedRelation]| {
                Refusal::from(explain(query, hosted))
            })
        }
    }
}
/// Wraps a `LoadServicePort` into a 1-generic closure so `LoadProgramsAdapter` stays compact.
fn wrap_programs_loader<Load>(loader: Load) -> impl Fn(LoadRequest<'_>) -> LoadedRules + Send + Sync
where
    Load: LoadServicePort + Send + Sync,
{
    move |req| loader.load(req)
}

/// Wraps a `ProgramSnapshotServicePort` into a minimal-generic snapshot restorer.
fn wrap_restore_programs<Snap, I>(
    snapshots: Snap,
) -> impl Fn(ProgramsSnapshot) -> Result<Programs, ProgramsRestoreFault> + Send + Sync
where
    Snap: ProgramSnapshotServicePort<Instruments = I> + Send + Sync,
    I: Instruments,
{
    move |snapshot| snapshots.restore_programs(snapshot)
}

/// Assembles the full domain `.ryopack` frame codec wired to program snapshots.
fn build_pack_frame_codec<Snap, I>(
    snapshots: Snap,
    instruments: I,
) -> impl FrameCodecServicePort<Instruments = I>
where
    Snap: ProgramSnapshotServicePort<Instruments = I> + Clone + Send + Sync,
    I: Instruments,
{
    let catalog = build_catalog(instruments.clone());
    let wire = pack_wire::factory::new(instruments.clone());
    let ops = operator_codec::factory::new(wire.clone(), catalog, instruments.clone());
    let args = call_args_codec::factory::new(wire.clone(), ops.clone(), instruments.clone());
    let calls = call_codec::factory::new(wire.clone(), ops.clone(), args, instruments.clone());
    let steps = step_codec::factory::new(wire.clone(), ops.clone(), instruments.clone());
    let patterns =
        prefix_pattern_codec::factory::new(wire.clone(), ops.clone(), instruments.clone());
    let prefixes =
        prefix_codec::factory::new(wire.clone(), ops.clone(), patterns, instruments.clone());
    let plans = prepared_codec::factory::new(
        wire.clone(),
        ops.clone(),
        calls.clone(),
        steps,
        prefixes,
        instruments.clone(),
    );
    let payload = program_codec::factory::new(
        wire,
        ops,
        calls,
        plans,
        snapshots.clone(),
        instruments.clone(),
    );
    frame_codec::factory::new(payload, wrap_restore_programs(snapshots), instruments)
}

/// Computes the outbound `.ryopack` canonical key bytes for one [`LoadGroup`].
fn compute_outbound_group_key<K>(
    keys: &K,
    version: PackVersion,
    build: &LoadBuildIdentity,
    group: &LoadGroup<'_>,
) -> PackKeyBytes
where
    K: PackKeyServicePort,
{
    let domain_build = PackBuildIdentity(build.0.clone());
    let rule_vecs: Vec<Vec<CachedPackRule<'_>>> = group
        .packs
        .iter()
        .map(|pack| {
            pack.rules
                .iter()
                .map(|rule| CachedPackRule {
                    rule: rule.rule,
                    role: rule.role,
                    text: rule.text,
                    parameters: rule.parameters,
                    observes: rule.observes,
                    ordinal: rule.ordinal,
                    tables: rule.tables,
                })
                .collect()
        })
        .collect();
    let bundles: Vec<PackBundle<'_>> = group
        .packs
        .iter()
        .zip(&rule_vecs)
        .map(|(pack, rules)| PackBundle {
            modules: pack.modules,
            rules: rules.as_slice(),
        })
        .collect();
    let domain_group = PackGroup {
        packs: bundles.as_slice(),
        hosted: group.hosted,
        languages: group.languages,
    };
    PackKeyBytes(
        keys.compute_group_key(version, &domain_build, &domain_group)
            .0,
    )
}

/// Reads the associated `VERSION` constant from a concrete [`FrameCodecServicePort`] value.
const fn frame_codec_version<F>(_codec: &F) -> PackVersion
where
    F: FrameCodecServicePort,
{
    F::VERSION
}

impl SchedulerSelection {
    /// Probe the configured owner and workers.
    ///
    /// # Errors
    /// Returns the selected scheduler's initialization or dispatch error.
    pub fn verify_scheduler(self, kit: impl Instruments) -> Result<(), QueryError> {
        SchedulerVerification::from(&build_scheduler(self, kit))
            .0
            .map_err(|error| Boundary::from(error).0)
    }
}

impl CacheSelection {
    /// Open the findings store on first use, independently of query execution.
    #[must_use = "retain the store across requests"]
    pub fn open(
        self,
        kit: impl Instruments,
    ) -> QueryCacheStore<
        impl Fn() -> QueryStoreResult<QueryCacheSnapshot> + Send + Sync,
        impl Fn() -> QueryStoreResult<QueryBuildIdentity> + Send + Sync,
        impl Fn(QueryKeptScopes) -> QueryStoreResult<QueryCacheKeepOutcome> + Send + Sync,
    > {
        let store = Arc::new(OnceLock::new());
        let get = move || {
            Arc::clone(store.get_or_init(|| Arc::new(build_cache(self.clone(), kit.clone()))))
        };
        let read = get.clone();
        let identify = get.clone();
        QueryStore {
            lookup: QueryLookup {
                read: move || {
                    let cache = read();
                    Boundary::from((cache.persistence(), cache.read())).0
                },
                identity: move || Boundary::from(identify().build_identity()).0,
            },
            keep: move |scopes: QueryKeptScopes| {
                let cache = get();
                Boundary::from((cache.persistence(), cache.keep(&Kept::from(scopes.0)))).0
            },
        }
    }
}

/// Routing, catalog, and answer services shared across a session.
type QueryPlanning<R, E, C, D> = Planning<PipelineRouting<R, E>, PipelineAnswers<C, D>>;

/// Fallible response from the selected store.
type QueryStoreResult<T> = Result<T, QueryError>;

/// Typed operations over a single lazily opened findings store.
type QueryCacheStore<R, B, W> = QueryStore<QueryLookup<R, B>, W>;

/// Caller-selected services used by the query factory.
type Inputs<V, L, O, P, D, G, C, S> = QueryWiring<
    QueryFiles<QueryWorkersSetup<V, L>, QuerySources<O, P>>,
    QueryPrograms<QueryLanguages<D, G>, QueryPacks<C, S>>,
>;

/// Caller-selected services used by the query factory.
type TransferInputs<A, Transfer, Collect, Frame, Readers> = QueryCrossFileWiring<
    QueryTransfer<A, Transfer>,
    QueryProjects<Collect, QueryReaders<Frame, Readers>>,
>;

/// Caller-selected services used by the query factory.
type EvaluatorInputs<S, F, V, U, A, R, P, O, L, T> = QueryEvaluateWiring<
    QueryEvaluation<EvaluationServices<S, F, V, U, A>, CompletenessParts<R, P, O>>,
    QueryLocations<L, T>,
>;
