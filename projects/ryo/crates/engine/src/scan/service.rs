//! Primary per-file scanning service (`ScanService`) and its `ScanFamilyServicePort`.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, POINT_EXECUTE_CARRY_GATHER, POINT_EXECUTE_CLOSE,
    POINT_EXECUTE_FACTS_FILL, POINT_EXECUTE_OPEN, POINT_EXECUTE_OPEN_HOST_TABLES,
    POINT_EXECUTE_OPEN_SEEDED, POINT_EXECUTE_OPEN_TREE, POINT_EXECUTE_RULE_CARRY,
    POINT_EXECUTE_RULE_COVERAGE, POINT_EXECUTE_RULE_EVALUATE, POINT_EXECUTE_RULE_FRAME,
    POINT_EXECUTE_RULE_FRONTIER, POINT_EXECUTE_RULE_LOCATE, POINT_EXECUTE_SCAN,
    POINT_EXECUTE_SCAN_BIND, POINT_EXECUTE_SCAN_CHECKS, POINT_EXECUTE_SCAN_CLEAR,
    POINT_EXECUTE_SCAN_CONTENTS, POINT_EXECUTE_SCAN_DEMAND, POINT_EXECUTE_SCAN_EVALUATION,
    POINT_EXECUTE_SCAN_FILL, POINT_EXECUTE_SCAN_GROUP_ENTRIES, POINT_EXECUTE_SCAN_NAMED,
    POINT_EXECUTE_SCAN_NEXT_FILE, POINT_EXECUTE_SCAN_PROJECT_TABLES, POINT_EXECUTE_SCAN_PUBLISH,
    POINT_EXECUTE_SCAN_READ_PARSE, POINT_EXECUTE_SCAN_RESET_FACTS, POINT_EXECUTE_SHARE,
    POINT_EXECUTE_SHARE_CATALOG, POINT_EXECUTE_SHARE_CROSSINGS, POINT_EXECUTE_SHARE_UPFRONT,
    WIRE_OUTCOME_CERTIFIED, WIRE_OUTCOME_COMPLETE, WIRE_OUTCOME_COMPUTED, WIRE_OUTCOME_EMPTY,
    WIRE_OUTCOME_NO_TABLE, WIRE_OUTCOME_PARTIAL, WIRE_OUTCOME_PRODUCTIVE, WIRE_OUTCOME_REFUSED,
    WIRE_OUTCOME_REUSED, WIRE_OUTCOME_SKIPPED,
};
use crate::scan::interface::ScanServicePort;

use super::interface::{
    CrossFileSinkServicePort, ScanPreparationServicePort, ScanSessionServicePort,
    ScanWorkersServicePort, WorkerStateServicePort,
};
use super::types::FileAnswers;
use super::types::OpenCounters;
use super::types::RuleOutcome;
use super::types::ScanCounters;
use super::types::ScanResult;
use super::types::{
    FileLanguage, FileRead, JobRules, ProjectNotes, ScanCount, ScanFile, ScanInputs, ScanOutcome,
    ScanPoint,
};
use crate::demand::interface::DemandServicePort;
use crate::file_lend::interface::FileLendServicePort;
use crate::file_lend::interface::{NoLendServicePort as _, ReaderLendServicePort as _};
use crate::file_visit::interface::{
    FilePreparationServicePort as _, FileVisitServicePort, LanguageGroupsServicePort as _,
};
use crate::file_visit::types::{ScanScratch, SharedScan};
use crate::scan::types::CutFrontier;
use crate::scan::types::{CarrySource, CarryTable, RuleCount};
use crate::scan::types::{
    InputReadFailure, PartialRelation as PartialOrigin, PartialTarget, RuleAnswer, ScanLanguage,
};
use crate::scan_family::interface::ScanFamilyServicePort;
use crate::whole_file_openers::interface::WholeFileOpenersServicePort;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::StepCount;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::Presence;
use std::panic::{self, AssertUnwindSafe};

