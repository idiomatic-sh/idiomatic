//! Concrete `CrossFileService<E>` implementation and its `CrossFileEnv` collaborator environment.

use super::concepts::budget::interface::RuleBudget;
use super::concepts::carry::service::CarryService;
use super::concepts::carry::types::Handover;
use super::concepts::evaluate::service::EvaluateService;
use super::concepts::framing::service::FramingService;
use super::concepts::framing::types::ShardData;
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::last_reader::service::LastReaderService;
use super::concepts::missing::interface::MissingContribution;
use super::concepts::population::service::PopulationService;
use super::concepts::population::types::{
    ClosedPopulations, ProjectPopulation, ProjectPopulationSlot,
};
use super::concepts::project_collect::service::ProjectCollectService;
use super::concepts::project_collect::types::ClosedCollectRequest;
use super::concepts::spread::interface::CrossFileSpread;
use super::concepts::spread::types::CrossFileJobs;
use super::errors::CrossFileError;
use super::interface::CrossFile;
use super::types::{
    CrossFileAnswers, CrossFileCount, CrossFilePoint, CrossFileRun, Handovers, ProjectInputs,
    RequestDependencies, RequestUnread,
};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::RuleAnswer;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::LanguagePort;
use ryo_operators::{RuleOrdinal, Run};
use ryo_programs::Programs;
use ryo_relations::{Catalog, Description};
use ryo_table::{Count, PackTables, StoreFactory, StoredRead as _, WorkerShare};
use ryo_tree::Locate;
use std::sync::Arc;

/// Collaborator environment injected into [`CrossFileService`].
pub trait CrossFileEnv: Send + Sync {
    /// Static linked-language port used for pre-file and closed project reads.
    type Language: LanguagePort;
    /// Table store factory creating one worker store per shard.
    type Stores: StoreFactory + Send + Sync;
    /// Host table supplier fixed by the composing edge.
    type Host: HostTables;
    /// Static catalog metadata.
    type Catalog: Catalog + Send + Sync;
    /// Static relation description metadata (`needs_notes`).
    type Description: Description + Send + Sync;
    /// Operator graph evaluator.
    type Run: Run<<Self::Stores as StoreFactory>::Store> + Send + Sync;
    /// Template line/column locator cloned per file on each shard.
    type Locate: Locate + Clone + Send + Sync;
    /// Shard spreading policy (`SerialSpread` or a scheduler-backed implementation).
    type Spread: CrossFileSpread<<Self::Stores as StoreFactory>::Store>;
    /// Per-rule budget guard (`UnboundedBudget` or resident-memory guard).
    type Budget: RuleBudget;
    /// Late open error lookup for inventory slots missing a contribution.
    type Missing: MissingContribution;
    /// Measuring adapter for `cross_file.*` points and outcomes.
    type Instruments: Instruments + Clone;
}

/// Environment-specialized per-file project population sub-service.
type EnvPopulationService<E> = PopulationService<
    <E as CrossFileEnv>::Language,
    <E as CrossFileEnv>::Stores,
    <E as CrossFileEnv>::Catalog,
    <E as CrossFileEnv>::Description,
    <E as CrossFileEnv>::Instruments,
>;

/// Environment-specialized shard evaluation sub-service.
type EnvEvaluateService<E> = EvaluateService<
    <E as CrossFileEnv>::Stores,
    <E as CrossFileEnv>::Catalog,
    <E as CrossFileEnv>::Run,
    <E as CrossFileEnv>::Locate,
    <E as CrossFileEnv>::Budget,
    <E as CrossFileEnv>::Instruments,
>;

