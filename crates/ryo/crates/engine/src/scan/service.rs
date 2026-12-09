//! Primary per-file scanning service (`ScanService`), its `ScanEnv`, and `WorkerFile::visit_with`.

use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::crossing_origins::types::{CutFrontier, SinkEvent};
use super::concepts::file_lend::interface::{WholeFileOpeners, WholeFileWorker as _};
use super::concepts::file_lend::service::{FileLendService, forward_sink};
use super::concepts::file_lend::types::WorkerFile;
use super::concepts::file_relations::interface::HostTables;
use super::concepts::file_visit::service::{FileVisitService, resolve_file_demand};
use super::concepts::file_visit::types::{FrozenScan, ScanScratch};
use super::concepts::outcomes::types::{
    FileAnswers, OpenCounters, RuleAnswer, RuleOutcome, ScanCounters, ScanResult,
};
use super::concepts::rule_dispatch::service::inc_rule;
use super::concepts::screening_pass::interface::ScreeningPass;
use super::interface::{CrossFileSink, Scan, ScanWorkers, WorkerState};
use super::types::{
    FileLanguage, FileRead, JobRules, ProjectNotes, ScanFile, ScanInputs, ScanOutcome, ScanPoint,
};
use crate::screen::interface::Screen;
use instrumentation::Instruments;
use ryo_language::{FileProject, LanguageNumber, SymbolTable, TypedReader};
use ryo_operators::{OperatorCatalog, Run};
use ryo_programs::Bind;
use ryo_relations::{Catalog, Terms};
use ryo_table::{Count, StoreFactory, Tables, WorkerShare};
use ryo_tree::{Locate, Presence};

/// Collaborator environment injected into [`ScanService`].
pub trait ScanEnv: Sized + Send + Sync {
    /// Host table provider fixed by the composing edge.
    type Host: HostTables;
    /// Project table provider fixed by the composing edge.
    type Project: ProjectTables;
    /// Table store factory creating one worker store per thread.
    type Stores: StoreFactory + Send + Sync;
    /// Line/column locator cloned once per worker during `open`.
    type Locate: Locate + Clone + Send + Sync;
    /// Static per-language reader opener.
    type Openers: WholeFileOpeners<
            <Self::Stores as StoreFactory>::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
            ScanService<Self>,
        > + Send
        + Sync;
    /// Two-pass file screening driver invoked inside each file visit.
    type ScreeningPass: ScreeningPass<
            <Self::Stores as StoreFactory>::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
        >;
    /// Operator graph runner.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Program binder run once per compatible load and target during `share`.
    type Bind: Bind + Send + Sync;
    /// Shared screen preparer run once per compatible load and target during `share`.
    type PrepareScreens: Screen;
    /// Static relation catalog metadata.
    type Catalog: Catalog + Send + Sync;
    /// Static declared and unknown symbol terms.
    type Terms: Terms + Send + Sync;
    /// Operator catalog resolving operator names for absence sensitivity and incomplete-read checks.
    type Operators: OperatorCatalog + Send + Sync;
    /// Language symbol table collaborator clearing per-visit symbol arenas.
    type Symbols: SymbolTable + Send + Sync;
    /// Measuring adapter for `execute.*` points and outcomes.
    type Instruments: Instruments;
}

/// Collaborator bundle passed to [`ScanService::new`].
pub struct ScanParts<E>
where
    E: ScanEnv,
{
    /// Two-pass file screening driver.
    pub pass: E::ScreeningPass,
    /// Operator graph runner.
    pub run: E::Run,
    /// Table store factory.
    pub stores: E::Stores,
    /// Program binder.
    pub bind: E::Bind,
    /// Shared screen preparer.
    pub prepare_screens: E::PrepareScreens,
    /// Line/column locator.
    pub locate: E::Locate,
    /// Static relation catalog metadata.
    pub catalog: E::Catalog,
    /// Static declared and unknown symbol terms.
    pub terms: E::Terms,
    /// Operator catalog metadata.
    pub operators: E::Operators,
    /// Language symbol table collaborator.
    pub symbols: E::Symbols,
    /// Typed per-language worker opener.
    pub openers: E::Openers,
    /// Measuring adapter.
    pub instruments: E::Instruments,
}