/// Concrete [`ScanServicePort`] service holding its constructed sub-services and openers.
pub(super) struct ScanService<W, I, B = ()> {
    /// Policies selected at construction.
    policies: W,
    /// Shared measurement adapter.
    instruments: I,
    /// An open worker or an active file loan.
    binding: B,
}
/// Collaborators shared by all workers of this scan.
pub(super) struct ScanPolicies<E, Demand, Visit, Lend> {
    /// Resolve per-file plans against the worker selection cache.
    demand: Demand,
    /// Owner-side preparation and worker-open sub-service.
    visit: Visit,
    /// Per-file reader delivery and evaluation sub-service.
    lend: Lend,
    /// Typed per-language worker opener.
    family: E,
}
impl<W, I, B> Debug for ScanService<W, I, B> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanService))
            .finish_non_exhaustive()
    }
}

impl<W, I> AsRef<W> for ScanService<W, I> {
    fn as_ref(&self) -> &W {
        &self.policies
    }
}
impl<W, I: Instruments, B> ScanService<&W, &I, B> {
    /// Finish the measurement on the same recorder that entered it.
    fn leave_scan_window(&self, start: I::Start, rules_in: Count, rules_out: Count) {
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
}
impl<E: ScanFamilyServicePort<Instruments = I>, Demand, Visit, Lend, I: Instruments>
    ScanService<ScanPolicies<E, Demand, Visit, Lend>, I>
{
    /// Keep a single worker graph for the request.
    pub(super) fn new(demand: Demand, visit: Visit, lend: Lend, family: E, instruments: I) -> Self {
        Self {
            policies: ScanPolicies {
                demand,
                visit,
                lend,
                family,
            },
            instruments,
            binding: (),
        }
    }
    /// Retain the same policies and recorder across the entire worker.
    fn bind<B>(&self, binding: B) -> ScanService<&ScanPolicies<E, Demand, Visit, Lend>, &I, B> {
        ScanService {
            policies: &self.policies,
            instruments: &self.instruments,
            binding,
        }
    }
}

impl<S, L, W, I, Exec: RunServicePort<S>, P> WorkerStateServicePort
    for ScanService<&P, &I, ScanScratch<'_, S, L, W, I, Exec>>
where
    S: Tables,
    I: Instruments,
{
    #[cfg(test)]
    fn opened_languages(&self) -> Vec<FileLanguage> {
        self.binding
            .core
            .as_ref()
            .expect(stringify!(returned worker core))
            .groups
            .keys()
            .map(|key| key.language)
            .collect()
    }

    fn open_counters(&self) -> OpenCounters {
        self.binding.open_counters
    }

    fn close(mut self) {
        let close_start = self.binding.instruments.enter(ScanPoint::Close.into());
        if let Some(mut core) = self.binding.core.take() {
            for (_, mut group) in core.groups {
                for table in group.fact_cache {
                    group.buffers.writes().release(table);
                }
                group.buffers.ended();
                group.buffers.request_ended();
            }
            for (_, group_tables) in core.group_host_tables {
                for (_, entry) in group_tables {
                    if let Ok(table) = entry {
                        core.host_buffers.writes().release(table);
                    }
                }
            }
        }
        self.binding.workers.clear();
        self.binding.instruments.leave(close_start, &[]);
    }
}

impl<E, Demand, Visit, Lend> ScanWorkersServicePort
    for ScanService<ScanPolicies<E, Demand, Visit, Lend>, E::Instruments>
where
    E: ScanFamilyServicePort,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
{
    type Instruments = E::Instruments;
    type Store = <E::Stores as StoreFactory>::Store;
    type Host = E::Host;
    type Project = E::Project;
    type Shared<'p> = SharedScan<'p, <<E::Stores as StoreFactory>::Store as PackTables>::Packed>;
    type Scratch<'s>
        = ScanService<
        &'s ScanPolicies<E, Demand, Visit, Lend>,
        &'s E::Instruments,
        ScanScratch<
            's,
            <E::Stores as StoreFactory>::Store,
            E::Locate,
            <E::Openers as WholeFileOpenersServicePort>::Reader<'s>,
            E::Instruments,
            Visit::Worker,
        >,
    >
    where
        Self: 's;

    type Preparation<'a, 'p, W>
        = ScanService<
        &'a ScanPolicies<E, Demand, Visit, Lend>,
        &'a E::Instruments,
        (&'p [E::Host], &'p [W], &'p W),
    >
    where
        Self: 'a,
        Self::Host: 'p,
        W: SourceWordsServicePort + 'p;
    fn open<'s, 'p>(
        &'s self,
        shared: &'s Self::Shared<'p>,
        share: WorkerShare,
        rules: JobRules<'s>,
    ) -> Self::Scratch<'s>
    where
        'p: 's,
    {
        let open_start = ScanServicePort::instruments(self).enter(ScanPoint::Open.into());
        let core = self
            .policies
            .visit
            .open_core_with_hosts(shared, share, rules);
        let open_counters = core.open_counters;
        let lang_count = shared.frozen.vocabularies.len();
        let mut workers = Vec::with_capacity(lang_count);
        for lang_idx in 0_usize..lang_count {
            let lang_num = LanguageNumber::from(u32::try_from(lang_idx).unwrap_or(u32::MAX));
            let active = shared
                .frozen
                .target_languages
                .contains(&FileLanguage::Claimed(lang_num));
            if active {
                workers.push(Some(self.policies.family.openers().open(lang_num)));
            } else {
                workers.push(None);
            }
        }
        self.instruments.leave(open_start, &[]);
        self.bind(ScanScratch::from_parts(
            Some(core),
            open_counters,
            workers,
            self.instruments.clone(),
        ))
    }
}

impl<E, Demand, Visit, Lend> ScanServicePort
    for ScanService<ScanPolicies<E, Demand, Visit, Lend>, E::Instruments>
where
    E: ScanFamilyServicePort,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
{
    fn instruments(&self) -> &Self::Instruments {
        &self.instruments
    }
    type Session<'a, 's, O, X>
        = ScanService<
        &'a ScanPolicies<E, Demand, Visit, Lend>,
        &'a E::Instruments,
        (
            &'a [Self::Project],
            &'a O,
            &'a mut X,
            &'a mut Self::Scratch<'s>,
        ),
    >
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;
}

impl<'a, W, P, I: Instruments, O, X, T, B> From<(&'a W, T, O, X, B)>
    for ScanService<&'a P, &'a I, (T, O, X, B)>
where
    W: ScanServicePort<Instruments = I> + AsRef<P>,
{
    fn from((owner, projects, observer, sink, scratch): (&'a W, T, O, X, B)) -> Self {
        Self {
            policies: owner.as_ref(),
            instruments: owner.instruments(),
            binding: (projects, observer, sink, scratch),
        }
    }
}
impl<'a, 's, E, Demand, Visit, Lend, O, X>
    ScanSessionServicePort<<<E::Stores as StoreFactory>::Store as Tables>::Answers>
    for ScanService<
        &'a ScanPolicies<E, Demand, Visit, Lend>,
        &'a E::Instruments,
        (
            &'a [E::Project],
            &'a O,
            &'a mut X,
            &'a mut ScanService<
                &'s ScanPolicies<E, Demand, Visit, Lend>,
                &'s E::Instruments,
                ScanScratch<
                    's,
                    <E::Stores as StoreFactory>::Store,
                    E::Locate,
                    <E::Openers as WholeFileOpenersServicePort>::Reader<'s>,
                    E::Instruments,
                    Visit::Worker,
                >,
            >,
        ),
    >
where
    E: ScanFamilyServicePort + 's,
    's: 'a,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
    X: CrossFileSinkServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
    O: FileProject,
{
    fn scan(
        mut self,
        file: ScanFile<'_>,
        findings: &mut FileAnswers<<<E::Stores as StoreFactory>::Store as Tables>::Answers>,
    ) -> ScanResult {
        let (projects, observer, ref mut cross_file, ref mut scratch) = self.binding;
        let owner = self.policies;
        let scan_start = self.instruments.enter(ScanPoint::Scan.into());
        let rules_in = Count::from(file.rules.rules.len());
        let before_findings = findings.rules.len();

        let ScanScratch {
            core: core_slot,
            common_demands,
            open_counters,
            workers,
            ..
        } = &mut scratch.binding;
        let Some(core_ref) = core_slot.as_ref() else {
            self.instruments.leave(scan_start, &[]);
            return ScanResult {
                counters: ScanCounters::default(),
                status: Ok(()),
            };
        };
        let demand = owner.demand.resolve_file_demand(
            common_demands,
            core_ref.shared,
            &core_ref.host_refusals,
            file.language,
            file.rules,
        );

        if demand.has_plan == Presence::Absent && file.project == ProjectNotes::Unwanted {
            let mut counters = ScanCounters::default();
            for item in &demand.initial_refusals {
                counters.refused =
                    RuleCount::from(u64::from(counters.refused).saturating_add(1_u64));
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
        if let Some(core) = core_slot.as_mut() {
            Visit::LanguageOpener::from((&owner.visit, core))
                .ensure_language_groups_opened(file.language);
        }
        let mut pass = ScanScratch::from_parts(
            core_slot.take(),
            *open_counters,
            Vec::<Option<()>>::new(),
            FileLendServicePort::instruments(&owner.lend).clone(),
        );
        let claimed_worker = match file.language {
            FileLanguage::Claimed(lang_num) if is_available => {
                let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
                workers.get_mut(lang_idx).and_then(Option::as_mut)
            }
            FileLanguage::Unclaimed | FileLanguage::Claimed(_) => None,
        };
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| match claimed_worker {
            Some(worker) => Lend::Visit::from((
                &owner.lend,
                &mut pass,
                &mut **cross_file,
                worker,
                projects,
                observer,
            ))
            .visit_with_reader(&file, demand, findings),
            None => Lend::Session::from((
                &owner.lend,
                &mut pass,
                &mut **cross_file,
                projects,
                observer,
            ))
            .evaluate_no_lend(&file, demand, findings),
        }));
        *core_slot = pass.core.take();
        let result = match outcome {
            Ok(done) => done,
            Err(payload) => panic::resume_unwind(payload),
        };
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        self.leave_scan_window(scan_start, rules_in, added);
        result
    }
}

impl From<ScanPoint> for PointName {
    fn from(value: ScanPoint) -> Self {
        match value {
            ScanPoint::Open => const { instrumentation::point_literal(POINT_EXECUTE_OPEN) },
            ScanPoint::OpenHostTables => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_HOST_TABLES) }
            }
            ScanPoint::OpenSeeded => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_SEEDED) }
            }
            ScanPoint::OpenTree => {
                const { instrumentation::point_literal(POINT_EXECUTE_OPEN_TREE) }
            }
            ScanPoint::ShareCatalog => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_CATALOG) }
            }
            ScanPoint::ShareUpfront => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_UPFRONT) }
            }
            ScanPoint::ShareCrossings => {
                const { instrumentation::point_literal(POINT_EXECUTE_SHARE_CROSSINGS) }
            }
            ScanPoint::ScanGroupEntries => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_GROUP_ENTRIES) }
            }
            ScanPoint::ScanResetFacts => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_RESET_FACTS) }
            }
            ScanPoint::RuleFrontier => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_FRONTIER) }
            }
            ScanPoint::FactFill => {
                const { instrumentation::point_literal(POINT_EXECUTE_FACTS_FILL) }
            }
            ScanPoint::Share => const { instrumentation::point_literal(POINT_EXECUTE_SHARE) },
            ScanPoint::Scan => const { instrumentation::point_literal(POINT_EXECUTE_SCAN) },
            ScanPoint::ScanBind => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_BIND) }
            }
            ScanPoint::ScanDemand => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_DEMAND) }
            }
            ScanPoint::ScanReadParse => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_READ_PARSE) }
            }
            ScanPoint::ScanContents => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CONTENTS) }
            }
            ScanPoint::ScanFill => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_FILL) }
            }
            ScanPoint::ScanChecks => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CHECKS) }
            }
            ScanPoint::ScanPublish => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_PUBLISH) }
            }
            ScanPoint::ScanNamed => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_NAMED) }
            }
            ScanPoint::ScanEvaluation => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_EVALUATION) }
            }
            ScanPoint::ScanProjectTables => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_PROJECT_TABLES) }
            }
            ScanPoint::ScanClear => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_CLEAR) }
            }
            ScanPoint::ScanNextFile => {
                const { instrumentation::point_literal(POINT_EXECUTE_SCAN_NEXT_FILE) }
            }
            ScanPoint::RuleFrame => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_FRAME) }
            }
            ScanPoint::RuleCoverage => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_COVERAGE) }
            }
            ScanPoint::RuleEvaluate => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_EVALUATE) }
            }
            ScanPoint::RuleCarry => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_CARRY) }
            }
            ScanPoint::CarryGather => {
                const { instrumentation::point_literal(POINT_EXECUTE_CARRY_GATHER) }
            }
            ScanPoint::RuleLocate => {
                const { instrumentation::point_literal(POINT_EXECUTE_RULE_LOCATE) }
            }
            ScanPoint::Close => const { instrumentation::point_literal(POINT_EXECUTE_CLOSE) },
        }
    }
}