/// Concrete [`CrossFile`] service owning its constructed sub-services and collaborators.
#[derive(Debug)]
pub struct CrossFileService<E>
where
    E: CrossFileEnv,
{
    /// Shared worker store factory.
    stores: Arc<E::Stores>,
    /// Handover suffix finalization and coordinator join sub-service.
    carry: CarryService<E::Instruments>,
    /// Pre-scan per-file project population sub-service.
    population: EnvPopulationService<E>,
    /// Closed project population collection and caching sub-service.
    project_collect: ProjectCollectService<E::Language, E::Catalog, E::Missing, E::Instruments>,
    /// Work-group planning and framing sub-service.
    framing: FramingService<E::Catalog, E::Instruments>,
    /// Interleaved shard evaluation sub-service.
    evaluate: EnvEvaluateService<E>,
    /// Last-reader release sub-service.
    last_reader: LastReaderService<E::Instruments>,
    /// Shard spread policy.
    spread: E::Spread,
    /// Measuring adapter.
    instruments: E::Instruments,
}

/// Collected closed project population slots, dependencies, and unread files across requests.
struct CollectedRequests {
    /// Closed population resolution per request index.
    pop_slots: Vec<ProjectPopulationSlot>,
    /// Per-request consulted and observed dependency metadata.
    dependencies: Vec<RequestDependencies>,
    /// Per-request unread files encountered during closed population collection.
    unread: Vec<RequestUnread>,
}

impl<E> CrossFileService<E>
where
    E: CrossFileEnv,
{
    /// Receives every cross-file collaborator at composition time, ending with `instruments`.
    // ignore: idiomatic.arch/no-lint-suppressions - Form B CrossFileEnv constructor injects 10 collaborators mandated by engine/api.txt
    #[expect(
        clippy::too_many_arguments,
        reason = "Form B CrossFileEnv constructor injects 10 collaborators mandated by engine/api.txt."
    )]
    #[must_use = "Constructing CrossFileService has no effect unless CrossFile methods are called."]
    pub fn new(
        language: E::Language,
        stores: E::Stores,
        catalog: E::Catalog,
        description: E::Description,
        run: E::Run,
        locate: E::Locate,
        spread: E::Spread,
        budget: E::Budget,
        missing: E::Missing,
        instruments: E::Instruments,
    ) -> Self {
        let language = Arc::new(language);
        let stores = Arc::new(stores);
        let catalog = Arc::new(catalog);
        let carry = CarryService::new(instruments.clone());
        let population = PopulationService::new(
            Arc::clone(&language),
            Arc::clone(&stores),
            Arc::clone(&catalog),
            description,
            instruments.clone(),
        );
        let project_collect = ProjectCollectService::new(
            language,
            Arc::clone(&catalog),
            missing,
            instruments.clone(),
        );
        let framing = FramingService::new(Arc::clone(&catalog), instruments.clone());
        let evaluate = EvaluateService::new(
            Arc::clone(&stores),
            catalog,
            run,
            locate,
            budget,
            instruments.clone(),
        );
        let last_reader = LastReaderService::new(instruments.clone());
        Self {
            stores,
            carry,
            population,
            project_collect,
            framing,
            evaluate,
            last_reader,
            spread,
            instruments,
        }
    }

    /// Collects or reuses closed project populations per request union of wanted project relations.
    fn collect_request_populations(
        &self,
        run: &CrossFileRun<'_, E::Host>,
        coord_store: &mut <E::Stores as StoreFactory>::Store,
        joined: &JoinedHandovers<<E::Stores as StoreFactory>::Store>,
        retained: &mut ClosedPopulations<
            <<E::Stores as StoreFactory>::Store as PackTables>::Packed,
        >,
    ) -> CollectedRequests {
        let mut pop_slots = Vec::with_capacity(run.requests.len());
        let mut dependencies = Vec::new();
        let mut unread = Vec::new();

        for req in run.requests {
            let mut wanted = Vec::new();
            for closed_rule in req.rules {
                for rel in self
                    .framing
                    .project_relations_for_rule(req.programs, closed_rule.rule)
                {
                    if !wanted.contains(&rel) {
                        wanted.push(rel);
                    }
                }
            }
            if wanted.is_empty() {
                pop_slots.push(ProjectPopulationSlot::None);
                continue;
            }
            let collect_req = ClosedCollectRequest {
                inputs: &req.inputs,
                inventory_files: req.inventory_files,
                joined,
                wanted: &wanted,
            };
            match self
                .project_collect
                .ensure_closed_population(coord_store, &collect_req, retained)
            {
                Ok(key) => {
                    if let Some(pop) = retained.find(&key) {
                        dependencies.push(RequestDependencies {
                            request: req.request,
                            consulted: pop.consulted.clone(),
                            observed: pop.observed.clone(),
                        });
                        if !pop.refused.is_empty() {
                            unread.push(RequestUnread {
                                request: req.request,
                                files: pop.refused.clone().into_boxed_slice(),
                            });
                        }
                    }
                    pop_slots.push(ProjectPopulationSlot::Cached(key));
                }
                Err(refusal) => {
                    pop_slots.push(ProjectPopulationSlot::Refused(refusal));
                }
            }
        }
        CollectedRequests {
            pop_slots,
            dependencies,
            unread,
        }
    }
}

