//! Primary per-file scanning service (`ScanService`) and its `ScanEnv`.
use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::crossing_origins::types::CutFrontier;
use super::concepts::demand::interface::DemandServicePort;
use super::concepts::evaluation::types::WorkerFile;
use super::concepts::file_lend::interface::{FileLendServicePort, WholeFileOpeners};
use super::concepts::file_relations::interface::HostTables;
use super::concepts::file_visit::interface::FileVisitServicePort;
use super::concepts::file_visit::types::{ScanScratch, ScanScratchCore, SharedScan};
use super::concepts::outcomes::service as outcomes;
use super::concepts::outcomes::types::{
    FileAnswers, OpenCounters, RuleAnswer, RuleOutcome, ScanCounters, ScanResult,
};
use super::interface::{CrossFileSink, ScanServicePort, ScanWorkers, WorkerState};
use super::types::{
    FileLanguage, FileRead, JobRules, ProjectNotes, ScanCount, ScanFile, ScanInputs, ScanOutcome,
    ScanPoint,
};
use crate::screen::interface::ScreenServicePort as Screen;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::{FileProject, LanguageNumber, SymbolTable};
use ryo_operators::{OperatorCatalog, Run};
use ryo_programs::bind::interface::BindServicePort;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::terms::interface::Terms;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort;

/// Collaborator environment injected into the scan service.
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
    type Table: TableServicePort;
    /// Create writable dictionaries for worker groups.
    type Dictionaries: InternServicePort<Instruments = Self::Instruments>;
    /// Open worker-local file trees.
    type Trees: TreesServicePort;
}

/// Concrete [`ScanServicePort`] service holding its constructed sub-services and openers.
pub(super) struct ScanService<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
{
    /// Type of the selected storage backend and the host and project rows lent to a scan.
    backend: PhantomData<fn(Stores, Host, Project)>,
    /// Resolve per-file plans against the worker selection cache.
    demand: Demand,
    /// Owner-side preparation and worker-open sub-service.
    visit: Visit,
    /// Per-file reader delivery and evaluation sub-service.
    lend: Lend,
    /// Typed per-language worker opener.
    openers: Openers,
    /// Measuring adapter.
    instruments: I,
}

impl<Stores, Host, Project, Openers, Demand, Visit, Lend, I> Debug
    for ScanService<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanService))
            .finish_non_exhaustive()
    }
}

impl<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
    ScanService<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
{
    /// Finish the measurement on the same recorder that entered it.
    fn leave_scan_window(
        &self,
        start: <I as Instruments>::Start,
        rules_in: Count,
        rules_out: Count,
    ) {
        let in_count = u64::try_from(usize::from(rules_in)).unwrap_or(u64::MAX);
        let out_count = u64::try_from(usize::from(rules_out)).unwrap_or(u64::MAX);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: ScanCount::RowsIn.into(),
                    value: CountAmount::from(in_count),
                },
                MeasurementCount {
                    name: ScanCount::RowsOut.into(),
                    value: CountAmount::from(out_count),
                },
            ],
        );
    }
    /// Keep a single worker graph for the request.
    pub(super) fn new(
        demand: Demand,
        visit: Visit,
        lend: Lend,
        openers: Openers,
        instruments: I,
    ) -> Self {
        Self {
            backend: PhantomData,
            demand,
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
    #[cfg(test)]
    fn opened_languages(&self) -> Vec<FileLanguage> {
        self.core
            .as_ref()
            .expect("returned worker core")
            .groups
            .keys()
            .map(|key| key.language)
            .collect()
    }

    fn open_counters(&self) -> OpenCounters {
        self.counters_snapshot()
    }

    fn close(self) {
        self.release_scratch();
    }
}

impl<Stores, Host, Project, Openers, Demand, Visit, Lend, I> ScanWorkers
    for ScanService<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
{
    type Instruments = I;
    type Store = <Stores as StoreFactory>::Store;
    type Host = Host;
    type Project = Project;
    type Shared<'p>
        = SharedScan<'p, Host, <<Stores as StoreFactory>::Store as PackTables>::Packed>
    where
        Self::Host: 'p;
    type Scratch<'s>
        = ScanScratch<
        's,
        <Stores as StoreFactory>::Store,
        Visit::Locate,
        Host,
        <Openers as WholeFileOpeners>::Reader<'s>,
        I,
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

impl<Stores, Host, Project, Openers, Demand, Visit, Lend, I> ScanServicePort
    for ScanService<Stores, Host, Project, Openers, Demand, Visit, Lend, I>
where
    Stores: StoreFactory,
    Host: HostTables,
    Project: ProjectTables<I>,
    Openers: WholeFileOpeners<Instruments = I> + Send + Sync,
    I: Instruments,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<Stores>,
    Lend: FileLendServicePort<<Stores as StoreFactory>::Store, I>,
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
            core_ref.shared,
            &core_ref.host_refusals,
            file.language,
            file.rules,
        );

        if demand.has_plan == Presence::Absent && file.project == ProjectNotes::Unwanted {
            let mut counters = ScanCounters::default();
            for item in &demand.initial_refusals {
                outcomes::inc_rule(&mut counters.refused);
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
            self.leave_scan_window(scan_start, rules_in, added);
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
        let worker = WorkerFile {
            file,
            demand,
            scratch: &mut loan.pass,
            findings,
            sink: cross_file,
        };
        let reader = match file.language {
            FileLanguage::Claimed(lang_num) if is_available => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                split.workers.get_mut(lang_idx).and_then(Option::as_mut)
            }
            FileLanguage::Unclaimed | FileLanguage::Claimed(_) => None,
        };
        let result = match reader {
            Some(reader) => self.lend.visit_with_reader(worker, reader),
            None => self.lend.evaluate_no_lend(worker),
        };
        drop(loan);
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        self.leave_scan_window(scan_start, rules_in, added);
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
