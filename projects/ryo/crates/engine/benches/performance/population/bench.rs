//! Capture-backed module identity tables and screening witnesses.
use crate::{
    corpus,
    fake_store::Store,
    graph, programs,
    walk::{EmptyHost, UNDECLARED_SCOPE},
    worker,
    workers::{self, BenchMissing},
};
use instrumentation::{Instruments, Off, recording::Recorder};
use rustc_hash::FxHashMap;
use ryo_engine::completeness;
use ryo_engine::cross_file::concepts::{
    carry::{self, interface::CarryServicePort},
    evaluate::interface::EvaluateServicePort,
    joined::{
        interface::JoinedServicePort,
        types::{PhaseInputs, PhaseResources},
    },
    packing::{
        self,
        interface::{CarryNumbersServicePort, PackServicePort, PackingServicePort},
    },
    population::{
        self,
        interface::{PopulationReadServicePort as _, PopulationServicePort},
        types::{PopulationParts, ProjectSourceParts},
    },
    project_collect::{self, interface::ProjectCollectServicePort},
    project_writing::{
        self,
        interface::{ProjectTablesWriterServicePort, ProjectWritingServicePort},
    },
};
use ryo_engine::cross_file::interface::PopulationReachServicePort as _;
use ryo_engine::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot};
use ryo_engine::project_tables::{
    interface::{FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort},
    types::{FileTablesRequest, WitnessAvailability},
};
use ryo_engine::scan::types::FileLanguage;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::{
    concepts::symbol_table::{interface::SymbolTableServicePort, types::Symbols},
    types::{
        ByteSlice, Bytes, FilePath, GivenProjectInventory, ProjectEntries, RootPath, SourcePath,
    },
};
use ryo_language::connection::{
    concepts::{
        language_port::{
            errors::LanguageError,
            interface::LanguagePortServicePort as LanguagePort,
            types::{ManifestReading, ProjectAnswer, ProjectToRead},
        },
        project_rows::types::ProjectFileRows,
        vocabulary::types::{LinkedNames, UnknownReasons},
        walk_engine::interface::WalkEngineServicePort,
    },
    types::LanguageConnection,
};
use ryo_operators::{
    file_resources::interface::FileResourcesServicePort as _,
    operator_catalog::{
        errors::RenderContext, interface::OperatorCatalogServicePort as OperatorCatalog,
    },
    plan_inputs::interface::PlanInputsServicePort as _,
    prepare::types::{
        BoundObservationPlace, FrontierPlace, HostedNumber, InputNumber, ObservationBindingId,
        RuleOrdinal,
    },
    render_rows::{
        interface::RenderRowsServicePort as _,
        types::{RenderOutcome, RenderRequest},
    },
    run::types::{HeldRows, NativeExtent, RunPhase},
    steps::types::RelationInput,
    worker_frame::interface::WorkerFrameServicePort as _,
    worker_write::interface::WorkerWriteServicePort as _,
};
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::schema::WorkspaceMemberRow;
use ryo_relations::catalog::{
    interface::CatalogServicePort, schema::ModuleIdentityRow, types::Relation,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::{interface::InternServicePort, types::Dictionary};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId, TextLookup};
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellWord, Count, NameText, Position, RowCount, RowNumber};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::{
    tree_lookup::interface::TreeLookupServicePort as _, tree_read::types::FileColumns,
    trees::interface::TreesServicePort,
};
use std::{marker::PhantomData, path::Path, sync::Arc};
/// Corpus-backed [`LanguagePort`] emitting `WorkspaceMemberRow`s from manifest inventories.
pub(crate) struct BenchLanguagePort<I, W, S>(
    pub(crate) Vec<(u32, u32)>,
    pub(crate) PhantomData<I>,
    pub(crate) [LanguageConnection<W, EmptyHost>; 0],
    pub(crate) Arc<S>,
);
impl<I: Instruments, W: WalkEngineServicePort, S: SymbolTableServicePort + Send + Sync> LanguagePort
    for BenchLanguagePort<I, W, S>
{
    type Walk = W;
    type Project = EmptyHost;
    type Instruments = I;
    fn connections(&self) -> &[LanguageConnection<W, EmptyHost>] {
        &self.2
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }
    fn project(
        &self,
        project: &ProjectToRead<'_>,
        symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        if project.wanted.contains(&Relation::ModuleIdentity) {
            for (index, file_path) in project.files.iter().enumerate() {
                let source = file_path.as_ref();
                let parsed_path = Path::new(source);
                let module = parsed_path
                    .file_stem()
                    .and_then(|part| part.to_str())
                    .unwrap_or_default();
                let package = parsed_path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|part| part.to_str())
                    .unwrap_or_default();
                let root = parsed_path
                    .iter()
                    .next()
                    .and_then(|part| part.to_str())
                    .unwrap_or_default();
                let mut name = |text: &str| {
                    self.3
                        .intern_derived(symbols, ByteSlice::from(&b""[..]), NameText::from(text))
                };
                Rows::<ModuleIdentityRow>::write(
                    rows,
                    ModuleIdentityRow {
                        file: FileId::from(u32::try_from(index).unwrap_or(u32::MAX)),
                        path: name(source),
                        module_name: name(module),
                        package_name: name(package),
                        package_root_name: name(root),
                    },
                );
            }
        }
        let limit = u32::try_from(project.files.len()).unwrap_or(u32::MAX);
        for &(ws, member) in &self.0 {
            if ws < limit && member < limit {
                Rows::<WorkspaceMemberRow>::write(
                    rows,
                    WorkspaceMemberRow {
                        workspace: FileId::from(ws),
                        package: FileId::from(member),
                    },
                );
            }
        }
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: project.observed_entries.as_ref().to_vec(),
        })
    }
    fn project_entries(&self, _: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }
    fn reads_manifest(&self, _: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Project the captured filenames into one module table for each worker.
pub(crate) struct FileTablesReplay;

/// Reuse the capture clock for every worker's file-local read.
pub(crate) fn bind(
    kit: &RecordingKit,
) -> (
    impl PopulationServicePort<Instruments = ComponentKit> + use<>,
    impl InternServicePort<Instruments = ComponentKit> + use<>,
) {
    let clock = kit.at_batch_point("cross_file.population.file_tables");
    let workers = workers::bind(clock.clone());
    let catalog = Arc::new(graph::relations(clock.clone()));
    let symbols = Arc::new(ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(clock.clone()),
        clock.clone(),
    ));
    let language = Arc::new(BenchLanguagePort(
        Vec::new(),
        PhantomData::<ComponentKit>,
        workers::empty_connections(&workers, crate::walk::corpus_numbered),
        Arc::clone(&symbols),
    ));
    let population = population::factory::new(
        PopulationParts {
            description: ryo_relations::description::factory::new(clock.clone()),
            projector: catalog.form(),
            sources: ProjectSourceParts {
                language,
                stores: Arc::new(Store::default()),
                catalog,
                symbols,
                dictionaries: workers.dictionaries.clone(),
            },
        },
        |parts, sub_kit| {
            project_writing::factory::new(
                Arc::clone(&parts.catalog),
                Arc::clone(&parts.symbols),
                parts.dictionaries.clone(),
                sub_kit,
            )
        },
        clock,
    );
    (population, workers.dictionaries)
}