impl<E> core::fmt::Debug for ScanParts<E>
where
    E: ScanEnv,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(ScanParts))
            .finish_non_exhaustive()
    }
}

/// Constructed [`FileVisitService`] specialized for [`ScanEnv`].
type EnvFileVisitService<E> = FileVisitService<
    <E as ScanEnv>::Stores,
    <E as ScanEnv>::Bind,
    <E as ScanEnv>::PrepareScreens,
    <E as ScanEnv>::Locate,
    <E as ScanEnv>::Catalog,
    <E as ScanEnv>::Terms,
    <E as ScanEnv>::Instruments,
>;

/// Constructed [`FileLendService`] specialized for [`ScanEnv`].
type EnvFileLendService<E> = FileLendService<
    <E as ScanEnv>::ScreeningPass,
    <E as ScanEnv>::Run,
    <E as ScanEnv>::Operators,
    <E as ScanEnv>::Symbols,
    <E as ScanEnv>::Instruments,
>;

/// Concrete [`Scan`] service holding its constructed sub-services and openers.
pub struct ScanService<E>
where
    E: ScanEnv,
{
    /// Owner-side preparation and worker-open sub-service.
    visit: EnvFileVisitService<E>,
    /// Per-file reader delivery and evaluation sub-service.
    lend: EnvFileLendService<E>,
    /// Typed per-language worker opener.
    openers: E::Openers,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E> core::fmt::Debug for ScanService<E>
where
    E: ScanEnv,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(ScanService))
            .finish_non_exhaustive()
    }
}

impl<E> ScanService<E>
where
    E: ScanEnv,
{
    /// Constructs the scan service from its injected collaborator bundle.
    #[must_use = "Constructing ScanService has no effect unless Scan or ScanWorkers methods are called."]
    pub fn new(
        ScanParts {
            pass,
            run,
            stores,
            bind,
            prepare_screens,
            locate,
            catalog,
            terms,
            operators,
            symbols,
            openers,
            instruments,
        }: ScanParts<E>,
    ) -> Self {
        let visit = FileVisitService::new(
            stores,
            bind,
            prepare_screens,
            locate,
            catalog,
            terms,
            instruments.clone(),
        );
        let lend = FileLendService::new(pass, run, operators, symbols, instruments.clone());
        Self {
            visit,
            lend,
            openers,
            instruments,
        }
    }
}

impl<S, L, H, W, I> WorkerState for ScanScratch<'_, S, L, H, W, I>
where
    S: Tables,
    I: Instruments,
{
    fn open_counters(&self) -> OpenCounters {
        self.counters_snapshot()
    }

    fn close(self) {
        self.release_scratch();
    }
}

impl<E> ScanWorkers for ScanService<E>
where
    E: ScanEnv,
{
    type Locate = E::Locate;
    type Store = <E::Stores as StoreFactory>::Store;
    type Host = E::Host;
    type Project = E::Project;
    type Shared<'p>
        = FrozenScan<'p, E::Host>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = ScanScratch<
        's,
        <E::Stores as StoreFactory>::Store,
        E::Locate,
        E::Host,
        <E::Openers as WholeFileOpeners<
            <E::Stores as StoreFactory>::Store,
            E::Locate,
            E::Host,
            E::Project,
            Self,
        >>::Worker<'s>,
        E::Instruments,
    >
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        self.visit.share(inputs)
    }

    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        Self::Host: 'p,
    {
        let open_start = self.instruments.enter(ScanPoint::Open.into());
        let core = self.visit.open_core(shared, share, rules);
        let open_counters = core.open_counters;
        let lang_count = shared.state().languages.len();
        let mut workers = Vec::with_capacity(lang_count);
        for lang_idx in 0_usize..lang_count {
            let lang_num = LanguageNumber::from(u32::try_from(lang_idx).unwrap_or(u32::MAX));
            let active = shared
                .state()
                .groups
                .keys()
                .any(|key| key.language == FileLanguage::Claimed(lang_num));
            if active {
                workers.push(Some(self.openers.open(lang_num, self)));
            } else {
                workers.push(None);
            }
        }
        self.instruments.leave(open_start, &[]);
        ScanScratch::from_parts(Some(core), open_counters, workers, self.instruments.clone())
    }
}

