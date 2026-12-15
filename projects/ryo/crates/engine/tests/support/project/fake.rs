//! Shared `LanguagePort`, `MissingContribution`, and `CrossFileService` doubles.
use crate::fake_store::Store;
use crate::scan_builder::DemoHost;
use crate::subject::selection::interface::SelectionServicePort as _;
use crate::subject::{
    CrossFileEnv, CrossFileParts, CrossFileServicePort, CrossFileSpread, MissingContribution,
};
use instrumentation::{Instruments, Off};
use ryo_engine::completeness::types::CompletenessInputs;
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_engine::{CompletenessParts, PopulationParts, ProjectSourceParts};
use ryo_language::{
    ByteSlice, DependencyFingerprint, EntryObservation, FilePath, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer,
    ProjectDependency, ProjectDependencyState, ProjectEntries, ProjectFileRows, ProjectToRead,
    RootPath, SymbolTable as _, SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, FunctionItems, KernelsService, OperatorCatalogService, OperatorItems,
    RunService, StopsService,
};
use ryo_relations::catalog::types::{FilePackageRow, ModuleIdentityRow, Relation};
use ryo_relations::cells::service::RowEncoder;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::form::service::FormService;
use ryo_relations::row_writer::interface::Rows;
use ryo_relations::row_writer::service::RowWriterService;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::NameText;
use ryo_tree::trees::interface::TreesServicePort;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type ProjectStore = Store;
type ProjectStores = Store;
type ProjectRun<Prefix, O> =
    RunService<KernelsService<CompareService<Off>, Off, O>, StopsService<Off, Prefix>, Off>;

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
pub(crate) struct DemoWorkerLanguage<I>(DemoLanguagePort, PhantomData<I>);

impl<I: Instruments> LanguagePort for DemoWorkerLanguage<I> {
    type Instruments = I;
    fn connections(&self) -> &[LanguageConnection] {
        &[]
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
                let path_sym = SymbolTableService.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from(dotted.as_str()),
                );
                let mod_sym = SymbolTableService.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from(stem),
                );
                let pkg_sym = SymbolTableService.intern_derived(
                    symbols,
                    ByteSlice::default(),
                    NameText::from("demo_pkg"),
                );
                let root_sym = SymbolTableService.intern_derived(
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
            project.observed_entries.as_slice().to_vec()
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

/// Concrete `CrossFileEnv` generic over spread, budget, and instruments.
pub(crate) struct DemoCrossFileEnv<Prefix, Sp, B, I, D, O, T>(
    PhantomData<(Prefix, Sp, B, I, D, O, T)>,
);

impl<
    T: TreesServicePort,
    Sp,
    B,
    I,
    D: InternServicePort<Instruments = I>,
    O: InternServicePort<Instruments = Off>,
    Prefix: PrefixServicePort,
> CrossFileEnv for DemoCrossFileEnv<Prefix, Sp, B, I, D, O, T>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudgetServicePort,
    I: Instruments + Clone,
{
    type Language = DemoWorkerLanguage<I>;
    type Stores = ProjectStores;
    type Host = DemoHost;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = FormService<
        RowEncoder<Self::Instruments>,
        RowWriterService<Self::Instruments>,
        Self::Instruments,
    >;
    type Run = ProjectRun<Prefix, O>;
    type Locate = T::Locate;
    type Spread = Sp;
    type Budget = B;
    type Missing = DemoMissing;
    type Instruments = I;
    type Dictionaries = D;
    type Trees = T;
}

/// Builds a full real `CrossFileService` wired to `port`, `spread`, `budget`, and `instruments`.
pub(crate) fn cross_file_service<Sp, B, I>(
    port: DemoLanguagePort,
    spread: Sp,
    budget: B,
    instruments: I,
) -> impl CrossFileServicePort<
    Store = ProjectStore,
    Stores = ProjectStores,
    Host = DemoHost,
    Instruments = I,
>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudgetServicePort,
    I: Instruments + Clone,
{
    let trees = crate::fake_store::trees(instruments.clone());
    let prefix = ryo_operators::factory::new(instruments.clone(), trees.lookup().clone()).prefix();
    crate::subject::factory::new({
        let sources = ProjectSourceParts {
            language: Arc::new(DemoWorkerLanguage(port, PhantomData)),
            stores: Arc::new(Store::default()),
            catalog: Arc::new(CatalogService),
            symbols: Arc::new(SymbolTableService),
            dictionaries: ryo_symbols::factory::new(instruments.clone()),
            instruments,
        };
        CrossFileParts::<DemoCrossFileEnv<_, Sp, B, I, _, _, _>, _, _> {
            locate: trees.locate(),
            trees,
            completeness: CompletenessParts {
                runner: RunService::new(
                    KernelsService::new(
                        &OperatorCatalogService::new(OperatorItems::all(), Off),
                        CompareService::new(FunctionItems::all(), Off),
                        ryo_symbols::factory::new(Off),
                        Off,
                    ),
                    StopsService::new(FunctionItems::all(), prefix, Off),
                    Off,
                ),
                classifier: ryo_engine::factory::new(CompletenessInputs {
                    operators: OperatorCatalogService::new(OperatorItems::all(), Off),
                    instruments: Off,
                })
                .completeness(),
            },
            spread,
            budget,
            missing: DemoMissing,
            population: ryo_engine::factory::new(PopulationParts {
                description: DescriptionService,
                projector: FormService::new(
                    RowEncoder::new(sources.instruments.clone()),
                    RowWriterService::new(sources.instruments.clone()),
                    sources.instruments.clone(),
                ),
                sources,
            })
            .population(),
        }
    })
    .cross_file()
}