/// One capture's prepared slices and caller's numbering.
pub(crate) struct Layout<P, D> {
    /// Project tables split by inventory file.
    population: P,
    /// Captured paths.
    files: Vec<FilePath>,
    /// Worker dictionary owner.
    dictionaries: D,
    /// Worker-local output store.
    store: Store,
}
/// One remapped file key and the four module spellings.
type Identity = (u32, [String; 4]);
impl<P, D> ReplayCase<RecordingKit, (P, D)> for FileTablesReplay
where
    P: PopulationServicePort<Instruments = ComponentKit> + 'static,
    D: InternServicePort<Instruments = ComponentKit> + 'static,
{
    const OPERATION: OperationId = OperationId::new("engine.cross_file.population.file_tables");
    type Prepared = Layout<P::Population, D>;
    type Expected = Vec<Identity>;
    type Output<'a> = Result<Vec<Identity>, ReplayError>;
    fn prepare(
        capture: &Capture,
        (provider, dictionaries): (P, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = corpus::decode_capture(capture)?;
        corpus::check_ops(
            capture,
            <Self as ReplayCase<RecordingKit, (P, D)>>::OPERATION,
            fixture.files.len(),
        )?;
        let mut expected = Vec::new();
        let mut files = Vec::new();
        for (i, file) in fixture.files.into_iter().enumerate() {
            let invalid = || ReplayError::new("expected a captured module inside a package");
            let (parent, leaf) = file.path.rsplit_once('/').ok_or_else(invalid)?;
            let package = parent.rsplit('/').next().ok_or_else(invalid)?;
            let root = parent.split('/').next().ok_or_else(invalid)?;
            let stem = leaf.rsplit_once('.').ok_or_else(invalid)?.0;
            let id = u32::try_from(i + 1).map_err(|err| ReplayError::new(err.to_string()))?;
            expected.push((
                id,
                [
                    file.path.clone(),
                    stem.to_owned(),
                    package.to_owned(),
                    root.to_owned(),
                ],
            ));
            files.push(FilePath::from(file.path));
        }
        let rule = RuleOrdinal::from(0);
        let population = P::Session::from((&provider, &BenchMissing)).build_project_population(
            &programs::identity_program(),
            &[rule],
            &ProjectInputs {
                root: &RootPath::from("/repo".to_owned()),
                authority: ProjectAuthority::Given,
                root_check: ProjectRoot::Usable,
                inventory: &files,
                scope: &UNDECLARED_SCOPE,
                given_inventory: &GivenProjectInventory::default(),
            },
        );
        if population.per_file(rule) != ProjectReach::PerFile {
            return Err(ReplayError::new(
                "module identity requires a file-local table",
            ));
        }
        Ok(Preparation {
            prepared: Layout {
                population,
                files,
                dictionaries,
                store: Store::default(),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        read_files(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "module-identity-rows",
            actual.and_then(|rows| {
                if &rows == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(
                        "project file rows differ from the captured paths",
                    ))
                }
            }),
        );
    }
}
/// Reads module identity witness and table rows for all captured project files.
fn read_files<P, D>(state: &mut Layout<P, D>) -> Result<Vec<Identity>, ReplayError>
where
    P: ProjectTablesServicePort<ComponentKit>,
    D: InternServicePort,
{
    let store = &mut state.store;
    let shape = store.prepare(&corpus::relation_shape(Relation::ModuleIdentity));
    let mut words = state.dictionaries.layer(&FrozenDictionary::default());
    let mut out = Vec::with_capacity(state.files.len());
    for (index, path) in state.files.iter().enumerate() {
        let file = FileId::from(
            u32::try_from(index + 1).map_err(|err| ReplayError::new(err.to_string()))?,
        );
        let source = SourcePath::from(path.as_ref());
        let mut witness = store.write(&shape, RowCount::from(1_usize));
        if WitnessServicePort::witness(
            P::Witness::from((&state.population, &mut witness)),
            Relation::ModuleIdentity,
            source,
            file,
            &mut words,
        ) != WitnessAvailability::Known
        {
            return Err(ReplayError::new("missing module witness"));
        }
        let mut output = [store.write(&shape, RowCount::from(1_usize))];
        let receipt = FileTablesServicePort::file_tables(
            P::File::from((&state.population, (&BenchMissing, &mut output[..]))),
            FileTablesRequest {
                file,
                path: source,
                notes: &Bytes::default(),
                language: FileLanguage::Unclaimed,
                wanted: &[Relation::ModuleIdentity],
                words: &mut words,
            },
        )
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let [actual] = output;
        let table = actual.finish();
        let proof = witness.finish();
        let row = decode_row(&words, &store.read(&table))?;
        let candidate = decode_row(&words, &store.read(&proof))?;
        store.release(table);
        store.release(proof);
        if !receipt.partial.is_empty()
            || usize::from(receipt.visit_projects) != 0
            || row != candidate
        {
            return Err(ReplayError::new(
                "witness and complete table must agree without a second visit",
            ));
        }
        out.push(row);
    }
    Ok(out)
}
/// Decodes one complete `ModuleIdentity` row from `actual` using `words`.
fn decode_row(
    words: &Dictionary,
    actual: &impl StoredReadServicePort,
) -> Result<Identity, ReplayError> {
    let malformed = || ReplayError::new("module table requires exactly one complete row");
    if usize::from(actual.rows()) != 1 || usize::from(actual.width()) != 5 {
        return Err(malformed());
    }
    let raw = |column: u32| {
        u32::try_from(u64::from(
            actual.cell(RowNumber::from(0_u32), ColumnNumber::from(column)),
        ))
        .map_err(|_err| malformed())
    };
    let spelling = |column: u32| {
        let id = raw(column)?;
        if u64::from(id) >= u64::from(TextCount::from(words)) {
            return Err(malformed());
        }
        String::from_utf8(<&[u8]>::from(TextBytes::from(&words[TextId::from(id)])).to_vec())
            .map_err(|_err| malformed())
    };
    Ok((
        raw(0)?,
        [spelling(1)?, spelling(2)?, spelling(3)?, spelling(4)?],
    ))
}

/// Constructs a [`PopulationServicePort`] instance for cross-file benchmarks.
pub(crate) fn build_bench_population<L, Cat, Sym, D, I>(
    language: Arc<L>,
    stores: Arc<Store>,
    catalog: Arc<Cat>,
    symbols: Arc<Sym>,
    dictionaries: D,
    instruments: I,
) -> impl PopulationServicePort<Instruments = I, Sources = ProjectSourceParts<L, Store, Cat, Sym, D>>
+ Send
+ Sync
where
    L: LanguagePort<Instruments = I>,
    Cat: CatalogServicePort + Send + Sync,
    Sym: SymbolTableServicePort + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments + Clone,
{
    population::factory::new(
        PopulationParts {
            description: ryo_relations::description::factory::new(instruments.clone()),
            projector: catalog.form(),
            sources: ProjectSourceParts {
                language,
                stores,
                catalog,
                symbols,
                dictionaries,
            },
        },
        |parts, kit| {
            project_writing::factory::new(
                Arc::clone(&parts.catalog),
                Arc::clone(&parts.symbols),
                parts.dictionaries.clone(),
                kit,
            )
        },
        instruments,
    )
}

/// Minimal identity carry-number mapper for verifying `CarryServicePort::packing`.
struct BenchCarryNumbers;
impl CarryNumbersServicePort for BenchCarryNumbers {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Ok(file)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Ok(word)
    }
}

/// Verifies `CarryServicePort::{dictionaries, packing}` over an opaque carry service.
fn verify_carry_contracts<D, C>(carry_svc: &C, stores: &Store) -> Result<(), ReplayError>
where
    D: InternServicePort,
    C: CarryServicePort<D>,
{
    let mut dict = CarryServicePort::dictionaries(carry_svc).layer(&FrozenDictionary::default());
    let probe = TextBytes::from(b"carry-probe".as_slice());
    let word = CarryServicePort::dictionaries(carry_svc).intern(&mut dict, probe);
    if CarryServicePort::dictionaries(carry_svc).text(&dict, word) != probe {
        return Err(ReplayError::new(
            "CarryServicePort::dictionaries failed round-trip lookup",
        ));
    }
    let mut runner = worker::runner(stores.worker(WorkerShare(Count::from(1))), Off);
    let sample_shape = corpus::relation_shape(Relation::WorkspaceMember);
    let sample_table = {
        let mut writes = runner.writes();
        let prep = writes.prepare(&sample_shape);
        let mut sink = writes.write(&prep, RowCount::from(1_usize));
        sink.row(&[CellWord::from(0_u64), CellWord::from(0_u64)]);
        sink.finish()
    };
    let mut nums = BenchCarryNumbers;
    let packed_block = {
        let mut packer = <C::Packing as PackingServicePort>::Session::<'_, _, _>::from((
            CarryServicePort::packing(carry_svc),
            runner.writes(),
            &mut nums,
        ));
        PackServicePort::pack(
            &mut packer,
            &sample_table,
            CellWord::from(0_u64),
            &[ColumnNumber::from(0_u32)],
        )
        .map_err(|err| ReplayError::new(format!("CarryServicePort::packing failed: {err:?}")))?
    };
    let reader =
        PackTablesServicePort::packed(&stores.worker(WorkerShare(Count::from(1))), &packed_block);
    if StoredReadServicePort::rows(&reader) != RowCount::from(1_usize) {
        return Err(ReplayError::new("CarryServicePort::packing row count"));
    }
    Ok(())
}

