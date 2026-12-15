//! Shared `LanguagePort`, `MissingContribution`, and `CrossFileService` doubles.

use crate::fake_store::Store;
use crate::scan_builder::DemoHost;
use crate::subject::{
    CrossFileEnv, CrossFileParts, CrossFileService, CrossFileSpread, MissingContribution,
};
use instrumentation::{Instruments, Off};
use ryo_engine::cross_file::interface::RuleBudgetServicePort;
use ryo_language::{
    ByteSlice, DependencyFingerprint, EntryObservation, FilePath, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer,
    ProjectDependency, ProjectDependencyState, ProjectEntries, ProjectToRead, RootPath,
    SymbolTable as _, SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_relations::catalog::types::FilePackageRow;
use ryo_relations::catalog::types::ModuleIdentityRow;
use ryo_relations::{
    CatalogService, DescriptionService, catalog::types::Relation, cells::types::FileId,
    description::types::KindVocabularies, row_writer::interface::Rows,
};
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
        rows: &mut ryo_language::ProjectFileRows,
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
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    Prefix: PrefixServicePort,
> CrossFileEnv for DemoCrossFileEnv<Prefix, Sp, B, I, D, O, T>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudgetServicePort,
    I: Instruments + Clone,
{
    type Populations = ryo_engine::ProjectPopulationFactory<
        ryo_engine::ProjectPopulationService<
            Self::Language,
            Self::Stores,
            Self::Catalog,
            Self::Description,
            Self::Symbols,
            Self::Instruments,
            Self::Projector,
            Self::Dictionaries,
        >,
    >;
    type Language = DemoWorkerLanguage<I>;
    type Stores = ProjectStores;
    type Host = DemoHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Projector = ryo_relations::form::service::FormService<
        ryo_relations::cells::service::RowEncoder<Self::Instruments>,
        ryo_relations::row_writer::service::RowWriterService<Self::Instruments>,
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
) -> CrossFileService<
    DemoCrossFileEnv<
        impl PrefixServicePort,
        Sp,
        B,
        I,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
        impl TreesServicePort,
    >,
>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudgetServicePort,
    I: Instruments + Clone,
{
    let trees = crate::fake_store::trees(instruments.clone());
    let prefix =
        ryo_operators::factory::new((instruments.clone(), trees.lookup().clone())).prefix();
    CrossFileService::new(CrossFileParts {
        populations: ryo_engine::ProjectPopulationFactory::default(),
        dictionaries: ryo_symbols::factory::new(instruments.clone()),
        locate: trees.locate(),
        trees,
        language: DemoWorkerLanguage(port, PhantomData),
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(
                &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                CompareService::new(ryo_operators::FunctionItems::all(), Off),
                ryo_symbols::factory::new(Off),
                Off,
            ),
            StopsService::new(ryo_operators::FunctionItems::all(), prefix, Off),
            Off,
        ),

        spread,
        budget,
        missing: DemoMissing,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(instruments.clone()),
            ryo_relations::row_writer::service::RowWriterService::new(instruments.clone()),
            instruments.clone(),
        ),
        instruments,
    })
}