impl<E> Scan for ScanService<E>
where
    E: ScanEnv,
{
    fn scan<'s, X, O>(
        &'s self,
        file: ScanFile<'_, Self::Project, O>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store>,
        O: FileProject,
    {
        let scan_start = self.instruments.enter(ScanPoint::Scan.into());
        let rules_in = Count::from(file.rules.rules.len());
        let before_findings = findings.rules.len();

        let demand_start = self.instruments.enter(ScanPoint::ScanDemand.into());
        let Some(core_ref) = scratch.core_mut() else {
            self.instruments.leave(demand_start, &[]);
            self.instruments.leave(scan_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Ok(()),
            };
        };
        let demand = resolve_file_demand(core_ref, file.language, file.rules);
        self.instruments.leave(demand_start, &[]);

        if demand.has_plan == Presence::Absent && file.project == ProjectNotes::Unwanted {
            let mut counters = ScanCounters::default();
            for item in &demand.initial_refusals {
                inc_rule(&mut counters.refused);
                self.instruments
                    .outcome(ScanPoint::RuleEvaluate.into(), ScanOutcome::Refused.into());
                if item.is_cut == Presence::Present
                    && let Some(enabled) = file.rules.rules.get(usize::from(item.rule_index))
                {
                    cross_file.frontier(
                        file.file,
                        item.binding,
                        enabled.request,
                        CutFrontier::Refused(&item.refusal),
                    );
                }
                findings.rules.push(RuleOutcome {
                    binding: item.binding,
                    answer: RuleAnswer::Refused(item.refusal.clone()),
                });
            }
            let added = Count::from(findings.rules.len().saturating_sub(before_findings));
            self.lend.leave_scan_window(scan_start, rules_in, added);
            return ScanResult {
                counters,
                status: Ok(()),
            };
        }

        let mut sink_fn = |event: SinkEvent<'_, '_, Self::Store>| forward_sink(cross_file, event);
        let is_available = matches!(file.read, FileRead::Available { .. });
        let mut pass_scratch = ScanScratch::from_parts(
            scratch.take_core(),
            scratch.open_counters(),
            Vec::<Option<()>>::new(),
            (),
        );

        let result = match file.language {
            FileLanguage::Claimed(lang_num) if is_available => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match scratch
                    .workers_mut()
                    .get_mut(lang_idx)
                    .and_then(Option::as_mut)
                {
                    Some(worker) => {
                        let wf = WorkerFile {
                            file,
                            demand,
                            scratch: &mut pass_scratch,
                            findings,
                            sink: &mut sink_fn,
                        };
                        worker.scan(wf)
                    }
                    None => self.lend.evaluate_no_lend(
                        &file,
                        &demand,
                        &mut pass_scratch,
                        findings,
                        &mut sink_fn,
                    ),
                }
            }
            FileLanguage::Unclaimed | FileLanguage::Claimed(_) => self.lend.evaluate_no_lend(
                &file,
                &demand,
                &mut pass_scratch,
                findings,
                &mut sink_fn,
            ),
        };

        scratch.restore_core(pass_scratch.take_core());
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        self.lend.leave_scan_window(scan_start, rules_in, added);
        result
    }
}

impl<S, L, H, P, O> WorkerFile<'_, '_, S, L, H, P, O>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
    O: FileProject,
{
    /// Drives one claimed file through the worker's retained `TypedReader`.
    pub fn visit_with<E, R>(self, scan: &ScanService<E>, reader: &mut R) -> ScanResult
    where
        E: ScanEnv<Locate = L, Host = H, Project = P>,
        E::Stores: StoreFactory<Store = S>,
        R: TypedReader,
    {
        scan.lend.visit_with_reader(self, reader)
    }
}