/// Verifies `ProjectTablesWriterServicePort::{open, pack_relations}` on an opaque writer service.
fn verify_project_writing_contracts<W>(writers: &W, stores: &Store) -> Result<(), ReplayError>
where
    W: ProjectWritingServicePort,
{
    let mut coord_store = stores.worker(WorkerShare(Count::from(2)));
    let mut writer_session =
        W::Tables::<'_, Store>::from((writers, (&mut coord_store, FxHashMap::default())));
    ProjectTablesWriterServicePort::open(&mut writer_session, &[Relation::WorkspaceMember]);
    if !ProjectTablesWriterServicePort::pack_relations(writer_session, &[Relation::WorkspaceMember])
        .map_err(|err| ReplayError::new(format!("pack_relations failed: {err:?}")))?
        .0
        .contains_key(&Relation::WorkspaceMember)
    {
        return Err(ReplayError::new("pack_relations missing WorkspaceMember"));
    }
    Ok(())
}

/// Verifies `PopulationServicePort` accessors with a recording population service.
fn verify_population_accessors<P, Cat, Sym, L, D>(
    pop_svc: &P,
    programs: &Programs,
) -> Result<(), ReplayError>
where
    P: PopulationServicePort<
            Instruments = Recorder,
            Sources = ProjectSourceParts<L, Store, Cat, Sym, D>,
        >,
    Cat: CatalogServicePort,
{
    workers::verify_recorded_span(
        PopulationServicePort::instruments(pop_svc),
        instrumentation::point_literal(b"population.instruments_check"),
        "population.instruments_check",
        "PopulationServicePort",
    )?;
    let snap = PopulationServicePort::snapshot_catalog(pop_svc);
    let selected = PopulationServicePort::selected_project_relations(
        pop_svc,
        programs,
        &[RuleOrdinal::from(2)],
    );
    let [first] = selected.0.as_slice() else {
        return Err(ReplayError::new(
            "selected_project_relations expected 1 rule",
        ));
    };
    let sources_ok = !PopulationServicePort::sources(pop_svc)
        .catalog
        .all()
        .is_empty();
    let expected = snap.kinds.contains_key(&Relation::WorkspaceMember)
        && snap.names.contains_key(&Relation::WorkspaceMember)
        && sources_ok
        && first.rule == RuleOrdinal::from(2)
        && first.relations == [Relation::WorkspaceMember];
    if !expected {
        return Err(ReplayError::new(
            "PopulationServicePort contract check failed",
        ));
    }
    Ok(())
}

