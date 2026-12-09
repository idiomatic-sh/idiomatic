//! Behavioral proofs for [`super::service::SchedulerCrossFileSpread`].

use super::service::SchedulerCrossFileSpread;
use crate::outbound::scheduler::fixtures::fake::{FailingSchedulerFake, SchedulerFake};
use crate::outbound::scheduler::interface::SchedulerPort;
use crate::outbound::scheduler::types::WorkerCount;
use instrumentation::recording::Recorder;
use ryo_engine::{
    CrossFile as _, CrossFileEnv, CrossFileParts, CrossFileRun, CrossFileService, Handovers,
    MissingContribution, UnboundedBudget,
};
use ryo_language::{
    FilePath, FileProject, LanguageConnection, LanguageError, LanguagePort, LinkedNames,
    ManifestReading, ObservedEntries, ObservedEntryState, ProjectAnswer, ProjectEntries,
    ProjectSearchScope, ProjectToRead, RootPath, SymbolTableService, ToolMessage, UnknownReasons,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_relations::{CatalogService, DescriptionService, KindVocabularies, RowWriter};
use ryo_table::Count;
use ryo_tree::LocateService;
use std::path::Path;

use crate::domain::route::service_test::fake_store::Store as MinimalStore;

/// Empty language port for testing `SchedulerCrossFileSpread`.
#[derive(Debug, Default)]
struct EmptyLanguage;

impl LanguagePort for EmptyLanguage {
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }
    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }
    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }
    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut ryo_language::Symbols,
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }
    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }
    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }
    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}

/// Empty missing-contribution adapter for tests.
#[derive(Debug, Default)]
struct EmptyMissing;

impl MissingContribution for EmptyMissing {
    fn missing_contribution(&self, _root: &RootPath, _path: &FilePath) -> ToolMessage {
        ToolMessage::from("missing".to_owned())
    }
}

/// Empty file-project bridge for tests.
#[derive(Debug, Default)]
struct EmptyProject {
    /// Declared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Test `CrossFileEnv` wired to `SchedulerCrossFileSpread`.
struct SpreadTestEnv<S>(core::marker::PhantomData<S>);

impl<S> CrossFileEnv for SpreadTestEnv<S>
where
    S: SchedulerPort + 'static,
{
    type Language = EmptyLanguage;
    type Stores = MinimalStore;
    type Host = crate::domain::route::types::RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<Recorder>;
    type Symbols = SymbolTableService;
    type Run = RunService<
        KernelsService<CompareService<Recorder>, Recorder>,
        StopsService<Recorder>,
        Recorder,
    >;
    type Locate = LocateService<Recorder>;
    type Spread = SchedulerCrossFileSpread<S, Recorder>;
    type Budget = UnboundedBudget<Recorder>;
    type Missing = EmptyMissing;
    type Instruments = Recorder;
}

/// Builds a `CrossFileService` over `scheduler` and `recorder`.
fn build_service<S>(scheduler: S, recorder: Recorder) -> CrossFileService<SpreadTestEnv<S>>
where
    S: SchedulerPort + 'static,
{
    let run = RunService::new(
        KernelsService::new(CompareService::new(recorder.clone()), recorder.clone()),
        StopsService::new(recorder.clone()),
        recorder.clone(),
    );
    CrossFileService::new(CrossFileParts {
        language: EmptyLanguage,
        stores: MinimalStore,
        catalog: CatalogService,
        description: DescriptionService,
        operators: OperatorCatalogService::new(recorder.clone()),
        symbols: SymbolTableService,
        run,
        locate: LocateService::new(recorder.clone()),
        spread: SchedulerCrossFileSpread::new(scheduler, recorder.clone()),
        budget: UnboundedBudget::new(recorder.clone()),
        missing: EmptyMissing,
        instruments: recorder,
    })
}

#[test]
fn empty_cross_file_run_completes_cleanly_and_records_points() {
    let recorder = Recorder::default();
    let service = build_service(
        SchedulerFake::with_workers(WorkerCount::from(2_u32)),
        recorder.clone(),
    );
    let mut retained = ryo_engine::ClosedPopulations::new();
    let run = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let answer = service.cross_file(run, Handovers(Vec::new()), &mut retained);
    assert!(answer.is_ok(), "empty cross-file run must succeed");
    assert!(
        recorder.snapshot().is_ok(),
        "cross-file spread must record balanced instrumentation spans"
    );

    let failing_service = build_service(FailingSchedulerFake::unavailable(), Recorder::default());
    let run_two = CrossFileRun::<crate::domain::route::types::RequestHosts, EmptyProject> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let empty_fail = failing_service.cross_file(run_two, Handovers(Vec::new()), &mut retained);
    assert!(
        empty_fail.is_ok(),
        "zero-group cross-file run completes without invoking scheduler"
    );
}
