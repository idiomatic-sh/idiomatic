//! Capture-backed module identity tables and screening witnesses.
use crate::{
    corpus,
    fake_store::Store,
    programs,
    suites::cross_file::{self, BenchMissing},
    walk::{EmptyHost, UNDECLARED_SCOPE},
};
use instrumentation::Instruments;
use ryo_engine::cross_file::concepts::population::{
    interface::{PopulationReadServicePort as _, PopulationServicePort},
    types::{PopulationParts, ProjectSourceParts},
};
use ryo_engine::cross_file::concepts::{population, project_writing};
use ryo_engine::cross_file::interface::PopulationReachServicePort as _;
use ryo_engine::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot};
use ryo_engine::project_tables::interface::{
    FileTablesServicePort, ProjectTablesServicePort, WitnessServicePort,
};
use ryo_engine::project_tables::types::{FileTablesRequest, WitnessAvailability};
use ryo_engine::scan::types::FileLanguage;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    ByteSlice, Bytes, FilePath, GivenProjectInventory, ProjectEntries, RootPath, SourcePath,
};
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::LinkedNames;
use ryo_language::connection::concepts::vocabulary::types::UnknownReasons;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::types::LanguageConnection;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_relations::catalog::schema::WorkspaceMemberRow;
use ryo_relations::catalog::{
    interface::CatalogServicePort as _, schema::ModuleIdentityRow, types::Relation,
};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::{interface::InternServicePort, types::Dictionary};
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{NameText, RowCount, RowNumber};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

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
            for (index, path) in project.files.iter().enumerate() {
                let source = path.as_ref();
                let path = Path::new(source);
                let module = path
                    .file_stem()
                    .and_then(|part| part.to_str())
                    .unwrap_or_default();
                let package = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|part| part.to_str())
                    .unwrap_or_default();
                let root = path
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
    let workers = crate::workers::bind(clock.clone());
    let catalog = Arc::new(crate::graph::relations(clock.clone()));
    let symbols = Arc::new(ryo_language::author::concepts::symbol_table::factory::new(
        crate::graph::terms(clock.clone()),
        clock.clone(),
    ));
    let language = Arc::new(BenchLanguagePort(
        Vec::new(),
        PhantomData::<ComponentKit>,
        cross_file::empty_connections(&workers, crate::walk::corpus_numbered),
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
        |parts, kit| {
            project_writing::factory::new(
                Arc::clone(&parts.catalog),
                Arc::clone(&parts.symbols),
                parts.dictionaries.clone(),
                kit,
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
fn read_files<P, D>(state: &mut Layout<P, D>) -> Result<Vec<Identity>, ReplayError>
where
    P: ProjectTablesServicePort<ComponentKit>,
    D: InternServicePort,
{
    let store = &mut state.store;
    let shape = store.prepare(&corpus::relation_shape(Relation::ModuleIdentity));
    let mut words = state.dictionaries.layer(&FrozenDictionary::default());
    state
        .files
        .iter()
        .enumerate()
        .map(|(index, path)| {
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
            Ok(row)
        })
        .collect()
}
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
        .map_err(|_| malformed())
    };
    let spelling = |column: u32| {
        let id = raw(column)?;
        if u64::from(id) >= u64::from(TextCount::from(words)) {
            return Err(malformed());
        }
        String::from_utf8(<&[u8]>::from(TextBytes::from(&words[TextId::from(id)])).to_vec())
            .map_err(|_| malformed())
    };
    Ok((
        raw(0)?,
        [spelling(1)?, spelling(2)?, spelling(3)?, spelling(4)?],
    ))
}