/// Verifies cross-file sub-service contracts (`carry`, `population`, `project_collect`, `project_writing`, `evaluate`).
pub(crate) fn verify_cross_file_contracts<Cat, Op>(
    catalog: &Arc<Cat>,
    operators: &Arc<Op>,
    programs: &Programs,
) -> Result<impl EvaluateServicePort<Store, Kit = Recorder> + use<Cat, Op>, ReplayError>
where
    Cat: CatalogServicePort + Send + Sync + 'static,
    Op: OperatorCatalog + Send + Sync + 'static,
{
    let kit = Recorder::default();
    let workers = workers::bind(kit.clone());
    let stores = Arc::new(Store::default());
    let carry_svc = carry::factory::new(
        kit.clone(),
        workers.dictionaries.clone(),
        packing::factory::new(kit.clone()),
    );
    verify_carry_contracts(&carry_svc, &stores)?;

    let symbols = Arc::new(ryo_language::author::concepts::symbol_table::factory::new(
        graph::terms(Off),
        Off,
    ));
    let writers = project_writing::factory::new(
        Arc::clone(catalog),
        Arc::clone(&symbols),
        workers.dictionaries.clone(),
        kit.clone(),
    );
    verify_project_writing_contracts(&writers, &stores)?;

    let language = Arc::new(BenchLanguagePort(
        Vec::new(),
        PhantomData::<Recorder>,
        workers::empty_connections(&workers, crate::walk::corpus_numbered),
        Arc::clone(&symbols),
    ));
    let pop_svc = build_bench_population(
        Arc::clone(&language),
        Arc::clone(&stores),
        Arc::clone(catalog),
        Arc::clone(&symbols),
        workers.dictionaries.clone(),
        kit.clone(),
    );
    verify_population_accessors(&pop_svc, programs)?;
    let collector = project_collect::factory::new(
        language,
        BenchMissing,
        kit.clone(),
        workers.dictionaries.clone(),
        writers,
        catalog.form(),
    );
    workers::verify_recorded_span(
        ProjectCollectServicePort::observer(&collector),
        instrumentation::point_literal(b"workers.project_collect_check"),
        "workers.project_collect_check",
        "ProjectCollectServicePort",
    )?;
    let evaluate = workers::build_bench_evaluate(
        &workers,
        stores,
        catalog,
        operators,
        completeness::factory::new(kit),
        workers.trees.clone(),
        workers.dictionaries.clone(),
    );
    workers::verify_recorded_span(
        EvaluateServicePort::observer(&evaluate),
        instrumentation::point_literal(b"workers.evaluate_observer_check"),
        "workers.evaluate_observer_check",
        "EvaluateServicePort",
    )?;
    Ok(evaluate)
}

