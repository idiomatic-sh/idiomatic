//! Primary per-file scanning service (`ScanService`), its `ScanEnv`, and `WorkerFile::visit_with`.

use super::concepts::crossing_origins::interface::ProjectTables;
use super::concepts::crossing_origins::types::{CutFrontier, SinkEvent};
use super::concepts::evaluation::service::evaluate_file_body;
use super::concepts::file_lend::interface::{WholeFileOpeners, WholeFileWorker as _};
use super::concepts::file_lend::service::{forward_sink, leave_scan_window, visit_with_reader};
use super::concepts::file_lend::types::{WorkerFile, WorkerFileParts};
use super::concepts::file_relations::interface::HostTables;
use super::concepts::file_visit::schema::resolve_file_demand;
use super::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use super::concepts::file_visit::types::{FrozenScan, ScanScratch};
use super::concepts::outcomes::types::{
    FileAnswers, OpenCounters, RuleAnswer, RuleOutcome, ScanCounters, ScanResult,
};
use super::concepts::rule_dispatch::schema::inc_rule;
use super::concepts::rule_eval::service::EvalServices;
use super::concepts::screening_pass::interface::ScreeningPass;
use super::constants::{
    EXECUTE_OPEN, EXECUTE_RULE_EVALUATE, EXECUTE_SCAN, EXECUTE_SCAN_DEMAND, OUTCOME_REFUSED,
};
use super::interface::{CrossFileSink, Scan, ScanWorkers, WorkerState};
use super::types::{FileLanguage, FileRead, JobRules, ProjectNotes, ScanFile, ScanInputs};
use crate::screen::interface::Screen;
use instrumentation::Instruments;
use ryo_language::{FactSource, LanguageNumber, TypedReader};
use ryo_operators::Run;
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
    /// Measuring adapter for `execute.*` points and outcomes.
    type Instruments: Instruments;
}

/// Concrete [`Scan`] service holding its injected collaborators.
#[derive(Debug)]
pub struct ScanService<E>
where
    E: ScanEnv,
{
    /// Two-pass per-file screening pass.
    pass: E::ScreeningPass,
    /// Operator evaluator.
    run: E::Run,
    /// Worker store factory.
    stores: E::Stores,
    /// Program binder.
    bind: E::Bind,
    /// Owner-side screen preparer.
    prepare_screens: E::PrepareScreens,
    /// Template locator cloned for each worker.
    locate: E::Locate,
    /// Relation catalog metadata.
    catalog: E::Catalog,
    /// Declared and unknown symbol terms.
    terms: E::Terms,
    /// Typed per-language worker opener.
    openers: E::Openers,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E> ScanService<E>
where
    E: ScanEnv,
{
    /// Receives every collaborator at composition time, ending with `instruments`.
    #[expect(
        clippy::too_many_arguments,
        reason = "ScanService constructor receives the full injected collaborator kit from the composition root."
    )]
    #[must_use = "Constructing ScanService has no effect unless Scan or ScanWorkers methods are called."]
    pub fn new(
        pass: E::ScreeningPass,
        run: E::Run,
        stores: E::Stores,
        bind: E::Bind,
        prepare_screens: E::PrepareScreens,
        locate: E::Locate,
        catalog: E::Catalog,
        terms: E::Terms,
        openers: E::Openers,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            pass,
            run,
            stores,
            bind,
            prepare_screens,
            locate,
            catalog,
            terms,
            openers,
            instruments,
        }
    }

    /// Packs borrowed evaluation collaborators without exposing `ScanService` downward.
    fn eval_services(
        &self,
    ) -> EvalServices<'_, E::ScreeningPass, E::Run, E::Catalog, E::Instruments> {
        EvalServices {
            pass: &self.pass,
            runner: &self.run,
            catalog: &self.catalog,
            instruments: &self.instruments,
        }
    }
}

impl<S, L, H, W> WorkerState for ScanScratch<'_, S, L, H, W>
where
    S: Tables,
    L: Locate,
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
    >
    where
        Self: 's;

    fn share<'p>(&self, inputs: ScanInputs<'p, Self::Host>) -> Self::Shared<'p>
    where
        Self::Host: 'p,
    {
        prepare_frozen_scan(
            inputs,
            &self.bind,
            &self.prepare_screens,
            &self.catalog,
            &self.instruments,
        )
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
        let open_start = self.instruments.enter(EXECUTE_OPEN);
        let core = open_worker_core(
            shared,
            share,
            rules,
            &self.stores,
            &self.locate,
            &self.terms,
            &self.instruments,
        );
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
        ScanScratch::from_parts(Some(core), open_counters, workers)
    }
}

impl<E> Scan for ScanService<E>
where
    E: ScanEnv,
{
    fn scan<'s, X>(
        &'s self,
        file: ScanFile<'_, Self::Project>,
        scratch: &mut Self::Scratch<'s>,
        findings: &mut FileAnswers<Self::Store>,
        cross_file: &mut X,
    ) -> ScanResult
    where
        X: CrossFileSink<Self::Store>,
    {
        let scan_start = self.instruments.enter(EXECUTE_SCAN);
        let rules_in = Count::from(file.rules.rules.len());
        let before_findings = findings.rules.len();

        let demand_start = self.instruments.enter(EXECUTE_SCAN_DEMAND);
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
                    .outcome(EXECUTE_RULE_EVALUATE, OUTCOME_REFUSED);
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
            leave_scan_window(&self.instruments, scan_start, rules_in, added);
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
        );
        let services = self.eval_services();

        let result = match file.language {
            FileLanguage::Claimed(lang_num) if is_available => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                match scratch
                    .workers_mut()
                    .get_mut(lang_idx)
                    .and_then(Option::as_mut)
                {
                    Some(worker) => {
                        let wf = WorkerFile::from_parts(WorkerFileParts {
                            file,
                            demand,
                            scratch: &mut pass_scratch,
                            findings,
                            sink: &mut sink_fn,
                        });
                        worker.scan(wf)
                    }
                    None => evaluate_file_body::<_, _, _, _, dyn FactSource, _, _, _, _>(
                        services,
                        &file,
                        &demand,
                        None,
                        &mut pass_scratch,
                        findings,
                        &mut sink_fn,
                    ),
                }
            }
            FileLanguage::Unclaimed | FileLanguage::Claimed(_) => {
                evaluate_file_body::<_, _, _, _, dyn FactSource, _, _, _, _>(
                    services,
                    &file,
                    &demand,
                    None,
                    &mut pass_scratch,
                    findings,
                    &mut sink_fn,
                )
            }
        };

        scratch.restore_core(pass_scratch.take_core());
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        leave_scan_window(&self.instruments, scan_start, rules_in, added);
        result
    }
}

impl<S, L, H, P> WorkerFile<'_, '_, S, L, H, P>
where
    S: Tables,
    L: Locate,
    H: HostTables,
    P: ProjectTables,
{
    /// Drives one claimed file through the worker's retained `TypedReader`.
    pub fn visit_with<E, R>(self, scan: &ScanService<E>, reader: &mut R) -> ScanResult
    where
        E: ScanEnv<Locate = L, Host = H, Project = P>,
        E::Stores: StoreFactory<Store = S>,
        R: TypedReader,
    {
        visit_with_reader(self, scan.eval_services(), reader)
    }
}
