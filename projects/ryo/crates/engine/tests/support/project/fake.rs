//! Shared `LanguagePort`, `MissingContribution`, and `CrossFileService` doubles.
use crate::fake_store::Store;
use crate::scan_builder::DemoHost;
use crate::walk_fixture::DemoFileProject;
use ryo_engine::cross_file::concepts::evaluate::interface::EvaluateServicePort;
use ryo_engine::cross_file::concepts::evaluate::types::EvaluationServices;
use ryo_engine::cross_file::concepts::framing::interface::FramingServicePort;
use ryo_engine::cross_file::concepts::{
    carry, evaluate, framing, joined, last_reader, packing, population, project_collect,
    project_writing, readiness, repeats,
};
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::cross_file::interface::CrossFileServicePort;
use ryo_engine::cross_file::interface::CrossFileSessionServicePort as _;
use ryo_engine::cross_file::types::CrossFileWorkers;
use ryo_engine::cross_file::types::{ClosedPopulations, CrossFileAnswers, CrossFileRun, Handovers};
use ryo_engine::missing::interface::MissingServicePort as MissingContribution;
use ryo_engine::scan::interface::{
    CrossFileSinkServicePort, ScanServicePort, ScanSessionServicePort as _,
};
use ryo_engine::scan::types::ScanFile;
use ryo_engine::scan::types::{FileAnswers, ScanResult};
use ryo_engine::spread::interface::SpreadServicePort as CrossFileSpread;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as OperatorCatalog;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use instrumentation::Instruments;
use ryo_engine::completeness::types::CompletenessParts;
use ryo_engine::cross_file::concepts::population::types::PopulationParts;
use ryo_engine::cross_file::concepts::population::types::ProjectSourceParts;
use ryo_engine::rule_budget::interface::RuleBudgetServicePort;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::DependencyFingerprint;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectDependencyState;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::ManifestReading;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::LinkedNames;
use ryo_language::connection::concepts::vocabulary::types::UnknownReasons;
use ryo_language::connection::types::LanguageConnection;
use ryo_relations::catalog::schema::{FilePackageRow, ModuleIdentityRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_table::table::types::NameText;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type ProjectStore = Store;
type ProjectStores = Store;
/// Configurable `LanguagePort` double counting `project()` calls and emitting `FilePackageRow`s.
#[derive(Clone)]
pub(crate) struct DemoLanguagePort {
    pub calls: Arc<AtomicUsize>,
    pub corrupt_receipt: bool,
    pub rows_per_file: usize,
}

impl DemoLanguagePort {
    /// Creates a healthy `DemoLanguagePort` tracking project call counts.
    pub(crate) fn healthy() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0_usize)),
            corrupt_receipt: false,
            rows_per_file: 1_usize,
        }
    }

    /// Returns total `LanguagePort::project` invocations observed so far.
    pub(crate) fn call_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

/// Worker-typed view of a shared project fixture.
pub(crate) struct DemoWorkerLanguage<I, W, P, S>(
    DemoLanguagePort,
    PhantomData<I>,
    [LanguageConnection<W, P>; 0],
    Arc<S>,
);

impl<
    I: Instruments,
    W: WalkEngineServicePort,
    P: LinkedServicePort,
    S: SymbolTableServicePort + Send + Sync,