impl From<ScanCount> for CountName {
    fn from(value: ScanCount) -> Self {
        match value {
            ScanCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            ScanCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl From<ScanOutcome> for OutcomeName {
    fn from(value: ScanOutcome) -> Self {
        match value {
            ScanOutcome::Skipped => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_SKIPPED) }
            }
            ScanOutcome::Certified => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_CERTIFIED) }
            }
            ScanOutcome::Productive => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_PRODUCTIVE) }
            }
            ScanOutcome::Empty => const { instrumentation::outcome_literal(WIRE_OUTCOME_EMPTY) },
            ScanOutcome::Computed => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_COMPUTED) }
            }
            ScanOutcome::Reused => const { instrumentation::outcome_literal(WIRE_OUTCOME_REUSED) },
            ScanOutcome::NoTable => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_NO_TABLE) }
            }
            ScanOutcome::Complete => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_COMPLETE) }
            }
            ScanOutcome::Partial => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_PARTIAL) }
            }
            ScanOutcome::Refused => {
                const { instrumentation::outcome_literal(WIRE_OUTCOME_REFUSED) }
            }
        }
    }
}

impl Display for InputReadFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_ref())
    }
}

impl Debug for ScanLanguage<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanLanguage))
            .field(stringify!(vocabulary), &self.vocabulary)
            .field(stringify!(linked), &self.linked)
            .field(stringify!(screen), &self.screen)
            .finish()
    }
}

