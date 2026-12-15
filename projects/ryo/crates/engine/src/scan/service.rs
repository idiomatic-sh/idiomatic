//! Primary per-file scanning service (`ScanService`) and its `ScanEnv`.

use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::crossing_origins::types::CutFrontier;
use super::concepts::demand::service::FileDemandService;
use super::concepts::file_lend::interface::WholeFileOpeners;
use super::concepts::file_lend::service::FileLendService;
use super::concepts::file_lend::types::WorkerFile;
use super::concepts::file_relations::interface::HostTables;
use super::concepts::file_visit::service::FileVisitService;
use super::concepts::file_visit::types::{ScanScratch, ScanScratchCore, SharedScan};
use super::concepts::outcomes::service::inc_rule;
use super::concepts::outcomes::types::{
    FileAnswers, OpenCounters, RuleAnswer, RuleOutcome, ScanCounters, ScanResult,
};
use super::concepts::rule_eval::service::RuleEvalService;
use super::concepts::screening_pass::interface::ScreeningPass;
use super::interface::{CrossFileSink, Scan, ScanWorkers, WorkerState};
use super::types::{
    FileLanguage, FileRead, JobRules, ProjectNotes, ScanFile, ScanInputs, ScanOutcome, ScanPoint,
};
use crate::screen::interface::ScreenServicePort as Screen;
use instrumentation::Instruments;
use ryo_language::{FileProject, LanguageNumber, SymbolTable};
use ryo_operators::{OperatorCatalog, Run};
use ryo_programs::bind::interface::BindServicePort;
use ryo_relations::{catalog::interface::Catalog, terms::interface::Terms};
use ryo_table::{
    pack_tables::interface::PackTablesServicePort as PackTables,
    table::types::Count,
    tables::{interface::TablesServicePort as StoreFactory, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};
use ryo_tree::{locate::interface::LocateServicePort as Locate, tree_read::types::Presence};

/// Collaborator environment injected into [`ScanService`].
pub trait ScanEnv: Sized + Send + Sync {
    /// Host table provider fixed by the composing edge.
    type Host: HostTables;
    /// Project table provider fixed by the composing edge.
    type Project: ProjectTables<Self::Instruments>;
    /// Table store factory creating one worker store per thread.
    type Stores: StoreFactory + Send + Sync;
    /// Line/column locator cloned once per worker during `open`.
    type Locate: Locate + Clone + Send + Sync;
    /// Static per-language reader opener.
    type Openers: WholeFileOpeners<Instruments = Self::Instruments> + Send + Sync;
    /// Two-pass file screening driver invoked inside each file visit.
    type ScreeningPass: ScreeningPass<
            <Self::Stores as StoreFactory>::Store,
            Self::Locate,
            Self::Host,
            Self::Project,
            Self::Instruments,
        >;
    /// Operator graph runner.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Program binder run once per compatible load and target during `share`.
    type Bind: BindServicePort + Send + Sync;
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
    /// Table mappings selected for the worker.
    type Table: ryo_table::table::interface::TableServicePort;
    /// Create writable dictionaries for worker groups.
    type Dictionaries: ryo_symbols::intern::interface::InternServicePort<Instruments = Self::Instruments>;
    /// Open worker-local file trees.
    type Trees: ryo_tree::trees::interface::TreesServicePort;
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
    /// Per-group dictionary factory.
    pub dictionaries: E::Dictionaries,
    /// Translate symbol columns for this worker.
    pub table: E::Table,
    /// Reusable tree factory.
    pub trees: E::Trees,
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
    <E as ScanEnv>::Dictionaries,
    <E as ScanEnv>::Table,
    <E as ScanEnv>::Instruments,
>;

/// Constructed [`FileLendService`] specialized for [`ScanEnv`].
type EnvFileLendService<E> = FileLendService<
    <E as ScanEnv>::ScreeningPass,
    RuleEvalService<
        <E as ScanEnv>::Run,
        <E as ScanEnv>::Operators,
        <E as ScanEnv>::Instruments,
        <E as ScanEnv>::Dictionaries,
        <E as ScanEnv>::Table,
        <<E as ScanEnv>::Trees as ryo_tree::trees::interface::TreesServicePort>::Lookup,
    >,
    <E as ScanEnv>::Symbols,
    <E as ScanEnv>::Locate,
    <E as ScanEnv>::Instruments,
    <E as ScanEnv>::Dictionaries,
    <E as ScanEnv>::Table,
    <<E as ScanEnv>::Trees as ryo_tree::trees::interface::TreesServicePort>::Lookup,
>;

/// Concrete [`Scan`] service holding its constructed sub-services and openers.
pub struct ScanService<E>
where
    E: ScanEnv,
{
    /// Resolve per-file plans against the worker selection cache.
    demand: FileDemandService<E::Instruments>,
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
            dictionaries,
            table,
            trees,
        }: ScanParts<E>,
    ) -> Self {
        let visit = FileVisitService::new(
            crate::scan::concepts::file_visit::types::FilePreparation {
                stores,
                bind,
                prepare_screens,
            },
            locate,
            catalog,
            terms,
            dictionaries.clone(),
            table.clone(),
            instruments.clone(),
        );
        let reader = ryo_tree::trees::interface::TreesServicePort::lookup(&trees);
        let nodes = RuleEvalService::new(
            run,
            operators,
            dictionaries.clone(),
            table.clone(),
            reader.clone(),
            instruments.clone(),
        );
        let lend = FileLendService::new(
            pass,
            nodes,
            symbols,
            dictionaries,
            table,
            reader.clone(),
            instruments.clone(),
        );
        Self {
            demand: FileDemandService::new(instruments.clone()),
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
    type Instruments = E::Instruments;
    type Locate = E::Locate;
    type Store = <E::Stores as StoreFactory>::Store;
    type Host = E::Host;
    type Project = E::Project;
    type Shared<'p>
        = SharedScan<'p, E::Host, <<E::Stores as StoreFactory>::Store as PackTables>::Packed>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = ScanScratch<
        's,
        <E::Stores as StoreFactory>::Store,
        E::Locate,
        E::Host,
        <E::Openers as WholeFileOpeners>::Reader<'s>,
        E::Instruments,
    >
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        self.visit.share_with_hosts(inputs)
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
        let core = self.visit.open_core_with_hosts(shared, share, rules);
        let open_counters = core.open_counters;
        let lang_count = shared.frozen.state().languages.len();
        let mut workers = Vec::with_capacity(lang_count);
        for lang_idx in 0_usize..lang_count {
            let lang_num = LanguageNumber::from(u32::try_from(lang_idx).unwrap_or(u32::MAX));
            let active = shared
                .frozen
                .state()
                .target_languages
                .contains(&FileLanguage::Claimed(lang_num));
            if active {
                workers.push(Some(self.openers.open(lang_num)));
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
        X: CrossFileSink<Self::Store, Self::Instruments>,
        O: FileProject,
    {
        let scan_start = self.instruments.enter(ScanPoint::Scan.into());
        let rules_in = Count::from(file.rules.rules.len());
        let before_findings = findings.rules.len();

        let split = scratch.split_mut();
        let Some(core_ref) = split.core.as_ref() else {
            self.instruments.leave(scan_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Ok(()),
            };
        };
        let demand = self.demand.resolve_file_demand(
            split.common_demands,
            core_ref,
            file.language,
            file.rules,
        );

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

        let is_available = matches!(file.read, FileRead::Available { .. });
        if let Some(core) = split.core.as_mut() {
            self.visit
                .ensure_language_groups_opened(core, file.language);
        }
        let pass = ScanScratch::from_parts(
            split.core.take(),
            split.open_counters,
            Vec::<Option<()>>::new(),
            self.instruments.clone(),
        );

        let mut loan = PassScratch {
            slot: split.core,
            pass,
        };
        let result = match file.language {
            FileLanguage::Claimed(lang_num) if is_available => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match split.workers.get_mut(lang_idx).and_then(Option::as_mut) {
                    Some(worker) => {
                        let wf = WorkerFile {
                            file,
                            demand,
                            scratch: &mut loan.pass,
                            findings,
                            sink: cross_file,
                        };
                        self.lend.visit_with_reader(wf, worker)
                    }
                    None => self.lend.evaluate_no_lend(
                        &file,
                        demand,
                        &mut loan.pass,
                        findings,
                        cross_file,
                    ),
                }
            }
            FileLanguage::Unclaimed | FileLanguage::Claimed(_) => {
                self.lend
                    .evaluate_no_lend(&file, demand, &mut loan.pass, findings, cross_file)
            }
        };

        drop(loan);
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        self.lend.leave_scan_window(scan_start, rules_in, added);
        result
    }
}

/// Restores the worker core even when a language reader unwinds during a pass.
struct PassScratch<'a, 's, S: Tables, L, H, I> {
    /// Worker slot temporarily emptied while the core is on loan.
    slot: &'a mut Option<ScanScratchCore<'s, S, L, H>>,
    /// Active pass, independent of the worker's concrete reader type.
    pass: ScanScratch<'s, S, L, H, (), I>,
}
impl<S: Tables, L, H, I> Drop for PassScratch<'_, '_, S, L, H, I> {
    fn drop(&mut self) {
        *self.slot = self.pass.take_core();
    }
}
