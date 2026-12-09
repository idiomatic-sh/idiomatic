//! Shared `LanguagePort`, `MissingContribution`, and `CrossFileService` doubles.

use crate::fake_store::Store;
use crate::scan_builder::DemoHost;
use crate::subject::{
    CrossFileEnv, CrossFileParts, CrossFileService, CrossFileSpread, MissingContribution,
    RuleBudget,
};
use instrumentation::{Instruments, Off};
use ryo_language::{
    DependencyFingerprint, EntryObservation, FilePath, LanguageConnection, LanguageError,
    LanguagePort, LinkedNames, ManifestReading, ObservedEntryState, ProjectAnswer,
    ProjectDependency, ProjectDependencyState, ProjectEntries, ProjectToRead, RootPath,
    SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_relations::file_package::FilePackageRow;
use ryo_relations::{
    CatalogService, DescriptionService, FileId, KindVocabularies, RowWriter, Rows,
};
use ryo_tree::LocateService;
use std::marker::PhantomData;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

type ProjectStore = Store;
type ProjectStores = Store;
type ProjectRun = RunService<KernelsService<CompareService<Off>, Off>, StopsService<Off>, Off>;

/// Configurable `LanguagePort` double counting `project()` calls and emitting `FilePackageRow`s.
#[derive(Clone)]
pub(crate) struct DemoLanguagePort {
    pub calls: Arc<AtomicUsize>,
    pub corrupt_receipt: bool,
}

impl DemoLanguagePort {
    /// Creates a healthy `DemoLanguagePort` tracking project call counts.
    pub(crate) fn healthy() -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0_usize)),
            corrupt_receipt: false,
        }
    }

    /// Returns total `LanguagePort::project` invocations observed so far.
    pub(crate) fn call_count(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }
}

impl LanguagePort for DemoLanguagePort {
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
        _symbols: &mut Symbols,
        rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::Relaxed);
        for idx in 0..project.files.len() {
            let file_id = FileId::from(u32::try_from(idx).unwrap_or(u32::MAX));
            Rows::<FilePackageRow>::write(
                rows,
                FilePackageRow {
                    path: file_id,
                    package: FileId::from(0_u32),
                },
            );
        }
        let observed_entries = if self.corrupt_receipt {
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
pub(crate) struct DemoCrossFileEnv<Sp, B, I>(PhantomData<(Sp, B, I)>);

impl<Sp, B, I> CrossFileEnv for DemoCrossFileEnv<Sp, B, I>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudget,
    I: Instruments + Clone,
{
    type Language = DemoLanguagePort;
    type Stores = ProjectStores;
    type Host = DemoHost;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Off>;
    type Symbols = SymbolTableService;
    type Run = ProjectRun;
    type Locate = LocateService<Off>;
    type Spread = Sp;
    type Budget = B;
    type Missing = DemoMissing;
    type Instruments = I;
}

/// Builds a full real `CrossFileService` wired to `port`, `spread`, `budget`, and `instruments`.
pub(crate) fn cross_file_service<Sp, B, I>(
    port: DemoLanguagePort,
    spread: Sp,
    budget: B,
    instruments: I,
) -> CrossFileService<DemoCrossFileEnv<Sp, B, I>>
where
    Sp: CrossFileSpread<ProjectStore>,
    B: RuleBudget,
    I: Instruments + Clone,
{
    CrossFileService::new(CrossFileParts {
        language: port,
        stores: Store::default(),
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(Off),
        symbols: SymbolTableService,
        run: RunService::new(
            KernelsService::new(CompareService::new(Off), Off),
            StopsService::new(Off),
            Off,
        ),
        locate: LocateService::new(Off),
        spread,
        budget,
        missing: DemoMissing,
        instruments,
    })
}