impl Debug for ScanFile<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanFile))
            .field(stringify!(file), &self.file)
            .field(stringify!(path), &self.path)
            .field(stringify!(language), &self.language)
            .field(stringify!(read), &self.read)
            .field(stringify!(rules), &self.rules)
            .field(stringify!(project), &self.project)
            .finish_non_exhaustive()
    }
}

impl From<Relation> for PartialOrigin {
    #[inline]
    fn from(relation: Relation) -> Self {
        Self::Catalog(relation)
    }
}

impl From<RelationName> for PartialOrigin {
    #[inline]
    fn from(name: RelationName) -> Self {
        Self::Named(name)
    }
}

impl<'a> From<&'a PartialOrigin> for PartialTarget<'a> {
    #[inline]
    fn from(relation: &'a PartialOrigin) -> Self {
        match relation {
            PartialOrigin::Catalog(rel) => Self::Catalog(*rel),
            PartialOrigin::Named(name) => Self::Named(name),
        }
    }
}

impl<A> Debug for RuleAnswer<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Empty { partial } => f
                .debug_struct(stringify!(Empty))
                .field(stringify!(partial), partial)
                .finish(),
            Self::Refused(err) => f.debug_tuple(stringify!(Refused)).field(err).finish(),
            Self::Rows { partial, .. } => f
                .debug_struct(stringify!(Rows))
                .field(stringify!(partial), partial)
                .finish_non_exhaustive(),
            Self::SyntaxRejected => f.write_str(stringify!(SyntaxRejected)),
        }
    }
}