> LanguagePort for DemoWorkerLanguage<I, W, P, S>
{
    type Walk = W;
    type Project = P;
    type Instruments = I;
    fn connections(&self) -> &[LanguageConnection<W, P>] {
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
        let _prev = self.0.calls.fetch_add(1_usize, Ordering::Relaxed);
        let wants_file_package =
            project.wanted.is_empty() || project.wanted.contains(&Relation::FilePackage);
        let wants_module_identity = project.wanted.contains(&Relation::ModuleIdentity);
        for (idx, file_path) in project.files.iter().enumerate() {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            if wants_file_package {
                if self.0.rows_per_file == 1_usize {
                    Rows::<FilePackageRow>::write(
                        rows,
                        FilePackageRow {
                            path: file_id,
                            package: FileId::from(0_u32),
                        },
                    );
                } else if idx == 0_usize {
                    let other_pkg = if project.files.len() > 1_usize {
                        FileId::from(1_u32)
                    } else {
                        FileId::from(0_u32)
                    };
                    for row_idx in 0_usize..self.0.rows_per_file {
                        Rows::<FilePackageRow>::write(
                            rows,
                            FilePackageRow {
                                path: file_id,
                                package: if row_idx == 0_usize {
                                    file_id
                                } else {
                                    other_pkg
                                },
                            },
                        );
                    }
                } else {
                    // Only file 0 emits replicated FilePackage rows when rows_per_file > 1.
                }
            }
            if wants_module_identity {
                let stem = file_path
                    .as_ref()
                    .rsplit('/')
                    .next()
                    .unwrap_or(file_path.as_ref());
                let dotted = format!("pkg.{stem}");
                let path_sym = self.3.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from(dotted.as_str()),
                );
                let mod_sym =
                    self.3
                        .intern_derived(symbols, ByteSlice::default(), NameText::from(stem));
                let pkg_sym = self.3.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from("demo_pkg"),
                );
                let root_sym = self.3.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from("demo_root"),
                );
                Rows::<ModuleIdentityRow>::write(
                    rows,
                    ModuleIdentityRow {
                        file: file_id,
                        path: path_sym,
                        module_name: mod_sym,
                        package_name: pkg_sym,
                        package_root_name: root_sym,
                    },
                );
            }
        }
        let observed_entries = if self.0.corrupt_receipt {
            vec![EntryObservation {
                path: FilePath::from("tampered.cfg".to_owned()),
                state: ObservedEntryState::Missing,
            }]
        } else {
            project.observed_entries.as_ref().to_vec()
        };
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: vec![ProjectDependency {
                path: FilePath::from("manifest.cfg".to_owned()),
                state: ProjectDependencyState::Present(DependencyFingerprint::from(42_u128)),
            }],
            observed_entries,
        })
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(vec![FilePath::from("manifest.cfg".to_owned())])
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Static `MissingContribution` double formatting deterministic missing messages.
#[derive(Clone, Copy, Default)]
pub(crate) struct DemoMissing;

impl MissingContribution for DemoMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        ToolMessage::from(format!("missing {}", path.as_ref()))
    }
}