impl<E> CrossFile for CrossFileService<E>
where
    E: CrossFileEnv,
{
    type Store = <E::Stores as StoreFactory>::Store;
    type Host = E::Host;
    type Instruments = E::Instruments;

    fn project_population(
        &self,
        programs: &Programs,
        selected: &[RuleOrdinal],
        inputs: ProjectInputs<'_>,
    ) -> ProjectPopulation<<Self::Store as PackTables>::Packed, Self::Instruments> {
        self.population
            .build_project_population(programs, selected, &inputs)
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        self.carry.finalize_handover(handover);
    }

    fn cross_file(
        &self,
        run: CrossFileRun<'_, Self::Host>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError> {
        let phase_start = self.instruments.enter(CrossFilePoint::CrossFile.into());
        let mut coord_store = self.stores.worker(WorkerShare(Count::from(1_usize)));
        let joined = match self.carry.join_handovers(handed, &mut coord_store) {
            Ok(joined) => joined,
            Err(_err) => {
                self.instruments.leave(phase_start, &[]);
                return Err(CrossFileError::WorkersFailed);
            }
        };

        let collected = self.collect_request_populations(&run, &mut coord_store, &joined, retained);
        let work_plan = self
            .framing
            .plan_work_groups(&run, &collected.pop_slots, &joined);

        let share_start = self.instruments.enter(CrossFilePoint::Share.into());
        let shared_words = ryo_symbols::intern::service::share(&joined.words);
        self.instruments.leave(share_start, &[]);

        let spread_result = {
            let data = ShardData {
                run: &run,
                joined: &joined,
                shared_words: &shared_words,
                retained,
                tracker: &work_plan.tracker,
                groups: &work_plan.groups,
            };
            let runner = |ordinal, width| self.evaluate.run_shard(&data, ordinal, width);
            let jobs = CrossFileJobs::new(
                Count::from(work_plan.groups.len()),
                run.registered_work,
                &runner,
            );
            self.spread.spread(jobs)
        };

        self.last_reader.release_all(&work_plan.tracker, &joined);

        let rules = spread_result?.into_ordered();
        let total_rows: u64 = rules
            .iter()
            .map(|entry| match &entry.answer {
                RuleAnswer::Rows { rows, .. } => {
                    u64::try_from(usize::from(rows.rows())).unwrap_or(u64::MAX)
                }
                RuleAnswer::Empty { .. } | RuleAnswer::Refused(_) | RuleAnswer::SyntaxRejected => {
                    0_u64
                }
            })
            .sum();
        self.instruments.leave(
            phase_start,
            &[MeasurementCount {
                name: CrossFileCount::RowsOut.into(),
                value: CountAmount::from(total_rows),
            }],
        );
        Ok(CrossFileAnswers {
            rules,
            dependencies: collected.dependencies,
            unread: collected.unread.into_boxed_slice(),
        })
    }
}