/// Verifies `JoinedServicePort::{Inputs, Resources}` after-last-file contracts.
pub(crate) fn verify_joined_phase_contract<J, D, T>(
    joined: &J,
    dictionaries: &D,
    trees: &T,
    sample_path: &FilePath,
) -> Result<(), ReplayError>
where
    J: JoinedServicePort,
    D: InternServicePort,
    T: TreesServicePort,
{
    let (empty_tree, admitted) = (FileColumns::default(), [CellWord::from(0_u64)]);
    let (facts, hosted, frontiers) = Default::default();
    let inputs = J::Inputs::<'_, Store, _>::from((
        joined,
        PhaseInputs {
            admitted: &admitted,
            facts: &facts,
            hosted: &hosted,
            frontiers: &frontiers,
            empty_tree: &empty_tree,
            reader: trees.lookup(),
        },
    ));
    if inputs.tree_reader().kinds(&empty_tree).next().is_some() {
        return Err(ReplayError::new(
            "joined phase empty tree_reader reported unexpected kinds",
        ));
    }
    let phase = inputs.phase();
    let frontier = inputs.frontier(FrontierPlace {
        rule: RuleOrdinal::from(0_u32),
        input: InputNumber::from(0_usize),
    });
    let hosted_rows = inputs.hosted(HostedNumber::from(0_u32));
    let supplied = inputs.supplied(InputNumber::from(0_usize));
    let observation = inputs.observation(BoundObservationPlace {
        rule: RuleOrdinal::from(0_u32),
        input: ObservationBindingId::from(0_u32),
    });
    let native_extent = inputs.native_extent(RelationInput::from(0_u32));
    if !matches!(phase, RunPhase::AfterLastFile(subjects) if subjects.0 == admitted)
        || !matches!(frontier, HeldRows::Withheld(_))
        || !matches!(hosted_rows, HeldRows::Withheld(_))
        || !matches!(supplied, HeldRows::Withheld(_))
        || !matches!(observation, HeldRows::Withheld(_))
        || !inputs.kind_words().is_empty()
        || !inputs.text_kinds().is_empty()
        || !matches!(native_extent, NativeExtent::Filled)
    {
        return Err(ReplayError::new(
            "joined phase inputs diverged from after-last-file contract",
        ));
    }
    verify_joined_phase_resources(joined, dictionaries, sample_path)
}

