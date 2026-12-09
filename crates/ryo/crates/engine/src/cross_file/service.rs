//! Concrete `CrossFileService<E>` implementation and its `CrossFileEnv` collaborator environment.

use super::concepts::budget::interface::RuleBudget;
use super::concepts::carry::service::{finalize_handover, join_handovers};
use super::concepts::carry::types::Handover;
use super::concepts::evaluate::service::run_shard;
use super::concepts::framing::schema::project_relations_for_rule;
use super::concepts::framing::service::plan_work_groups;
use super::concepts::framing::types::ShardContext;
use super::concepts::joined::types::JoinedHandovers;
use super::concepts::last_reader::service::release_all;
use super::concepts::missing::interface::MissingContribution;
use super::concepts::population::service::build_project_population;
use super::concepts::population::types::{
    ClosedPopulations, ProjectPopulation, ProjectPopulationSlot,
};
use super::concepts::project_collect::service::ensure_closed_population;
use super::concepts::spread::interface::CrossFileSpread;
use super::concepts::spread::types::CrossFileJobs;
use super::constants::{CROSS_FILE_CROSS_FILE, CROSS_FILE_SHARE, ROWS_OUT};
use super::errors::CrossFileError;
use super::interface::CrossFile;
use super::types::{
    CrossFileAnswers, CrossFileRun, Handovers, ProjectInputs, RequestDependencies, RequestUnread,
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

/// Concrete [`CrossFile`] service holding its injected collaborators.
#[derive(Debug)]
pub struct CrossFileService<E>
where
    E: CrossFileEnv,
{
    /// Linked-language port.
    language: E::Language,
    /// Worker store factory.
    stores: E::Stores,
    /// Relation catalog metadata.
    catalog: E::Catalog,
    /// Relation description metadata.
    description: E::Description,
    /// Operator evaluator.
    run: E::Run,
    /// Template locator cloned per file.
    locate: E::Locate,
    /// Shard spread policy.
    spread: E::Spread,
    /// Per-rule budget check.
    budget: E::Budget,
    /// Missing-contribution error provider.
    missing: E::Missing,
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
    #[expect(
        clippy::too_many_arguments,
        reason = "CrossFileService constructor receives the full injected collaborator kit from the composition root."
    )]
    #[must_use = "Constructing CrossFileService has no effect unless CrossFile methods are called."]
    pub const fn new(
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
        Self {
            language,
            stores,
            catalog,
            description,
            run,
            locate,
            spread,
            budget,
            missing,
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
                for rel in project_relations_for_rule(&self.catalog, req.programs, closed_rule.rule)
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
            match ensure_closed_population(
                &self.language,
                coord_store,
                &self.catalog,
                &self.missing,
                &req.inputs,
                req.inventory_files,
                joined,
                &wanted,
                retained,
                &self.instruments,
            ) {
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
        build_project_population(
            &self.language,
            &self.stores,
            &self.catalog,
            &self.description,
            programs,
            selected,
            &inputs,
            self.instruments.clone(),
        )
    }

    fn receive(&self, handover: &mut Handover<Self::Store>) {
        finalize_handover(handover, &self.instruments);
    }

    fn cross_file(
        &self,
        run: CrossFileRun<'_, Self::Host>,
        handed: Handovers<Self::Store>,
        retained: &mut ClosedPopulations<<Self::Store as PackTables>::Packed>,
    ) -> Result<CrossFileAnswers<Self::Store>, CrossFileError> {
        let phase_start = self.instruments.enter(CROSS_FILE_CROSS_FILE);
        let mut coord_store = self.stores.worker(WorkerShare(Count::from(1_usize)));
        let joined = match join_handovers(handed, &mut coord_store, &self.instruments) {
            Ok(joined) => joined,
            Err(_err) => {
                self.instruments.leave(phase_start, &[]);
                return Err(CrossFileError::WorkersFailed);
            }
        };

        let collected = self.collect_request_populations(&run, &mut coord_store, &joined, retained);
        let work_plan = plan_work_groups(
            &self.catalog,
            &run,
            &collected.pop_slots,
            &joined,
            &self.instruments,
        );

        let share_start = self.instruments.enter(CROSS_FILE_SHARE);
        let shared_words = ryo_symbols::intern::service::share(&joined.words);
        self.instruments.leave(share_start, &[]);

        let spread_result = {
            let ctx = ShardContext {
                run: &run,
                joined: &joined,
                shared_words: &shared_words,
                retained,
                tracker: &work_plan.tracker,
                groups: &work_plan.groups,
                catalog: &self.catalog,
                runner: &self.run,
                locate: &self.locate,
                budget: &self.budget,
                instruments: &self.instruments,
            };
            let runner = |ordinal, width| run_shard(&self.stores, &ctx, ordinal, width);
            let jobs = CrossFileJobs::new(
                Count::from(work_plan.groups.len()),
                run.registered_work,
                &runner,
            );
            self.spread.spread(jobs)
        };

        release_all(&work_plan.tracker, &joined, &self.instruments);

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
                name: ROWS_OUT,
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