impl Default for ScanCounters {
    fn default() -> Self {
        Self {
            files_lent: Count::from(0_usize),
            skipped: RuleCount::default(),
            certified: RuleCount::default(),
            evaluated: RuleCount::default(),
            productive: RuleCount::default(),
            empty: RuleCount::default(),
            refused: RuleCount::default(),
            step_runs: StepCount::from(0_u64),
            nodes_made: StepCount::from(0_u64),
            distinct_pairs: Count::from(0_usize),
            literal_positions: Count::from(0_usize),
            visit_projects: Count::from(0_usize),
        }
    }
}

impl<A> Debug for RuleOutcome<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(RuleOutcome))
            .field(stringify!(binding), &self.binding)
            .field(stringify!(answer), &self.answer)
            .finish()
    }
}

impl<A> Default for FileAnswers<A> {
    fn default() -> Self {
        Self { rules: Vec::new() }
    }
}

impl<A> Debug for FileAnswers<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileAnswers))
            .field(stringify!(rules), &self.rules.len())
            .finish()
    }
}

impl<T> Copy for CarryTable<'_, T> {}

impl<T> Clone for CarryTable<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl Debug for CarrySource<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(CarrySource))
            .field(stringify!(paths), &self.paths)
            .field(stringify!(reserved), &self.reserved)
            .field(stringify!(absent), &self.absent)
            .field(stringify!(language), &self.language)
            .finish_non_exhaustive()
    }
}

