//! Bind caller-selected engine, language, and loader collaborators together with workflow
//! configuration and instrumentation to construct the unified [`QueryUseCase`].

use crate::application::budget::factory as budget_factory;
use crate::application::budget::types::BudgetLimit;
use crate::application::pipeline::concepts::slot_observer::factory as slot_observer_factory;
use crate::application::pipeline::factory as pipeline_factory;
use crate::application::pipeline::types::{
    CorePipelineParts, PipelineDomain, SelectedCache, SelectedCorpus, SelectedRefusal,
    SelectedRuntime, SelectedSessionReport, SelectedStorage, UnclaimedPolicy,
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
    CachedPackRule, EncodedPack, PackBuildIdentity, PackBundle, PackFrameFault, PackGroup,
    PackGroupKey, PackVersion,
};
use crate::domain::route::concepts::engine_plan::factory as engine_plan_factory;
use crate::domain::route::concepts::engine_plan::interface::EnginePlanServicePort;
use crate::domain::route::factory as route_factory;
use crate::domain::route::interface::RouteServicePort;
use crate::inbound::use_cases::query::factory as query_use_case_factory;
use crate::inbound::use_cases::query::interface::QueryUseCase;
use crate::inbound::use_cases::query::types::{
    CacheSelection, ClosedWorkersLimit, CorpusSelection, MemorySelection, QueryConfig,
    QueryCrossFileWiring, QueryDiagnostic, QueryEvaluateWiring, QueryHeadingsSelection,
    QueryMemoryBytes, QueryWiring, RefusalAttribution, RefusalSelection, SchedulerSelection,
    SelectedHeadings, SessionReportSelection,
};
use crate::outbound::cache::adapters::{
    discard::factory as discard_cache, file::factory as file_cache, memory::factory as memory_cache,
};
use crate::outbound::cache::interface::CacheOutboundPort;
use crate::outbound::cache::types::{
    BuildIdentity, CacheBuild, CacheDirectory, CacheFailure, CacheLocation,
};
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
use crate::outbound::memory::types::{
    BudgetBasisPoints, MemoryBudget, MemoryBytes, MemoryFailure, SelectedMemory,
};
use crate::outbound::path_globs::adapters::globset::factory as globset_globs;
use crate::outbound::query_headings::adapters::empty::factory as empty_headings;
use crate::outbound::refusal::adapters::unspanned::factory as unspanned_refusal;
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
use ryo_engine::cross_file::concepts::carry::interface::CarryServicePort;
use ryo_engine::cross_file::concepts::evaluate::factory as evaluate_factory;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use ryo_engine::cross_file::concepts::population::interface::PopulationServicePort;
use ryo_engine::cross_file::concepts::project_collect::interface::ProjectCollectServicePort;
use ryo_engine::cross_file::concepts::readiness::interface::ReadinessServicePort;
use ryo_engine::cross_file::concepts::repeats::interface::RepeatsServicePort;
use ryo_engine::cross_file::types::{CrossFileWorkers, ShardCount};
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
    wiring: QueryWiring<Visit, Lend, Openers, Population, Dictionaries, Language, Load, Snapshots>,
    cross_file: QueryCrossFileWiring<A, Transfer, Collect, Frame, Readers>,
    evaluate: QueryEvaluateWiring<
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
    let evaluate_svc = evaluate_factory::new(
        evaluate.services,
        evaluate.completeness,
        evaluate.locate,
        budget.clone(),
        kit.clone(),
        wiring.dictionaries.clone(),
        evaluate.trees,
    );
    let cross_file_workers = CrossFileWorkers {
        stores: cross_file.stores,
        carry: cross_file.carry,
        project_collect: cross_file.project_collect,
        framing: cross_file.framing,
        evaluate: evaluate_svc,
        last_reader: cross_file.last_reader,
    };
    let scheduler = build_scheduler(config.scheduler, kit.clone());
    let spread_cap = match config.closed_workers {
        ClosedWorkersLimit::Capped(workers) => {
            ShardCap::Max(ShardCount::from(workers.0.max(1_u32)))
        }
        ClosedWorkersLimit::SchedulerWidth => ShardCap::Unlimited,
    };
    let spread = spread_factory::new(scheduler.clone(), spread_cap, kit.clone());
    let cross_file_svc = ryo_engine::cross_file::factory::new(
        wiring.population,
        cross_file_workers,
        wiring.dictionaries,
        spread,
        kit.clone(),
    );
    let route = route_factory::new::<Stores, Population::Population, Visit::Locate, Openers, I>(
        wiring.openers,
        kit.clone(),
    );
    let scan = ryo_engine::factory::new(
        ryo_engine::demand::factory::new(kit.clone()),
        wiring.visit,
        wiring.lend,
        route.scan_family(),
        kit.clone(),
    );
    let load = build_load_adapter(
        wiring.load,
        wiring.snapshots,
        PackCachePolicy::from(config.pack_cache),
        kit.clone(),
    );
    let refusal = match refusal {
        RefusalSelection::Unspanned => SelectedRefusal::Port(unspanned_refusal::new(kit.clone())),
        RefusalSelection::Custom(explain_refusal) => {
            SelectedRefusal::Custom(wrap_custom_refusal(explain_refusal))
        }
    };
    let headings = match headings {
        QueryHeadingsSelection::Empty => SelectedHeadings::Port(empty_headings::new(kit.clone())),
        QueryHeadingsSelection::Custom(resolve_headings) => {
            SelectedHeadings::Custom(resolve_headings)
        }
    };
    let domain = build_pipeline_domain(route, kit.clone());
    let core = CorePipelineParts {
        scan,
        cross_file: cross_file_svc,
        language: wiring.language,
        load,
        path_globs: globset_globs::new(kit.clone()),
    };
    let corpus = Arc::new(build_corpus(config.corpus, kit.clone()));
    let observer_host = slot_observer_factory::new(
        Arc::clone(&corpus),
        Arc::clone(&domain.answer_codec),
        kit.clone(),
    );
    let storage = SelectedStorage {
        corpus,
        observer_host,
        cache: build_cache(config.cache, kit.clone()),
    };
    let runtime = SelectedRuntime {
        session_report: build_session_report(config.session_report, kit.clone()),
        refusal,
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
fn build_scheduler<I>(
    selection: SchedulerSelection,
    kit: I,
) -> SelectedScheduler<Arc<impl SchedulerOutboundPort>, Arc<impl SchedulerOutboundPort>>
where
    I: Instruments,
{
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
fn build_corpus<I>(
    selection: CorpusSelection,
    kit: I,
) -> SelectedCorpus<impl CorpusOutboundPort, impl CorpusOutboundPort>
where
    I: Instruments,
{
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
fn build_cache<I>(
    selection: CacheSelection,
    kit: I,
) -> SelectedCache<impl CacheOutboundPort, impl CacheOutboundPort, impl CacheOutboundPort>
where
    I: Instruments,
{
    match selection {
        CacheSelection::Discard => SelectedCache::Discard(discard_cache::new(kit)),
        CacheSelection::Memory => SelectedCache::Memory(memory_cache::new(kit)),
        CacheSelection::FileRunning { directory } => SelectedCache::File(file_cache::new(
            CacheLocation {
                directory: CacheDirectory(directory),
                build: CacheBuild::Running,
            },
            kit,
        )),
        CacheSelection::FileExplicit { directory, build } => SelectedCache::File(file_cache::new(
            CacheLocation {
                directory: CacheDirectory(directory),
                build: CacheBuild::Explicit(BuildIdentity::from(build.0)),
            },
            kit,
        )),
        CacheSelection::FileUnavailable { directory, failure } => {
            SelectedCache::File(file_cache::new(
                CacheLocation {
                    directory: CacheDirectory(directory),
                    build: CacheBuild::Unavailable(CacheFailure::from(failure.0)),
                },
                kit,
            ))
        }
    }
}

/// Builds the selected session-report adapter bundle.
fn build_session_report<I>(
    selection: SessionReportSelection,
    kit: I,
) -> SelectedSessionReport<
    impl SessionReportOutboundPort,
    impl SessionReportOutboundPort,
    impl SessionReportOutboundPort,
>
where
    I: Instruments,
{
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
fn build_memory_probe<I>(
    selection: MemorySelection,
    kit: I,
) -> ConfiguredMemory<impl MemoryOutboundPort>
where
    I: Instruments,
{
    match selection {
        MemorySelection::SysinfoUnbounded => ConfiguredMemory {
            memory: SelectedMemory::Port(sysinfo_memory::new(MemoryBudget::Unbounded, kit)),
            limit: BudgetLimit::Fixed(MemoryBytes::from(u64::MAX)),
        },
        MemorySelection::SysinfoMachine => ConfiguredMemory {
            memory: SelectedMemory::Port(sysinfo_memory::new(MemoryBudget::Machine, kit)),
            limit: BudgetLimit::Probed,
        },
        MemorySelection::SysinfoBytes(bytes) => ConfiguredMemory {
            memory: SelectedMemory::Port(sysinfo_memory::new(
                MemoryBudget::Bytes(MemoryBytes::from(bytes.0)),
                kit,
            )),
            limit: BudgetLimit::Fixed(MemoryBytes::from(bytes.0)),
        },
        MemorySelection::SysinfoFractionBps(bps) => ConfiguredMemory {
            memory: SelectedMemory::Port(sysinfo_memory::new(
                MemoryBudget::FractionOfTotal(BudgetBasisPoints::from(bps.0)),
                kit,
            )),
            limit: BudgetLimit::Probed,
        },
        MemorySelection::Fixed { budget, resident } => ConfiguredMemory {
            memory: SelectedMemory::Fixed {
                budget: map_memory_reading(budget),
                resident: map_memory_reading(resident),
            },
            limit: BudgetLimit::Probed,
        },
    }
}

/// Assembles the domain services bundle shared by one query pipeline session.
fn build_pipeline_domain<Rt, I>(
    route: Rt,
    kit: I,
) -> PipelineDomain<
    impl AdmitServicePort,
    Arc<impl AnswerCodecServicePort>,
    impl KeyInputsServicePort,
    impl BatchDecodeServicePort<Kit = I>,
    Rt,
    impl EnginePlanServicePort,
    impl CatalogServicePort + Send + Sync,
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
        admit,
        answer_codec,
        key_inputs,
        batch_decode,
        route,
        engine_plan,
        catalog_snapshot,
        catalog: cat,
    }
}

/// Builds the static relation catalog bound to `kit`.
fn build_catalog<I>(kit: I) -> impl CatalogServicePort + Send + Sync
where
    I: Instruments,
{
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
fn build_pack_key_fn<I>(
    pack_version: PackVersion,
    kit: I,
) -> impl Fn(&LoadBuildIdentity, &LoadGroup<'_>) -> PackKeyBytes + Send + Sync
where
    I: Instruments,
{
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
        Err(fault) => Err(map_pack_frame_fault(fault)),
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
        Err(fault) => Err(map_pack_frame_fault(fault)),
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

/// Wraps a caller-supplied refusal callback without capturing outer factory type parameters.
fn wrap_custom_refusal<Rf>(
    explain_refusal: Rf,
) -> impl Fn(&RyoQlQuery, &[HostedRelation]) -> Refusal + Send + Sync
where
    Rf: Fn(&RyoQlQuery, &[HostedRelation]) -> RefusalAttribution + Send + Sync,
{
    move |query: &RyoQlQuery, hosted: &[HostedRelation]| {
        Refusal::from(explain_refusal(query, hosted))
    }
}

/// Converts one fixed memory reading from public boundary DTOs into outbound memory types.
fn map_memory_reading(
    reading: Result<QueryMemoryBytes, QueryDiagnostic>,
) -> Result<MemoryBytes, MemoryFailure> {
    match reading {
        Ok(bytes) => Ok(MemoryBytes::from(bytes.0)),
        Err(reason) => Err(MemoryFailure::from(reason.0)),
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

/// Maps a domain `.ryopack` framing fault into its outbound load equivalent.
const fn map_pack_frame_fault(fault: PackFrameFault) -> LoadPackFault {
    match fault {
        PackFrameFault::InvalidOrdinal => LoadPackFault::InvalidOrdinal,
        PackFrameFault::SnapshotRefused => LoadPackFault::SnapshotRefused,
        PackFrameFault::InvalidHeader => LoadPackFault::InvalidHeader,
        PackFrameFault::Truncated => LoadPackFault::Truncated,
        PackFrameFault::InvalidUtf8 => LoadPackFault::InvalidUtf8,
        PackFrameFault::BuildMismatch => LoadPackFault::BuildMismatch,
        PackFrameFault::KeyMismatch => LoadPackFault::KeyMismatch,
        PackFrameFault::InvalidPayload => LoadPackFault::InvalidPayload,
        PackFrameFault::InvalidDomain => LoadPackFault::InvalidDomain,
    }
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