/// Builds a full real `CrossFileService` wired to `port`, `spread`, `budget`, and `instruments`.
pub(crate) fn cross_file_service<Sp, B, I>(
    port: DemoLanguagePort,
    spread: Sp,
    budget: B,
    instruments: I,
) -> impl CrossFileServicePort<Store = ProjectStore, Stores = ProjectStores, Instruments = I>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudgetServicePort,
    I: Instruments + Clone,
{
    let stores = Arc::new(Store::default());
    let catalog = Arc::new(crate::graph::relations(instruments.clone()));
    let symbols = Arc::new(ryo_language::author::concepts::symbol_table::factory::new(
        crate::graph::terms(instruments.clone()),
        instruments.clone(),
    ));
    let language = Arc::new(DemoWorkerLanguage(
        port,
        PhantomData::<I>,
        empty_connections(crate::walk_fixture::demo_connection::<I>),
        Arc::clone(&symbols),
    ));
    let trees = crate::fake_store::trees(instruments.clone());
    let dictionaries = crate::workers::dictionaries(instruments.clone());
    let writers = project_writing::factory::new(
        Arc::clone(&catalog),
        Arc::clone(&symbols),
        dictionaries.clone(),
        instruments.clone(),
    );
    let project_collect = project_collect::factory::new(
        Arc::clone(&language),
        DemoMissing,
        instruments.clone(),
        dictionaries.clone(),
        writers,
        catalog.form(),
    );
    let population = population::factory::new(
        PopulationParts {
            description: ryo_relations::description::factory::new(instruments.clone()),
            projector: catalog.form(),
            sources: ProjectSourceParts {
                language,
                stores: Arc::clone(&stores),
                catalog: Arc::clone(&catalog),
                symbols,
                dictionaries: dictionaries.clone(),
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
        instruments.clone(),
    );
    let operators = Arc::new(crate::graph::operators(instruments.clone()));
    let framing = || {
        demo_framing(
            Arc::clone(&catalog),
            Arc::clone(&operators),
            dictionaries.clone(),
            instruments.clone(),
        )
    };
    let evaluate = demo_evaluate(
        Arc::clone(&stores),
        Arc::clone(&catalog),
        Arc::clone(&operators),
        framing(),
        trees.clone(),
        budget,
        instruments.clone(),
    );
    ryo_engine::cross_file::factory::new(
        population,
        CrossFileWorkers {
            stores,
            carry: carry::factory::new(
                instruments.clone(),
                dictionaries.clone(),
                packing::factory::new(instruments.clone()),
            ),
            project_collect,
            framing: framing(),
            evaluate,
            last_reader: last_reader::factory::new(instruments.clone()),
        },
        dictionaries,
        spread,
        instruments,
    )
}

/// Builds a framing collaborator for demo tests.
fn demo_framing<Cat, Op, D, I>(
    catalog: Arc<Cat>,
    operators: Arc<Op>,
    dictionaries: D,
    instruments: I,
) -> impl FramingServicePort<I>
where
    Cat: Catalog + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    D: InternServicePort<Instruments = I> + Clone,
    I: Instruments + Clone,
{
    framing::factory::new(
        Arc::clone(&catalog),
        joined::factory::new(
            Arc::clone(&catalog),
            dictionaries.clone(),
            instruments.clone(),
        ),
        readiness::factory::new(catalog, operators, instruments.clone()),
        last_reader::factory::new(instruments.clone()),
        ryo_engine::scan::concepts::file_relations::factory::new(
            dictionaries,
            crate::fake_store::table(instruments.clone()),
            instruments.clone(),
        ),
        instruments,
    )
}

/// Builds the cross-file evaluation collaborator for demo tests.
fn demo_evaluate<Cat, Op, Fr, B, Tr, I>(
    stores: Arc<ProjectStore>,
    catalog: Arc<Cat>,
    operators: Arc<Op>,
    framing: Fr,
    trees: Tr,
    budget: B,
    instruments: I,
) -> impl EvaluateServicePort<ProjectStores, Locate = Tr::Locate, Kit = I>
where
    Cat: Catalog + Send + Sync,
    Op: OperatorCatalog + Send + Sync,
    Fr: FramingServicePort<I>,
    B: RuleBudgetServicePort,
    Tr: TreesServicePort + Clone,
    I: Instruments + Clone,
{
    let worker_kit = instruments.clone();
    let dictionaries = crate::workers::dictionaries(instruments.clone());
    let locate = trees.locate();
    evaluate::factory::new(
        EvaluationServices {
            stores,
            answers: ryo_engine::answers::factory::new(instruments.clone()),
            framing,
            last_reader: last_reader::factory::new(instruments.clone()),
            readiness: readiness::factory::new(
                Arc::clone(&catalog),
                Arc::clone(&operators),
                instruments.clone(),
            ),
            repeats: repeats::factory::new(catalog, instruments.clone()),
        },
        CompletenessParts {
            runner: move |store| crate::workers::runner(store, worker_kit.clone()),
            operators,
            classifier: ryo_engine::completeness::factory::new(instruments.clone()),
        },
        locate,
        budget,
        instruments,
        dictionaries,
        trees,
    )
}
/// The provider is project-only. A factory supplies the type of the absent file engines.
fn empty_connections<I, W, P>(
    _: impl Fn(&'static str, I) -> LanguageConnection<W, P>,
) -> [LanguageConnection<W, P>; 0] {
    []
}
/// Serve one request with the selected coordinator and its retained cache.
pub(crate) fn run<C>(
    service: &C,
    requests: CrossFileRun<'_, DemoHost, DemoFileProject>,
    handed: Handovers<C::Store>,
    retained: &mut ClosedPopulations<<C::Store as PackTablesServicePort>::Packed>,
) -> Result<CrossFileAnswers<<C::Store as Tables>::Answers>, CrossFileError>
where
    C: CrossFileServicePort,
{
    C::Session::from((service, requests)).cross_file(handed, retained)
}
/// Bind a scan worker to one handover sink.
pub(crate) fn scan<S, X>(
    service: &S,
    scratch: &mut S::Scratch<'_>,
    sink: &mut X,
    observe: &DemoFileProject,
    projects: &[S::Project],
    file: ScanFile<'_>,
    answers: &mut FileAnswers<<Store as Tables>::Answers>,
) -> ScanResult
where
    S: ScanServicePort<Store = Store>,
    X: CrossFileSinkServicePort<Store, S::Instruments>,
{
    S::Session::from((service, projects, observe, sink, scratch)).scan(file, answers)
}