impl Debug for ScanInputs<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanInputs))
            .field(stringify!(loads), &self.loads.len())
            .field(stringify!(bindings), &self.bindings.len())
            .field(stringify!(languages), &self.languages.len())
            .field(stringify!(targets), &self.targets.len())
            .field(stringify!(paths), &self.paths.len())
            .finish()
    }
}

impl<'a, 'p, W, P, I: Instruments, H, SW> From<(&'a W, &'p [H], &'p [SW], &'p SW)>
    for ScanService<&'a P, &'a I, (&'p [H], &'p [SW], &'p SW)>
where
    W: ScanServicePort<Instruments = I, Host = H> + AsRef<P>,
{
    fn from(
        (worker, hosted, source_words, unclaimed_words): (&'a W, &'p [H], &'p [SW], &'p SW),
    ) -> Self {
        Self {
            policies: worker.as_ref(),
            instruments: worker.instruments(),
            binding: (hosted, source_words, unclaimed_words),
        }
    }
}
impl<'a, 'p, E, Demand, Visit, Lend, SW> ScanPreparationServicePort<'p>
    for ScanService<
        &'a ScanPolicies<E, Demand, Visit, Lend>,
        &'a E::Instruments,
        (&'p [E::Host], &'p [SW], &'p SW),
    >
where
    E: ScanFamilyServicePort,
    E::Host: 'p,
    SW: SourceWordsServicePort + 'p,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
{
    type Shared = SharedScan<'p, <<E::Stores as StoreFactory>::Store as PackTables>::Packed>;
    fn share(self, inputs: ScanInputs<'p>) -> Self::Shared {
        let (hosted, source_words, unclaimed_words) = self.binding;
        Visit::Preparation::from((&self.policies.visit, hosted, source_words, unclaimed_words))
            .share_with_hosts(inputs)
    }
}
