//! Replay the `spread` application service across all four corpora.

use crate::application::pipeline::{ReplayLanguage, ReplayMissing};
use crate::fake_store::Store as ReplayStore;
use crate::outbound::corpus::memory::{InnerOff, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::{
    ClosedPopulations, CrossFile as _, CrossFileEnv, CrossFileParts, CrossFileRun,
    CrossFileService, Handovers, UnboundedBudget,
};
use ryo_language::{
    FilePath, FileProject, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    SymbolTableService,
};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, RunService, StopsService,
};
use ryo_query::application::spread::service::SchedulerCrossFileSpread;
use ryo_query::domain::route::types::RequestHosts;
use ryo_query::outbound::scheduler::factory::rayon as rayon_scheduler;
use ryo_query::outbound::scheduler::interface::SchedulerPort;
use ryo_query::outbound::scheduler::types::WorkersAsked;
use ryo_relations::{CatalogService, DescriptionService};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::Count;
use ryo_tree::LocateService;
use std::marker::PhantomData;
use std::path::Path;

/// Minimal `FileProject` double for `SpreadReplay`.
struct ReplayEmptyProject(ProjectSearchScope);

impl FileProject for ReplayEmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

/// `CrossFileEnv` wiring `SchedulerCrossFileSpread`.
struct ReplaySpreadEnv<S, I>(PhantomData<(S, I)>);

impl<S, I> CrossFileEnv for ReplaySpreadEnv<S, I>
where
    S: SchedulerPort + 'static,
    I: Instruments,
{
    type Language = ReplayLanguage;
    type Stores = ReplayStore;
    type Host = RequestHosts;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Operators = OperatorCatalogService<InnerOff>;
    type Symbols = SymbolTableService;
    type Run = RunService<
        KernelsService<CompareService<InnerOff>, InnerOff>,
        StopsService<InnerOff>,
        InnerOff,
    >;
    type Locate = LocateService<InnerOff>;
    type Spread = SchedulerCrossFileSpread<S, I>;
    type Budget = UnboundedBudget<InnerOff>;
    type Missing = ReplayMissing;
    type Instruments = InnerOff;
}

/// Prepared state for [`SpreadReplay`].
pub(crate) struct SpreadState<I> {
    /// Number of corpus files.
    file_count: usize,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `SchedulerCrossFileSpread`.
pub(crate) struct SpreadReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for SpreadReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.spread");
    type Prepared = SpreadState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.spread\t")?;
        Ok(Preparation {
            prepared: SpreadState {
                file_count: fixture.files.len(),
                kit,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let sched = rayon_scheduler(WorkersAsked::from(2_u32), state.kit.clone());
        let service = CrossFileService::new(CrossFileParts::<ReplaySpreadEnv<_, I>> {
            language: ReplayLanguage,
            stores: ReplayStore,
            catalog: CatalogService,
            description: DescriptionService,
            operators: OperatorCatalogService::new(InnerOff),
            symbols: SymbolTableService,
            run: RunService::new(
                KernelsService::new(CompareService::new(InnerOff), InnerOff),
                StopsService::new(InnerOff),
                InnerOff,
            ),
            locate: LocateService::new(InnerOff),
            spread: SchedulerCrossFileSpread::new(sched, state.kit.clone()),
            budget: UnboundedBudget::new(InnerOff),
            missing: ReplayMissing,
            instruments: InnerOff,
        });
        let mut retained = ClosedPopulations::new();
        let run = CrossFileRun::<RequestHosts, ReplayEmptyProject> {
            requests: &[],
            bindings: &[],
            registered_work: Count::from(0_usize),
        };
        let answers = service
            .cross_file(run, Handovers(Vec::new()), &mut retained)
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        Ok(vec![format!(
            "query.spread\tfiles={}\tanswers={}",
            state.file_count,
            answers.rules.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.spread summary", expected, &rows),
            Err(err) => checks.check("query.spread summary", Err(err)),
        }
    }
}