/// Verifies `JoinedServicePort::Resources` capture path, word interning, and empty renderer contract.
fn verify_joined_phase_resources<J, D>(
    joined: &J,
    dictionaries: &D,
    sample_path: &FilePath,
) -> Result<(), ReplayError>
where
    J: JoinedServicePort,
    D: InternServicePort,
{
    let mut dict = dictionaries.layer(&FrozenDictionary::default());
    let base_paths = [sample_path.clone()];
    let absent = TextId::from(0_u32);
    let mut resources = J::Resources::from((
        joined,
        PhaseResources {
            dictionaries,
            symbols: &mut dict,
            base_paths: &base_paths,
            extra_paths: &[],
            absent,
        },
    ));
    let captured = resources
        .capture_path(CellWord::from(0_u64))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    if <&[u8]>::from(TextBytes::from(&captured)) != sample_path.as_ref().as_bytes()
        || resources.absent_word() != absent
    {
        return Err(ReplayError::new("joined resources capture/absent mismatch"));
    }
    let probe = TextBytes::from(b"joined-probe".as_slice());
    let interned = resources.intern_word(probe);
    if resources.find_word(probe) != TextLookup::Found(interned) {
        return Err(ReplayError::new("joined resources word lookup failed"));
    }
    let symbols = resources.symbols();
    if dictionaries.text(symbols, interned) != probe {
        return Err(ReplayError::new("joined resources symbols() mismatch"));
    }
    let mut renderer = resources.renderer();
    let ctx = RenderContext::from("expr".to_owned());
    let req = [RenderRequest {
        node: Position::from(0_u32),
        context: &ctx,
    }];
    let outcomes = renderer
        .render(req.into_iter())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    if !matches!(outcomes.as_slice(), [RenderOutcome::Unsupported(_)]) {
        return Err(ReplayError::new("joined renderer expected unsupported"));
    }
    Ok(())
}
