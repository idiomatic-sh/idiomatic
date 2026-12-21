//! Primary per-file scanning service (`ScanService`) and its `ScanFamilyServicePort`.
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, COUNT_RULE_ORDINAL, POINT_EXECUTE_CARRY_GATHER,
    POINT_EXECUTE_CLOSE, POINT_EXECUTE_FACTS_FILL, POINT_EXECUTE_OPEN,
    POINT_EXECUTE_OPEN_HOST_TABLES, POINT_EXECUTE_OPEN_SEEDED, POINT_EXECUTE_OPEN_TREE,
    POINT_EXECUTE_RULE_BINDING, POINT_EXECUTE_RULE_CARRY, POINT_EXECUTE_RULE_COVERAGE,
    POINT_EXECUTE_RULE_EVALUATE, POINT_EXECUTE_RULE_FRAME, POINT_EXECUTE_RULE_FRONTIER,
    POINT_EXECUTE_RULE_LOCATE, POINT_EXECUTE_SCAN, POINT_EXECUTE_SCAN_BIND,
    POINT_EXECUTE_SCAN_CHECKS, POINT_EXECUTE_SCAN_CLEAR, POINT_EXECUTE_SCAN_CONTENTS,
    POINT_EXECUTE_SCAN_DEMAND, POINT_EXECUTE_SCAN_EVALUATION, POINT_EXECUTE_SCAN_FILL,
    POINT_EXECUTE_SCAN_GROUP_ENTRIES, POINT_EXECUTE_SCAN_NAMED, POINT_EXECUTE_SCAN_NEXT_FILE,
    POINT_EXECUTE_SCAN_PROJECT_TABLES, POINT_EXECUTE_SCAN_PUBLISH, POINT_EXECUTE_SCAN_READ_PARSE,
    POINT_EXECUTE_SCAN_RESET_FACTS, POINT_EXECUTE_SHARE, POINT_EXECUTE_SHARE_CATALOG,
    POINT_EXECUTE_SHARE_CROSSINGS, POINT_EXECUTE_SHARE_UPFRONT, WIRE_OUTCOME_CERTIFIED,
    WIRE_OUTCOME_COMPLETE, WIRE_OUTCOME_COMPUTED, WIRE_OUTCOME_EMPTY, WIRE_OUTCOME_NO_TABLE,
    WIRE_OUTCOME_PARTIAL, WIRE_OUTCOME_PRODUCTIVE, WIRE_OUTCOME_REFUSED, WIRE_OUTCOME_REUSED,
    WIRE_OUTCOME_SKIPPED,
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
    FilePreparationServicePort, FileVisitServicePort, LanguageGroupsServicePort,
};
use crate::file_visit::types::{InitialRefusal, ScanScratch, SharedScan};
use crate::scan::types::CutFrontier;
#[cfg(test)]
use crate::scan::types::OpenedLanguages;
use crate::scan::types::{CarrySource, CarryTable, RuleCount};
use crate::scan::types::{
    InputReadFailure, PartialRelation as PartialOrigin, PartialTarget, RuleAnswer, ScanLanguage,
};
use crate::scan_family::interface::ScanFamilyServicePort;
use crate::whole_file_openers::interface::WholeFileOpenersServicePort;
use core::fmt::{Debug, Display, Formatter, Result as FmtResult};
use core::ops::AddAssign;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::run::types::{RunCounts, StepCount};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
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
pub(super) struct ScanService<E, Demand, Visit, Lend, I> {
    /// Resolve per-file plans against the worker selection cache.
    demand: Demand,
    /// Owner-side preparation and worker-open sub-service.
    visit: Visit,
    /// Per-file reader delivery and evaluation sub-service.
    lend: Lend,
    /// Typed per-language worker opener.
    family: E,
    /// Shared measurement adapter.
    instruments: I,
}

impl<E, Demand, Visit, Lend, I> Debug for ScanService<E, Demand, Visit, Lend, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScanService))
            .finish_non_exhaustive()
    }
}

/// Concrete [`ScanScratch`] type projected from a worker family and file-visit service.
type FamilyScratch<'s, E, Visit> = ScanScratch<
    's,
    <<E as ScanFamilyServicePort>::Stores as StoreFactory>::Store,
    <E as ScanFamilyServicePort>::Locate,
    <<E as ScanFamilyServicePort>::Openers as WholeFileOpenersServicePort>::Reader<'s>,
    <E as ScanFamilyServicePort>::Instruments,
    <Visit as FileVisitServicePort<<E as ScanFamilyServicePort>::Stores>>::Worker,
>;

/// Owned worker scan scratch closed by [`WorkerStateServicePort`].
pub(super) struct ScanScratchWriter<'s, E, Visit>
where
    E: ScanFamilyServicePort + 's,
    Visit: FileVisitServicePort<E::Stores>,
{
    /// Active per-worker scratch buffers and language reader handles.
    scratch: FamilyScratch<'s, E, Visit>,
}

/// Scoped owner-side preparation reader binding hosted tables and source-word classifiers.
pub(super) struct ScanPrepReader<'a, 'p, Owner, W>
where
    Owner: ScanWorkersServicePort,
{
    /// Owning scan service.
    owner: &'a Owner,
    /// Shared host table providers.
    hosted: &'p [Owner::Host],
    /// Per-language source-word classifiers.
    source_words: &'p [W],
    /// Fallback unclaimed source-word classifier.
    unclaimed_words: &'p W,
}

/// Scoped per-file scan writer binding project providers, cross-file sink, and worker scratch.
pub(super) struct ScanSessionWriter<'a, 's, Owner, O, X>
where
    Owner: ScanWorkersServicePort + 's,
{
    /// Owning scan service.
    owner: &'a Owner,
    /// Selected project table providers.
    projects: &'a [Owner::Project],
    /// Project file observation adapter.
    observer: &'a O,
    /// Cross-file carry and frontier sink.
    sink: &'a mut X,
    /// Exclusive worker scan scratch.
    scratch: &'a mut Owner::Scratch<'s>,
}

impl<'s, E, Visit> ScanScratchWriter<'s, E, Visit>
where
    E: ScanFamilyServicePort + 's,
    Visit: FileVisitServicePort<E::Stores>,
{
    /// Wraps opened worker scratch and per-language readers for lifetime-scoped execution.
    pub(super) fn with(scratch: FamilyScratch<'s, E, Visit>) -> Self {
        Self { scratch }
    }
}

impl<'s, E, Visit> From<FamilyScratch<'s, E, Visit>> for ScanScratchWriter<'s, E, Visit>
where
    E: ScanFamilyServicePort + 's,
    Visit: FileVisitServicePort<E::Stores>,
{
    fn from(scratch: FamilyScratch<'s, E, Visit>) -> Self {
        Self::with(scratch)
    }
}

impl<'a, 'p, Owner, W> ScanPrepReader<'a, 'p, Owner, W>
where
    Owner: ScanWorkersServicePort,
{
    /// Binds owning scan service, host table suppliers, and source-word classifiers for `share`.
    pub(super) fn with(
        owner: &'a Owner,
        hosted: &'p [Owner::Host],
        source_words: &'p [W],
        unclaimed_words: &'p W,
    ) -> Self {
        Self {
            owner,
            hosted,
            source_words,
            unclaimed_words,
        }
    }
}

impl<'a, 's, Owner, O, X> ScanSessionWriter<'a, 's, Owner, O, X>
where
    Owner: ScanWorkersServicePort + 's,
{
    /// Binds scan service, project suppliers, observer, sink, and worker scratch for one file.
    pub(super) fn with(
        owner: &'a Owner,
        projects: &'a [Owner::Project],
        observer: &'a O,
        sink: &'a mut X,
        scratch: &'a mut Owner::Scratch<'s>,
    ) -> Self {
        Self {
            owner,
            projects,
            observer,
            sink,
            scratch,
        }
    }
}

/// Builds measurement counts marking a completed scan window.
fn scan_window_counts(rules_in: Count, rules_out: Count) -> [MeasurementCount; 2] {
    let in_count = u64::try_from(usize::from(rules_in)).unwrap_or(u64::MAX);
    let out_count = u64::try_from(usize::from(rules_out)).unwrap_or(u64::MAX);
    [
        MeasurementCount {
            name: ScanCount::RowsIn.into(),
            value: CountAmount::from(in_count),
        },
        MeasurementCount {
            name: ScanCount::RowsOut.into(),
            value: CountAmount::from(out_count),
        },
    ]
}

impl<E: ScanFamilyServicePort<Instruments = I>, Demand, Visit, Lend, I: Instruments>
    ScanService<E, Demand, Visit, Lend, I>
{
    /// Keep a single worker graph for the request.
    pub(super) fn new(demand: Demand, visit: Visit, lend: Lend, family: E, instruments: I) -> Self {
        Self {
            demand,
            visit,
            lend,
            family,
            instruments,
        }
    }
}

impl<'s, E, Visit> WorkerStateServicePort for ScanScratchWriter<'s, E, Visit>
where
    E: ScanFamilyServicePort + 's,
    Visit: FileVisitServicePort<E::Stores>,
{
    #[cfg(test)]
    fn opened_languages(&self) -> OpenedLanguages {
        OpenedLanguages(
            self.scratch
                .core
                .as_ref()
                .expect(stringify!(returned worker core))
                .groups
                .keys()
                .map(|key| key.language)
                .collect(),
        )
    }

    fn open_counters(&self) -> OpenCounters {
        self.scratch.open_counters
    }

    fn close(mut self) {
        let close_start = self.scratch.instruments.enter(ScanPoint::Close.into());
        if let Some(mut core) = self.scratch.core.take() {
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
        self.scratch.workers.clear();
        self.scratch.instruments.leave(close_start, &[]);
    }
}

impl<E, Demand, Visit, Lend> ScanWorkersServicePort
    for ScanService<E, Demand, Visit, Lend, E::Instruments>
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
        = ScanScratchWriter<'s, E, Visit>
    where
        Self: 's;

    type Preparation<'a, 'p, W>
        = ScanPrepReader<'a, 'p, Self, W>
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
        let core = FileVisitServicePort::open_core_with_hosts(&self.visit, shared, share, rules);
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
                workers.push(Some(self.family.openers().open(lang_num)));
            } else {
                workers.push(None);
            }
        }
        self.instruments.leave(open_start, &[]);
        Self::Scratch::from(ScanScratch::from_parts(
            Some(core),
            open_counters,
            workers,
            self.instruments.clone(),
        ))
    }
}

impl<E, Demand, Visit, Lend> ScanServicePort for ScanService<E, Demand, Visit, Lend, E::Instruments>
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
        = ScanSessionWriter<'a, 's, Self, O, X>
    where
        Self: 's,
        's: 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<Self::Store, Self::Instruments> + 'a,
        Self::Project: 'a;
}

impl<'a, 's, Owner, O, X>
    From<(
        &'a Owner,
        &'a [Owner::Project],
        &'a O,
        &'a mut X,
        &'a mut Owner::Scratch<'s>,
    )> for ScanSessionWriter<'a, 's, Owner, O, X>
where
    Owner: ScanWorkersServicePort + 's,
{
    fn from(
        (owner, projects, observer, sink, scratch): (
            &'a Owner,
            &'a [Owner::Project],
            &'a O,
            &'a mut X,
            &'a mut Owner::Scratch<'s>,
        ),
    ) -> Self {
        Self::with(owner, projects, observer, sink, scratch)
    }
}

/// Emits initial refusal outcomes into `findings` and returns the corresponding scan counters.
fn collect_initial_refusal_outcomes<A>(
    initial_refusals: &[InitialRefusal],
    findings: &mut FileAnswers<A>,
) -> ScanCounters {
    let mut counters = ScanCounters::default();
    for item in initial_refusals {
        counters.refused = RuleCount::from(u64::from(counters.refused).saturating_add(1_u64));
        findings.rules.push(RuleOutcome {
            binding: item.binding,
            answer: RuleAnswer::Refused(item.refusal.clone()),
        });
    }
    counters
}

/// Selects the per-language reader when `file` is readable and claimed by a prepared worker.
fn claimed_worker_for<'a, W>(
    language: FileLanguage,
    read: FileRead<'_>,
    workers: &'a mut [Option<W>],
) -> Option<&'a mut W> {
    let FileLanguage::Claimed(lang_num) = language else {
        return None;
    };
    if !matches!(read, FileRead::Available { .. }) {
        return None;
    }
    let lang_idx = usize::try_from(u32::from(lang_num)).unwrap_or(usize::MAX);
    workers.get_mut(lang_idx).and_then(Option::as_mut)
}

impl<'s, E, Demand, Visit, Lend, O, X>
    ScanSessionServicePort<<<E::Stores as StoreFactory>::Store as Tables>::Answers>
    for ScanSessionWriter<'_, 's, ScanService<E, Demand, Visit, Lend, E::Instruments>, O, X>
where
    E: ScanFamilyServicePort + 's,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
    X: CrossFileSinkServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
    O: FileProject,
{
    fn scan(
        self,
        file: ScanFile<'_>,
        findings: &mut FileAnswers<<<E::Stores as StoreFactory>::Store as Tables>::Answers>,
    ) -> ScanResult {
        let Self {
            owner,
            projects,
            observer,
            sink: cross_file,
            scratch,
        } = self;
        let scan_start = owner.instruments.enter(ScanPoint::Scan.into());
        let rules_in = Count::from(file.rules.rules.len());
        let before_findings = findings.rules.len();

        let ScanScratch {
            core: core_slot,
            common_demands,
            open_counters,
            workers,
            ..
        } = &mut scratch.scratch;
        let Some(core_ref) = core_slot.as_ref() else {
            owner.instruments.leave(scan_start, &[]);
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
            for item in &demand.initial_refusals {
                owner
                    .instruments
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
            }
            let counters = collect_initial_refusal_outcomes(&demand.initial_refusals, findings);
            let added = Count::from(findings.rules.len().saturating_sub(before_findings));
            owner
                .instruments
                .leave(scan_start, &scan_window_counts(rules_in, added));
            return ScanResult {
                counters,
                status: Ok(()),
            };
        }
        if let Some(core) = core_slot.as_mut() {
            LanguageGroupsServicePort::ensure_language_groups_opened(
                &mut Visit::LanguageOpener::from((&owner.visit, core)),
                file.language,
            );
        }
        let mut pass = ScanScratch::from_parts(
            core_slot.take(),
            *open_counters,
            Vec::<Option<()>>::new(),
            FileLendServicePort::instruments(&owner.lend).clone(),
        );
        let claimed_worker = claimed_worker_for(file.language, file.read, workers);
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| match claimed_worker {
            Some(worker) => Lend::Visit::from((
                &owner.lend,
                &mut pass,
                &mut *cross_file,
                worker,
                projects,
                observer,
            ))
            .visit_with_reader(&file, demand, findings),
            None => {
                Lend::Session::from((&owner.lend, &mut pass, &mut *cross_file, projects, observer))
                    .evaluate_no_lend(&file, demand, findings)
            }
        }));
        *core_slot = pass.core.take();
        let result = match outcome {
            Ok(done) => done,
            Err(payload) => panic::resume_unwind(payload),
        };
        let added = Count::from(findings.rules.len().saturating_sub(before_findings));
        owner
            .instruments
            .leave(scan_start, &scan_window_counts(rules_in, added));
        result
    }
}

/// Maps wire enum variants onto static instrumentation literal tokens.
macro_rules! wire_name_map {
    ($enum_ty:ty => $target_ty:ty : $ctor:ident { $( $variant:ident => $wire:ident ),* $(,)? }) => {
        impl From<$enum_ty> for $target_ty {
            fn from(value: $enum_ty) -> Self {
                match value {
                    $(
                        <$enum_ty>::$variant => const { instrumentation::$ctor($wire) },
                    )*
                }
            }
        }
    };
}

impl AddAssign<RunCounts> for ScanCounters {
    fn add_assign(&mut self, rhs: RunCounts) {
        self.step_runs =
            StepCount::from(u64::from(self.step_runs).saturating_add(u64::from(rhs.step_runs)));
        self.nodes_made =
            StepCount::from(u64::from(self.nodes_made).saturating_add(u64::from(rhs.nodes_made)));
    }
}

wire_name_map!(ScanPoint => PointName : point_literal {
    Open => POINT_EXECUTE_OPEN,
    OpenHostTables => POINT_EXECUTE_OPEN_HOST_TABLES,
    OpenSeeded => POINT_EXECUTE_OPEN_SEEDED,
    OpenTree => POINT_EXECUTE_OPEN_TREE,
    ShareCatalog => POINT_EXECUTE_SHARE_CATALOG,
    ShareUpfront => POINT_EXECUTE_SHARE_UPFRONT,
    ShareCrossings => POINT_EXECUTE_SHARE_CROSSINGS,
    ScanGroupEntries => POINT_EXECUTE_SCAN_GROUP_ENTRIES,
    ScanResetFacts => POINT_EXECUTE_SCAN_RESET_FACTS,
    RuleFrontier => POINT_EXECUTE_RULE_FRONTIER,
    FactFill => POINT_EXECUTE_FACTS_FILL,
    Share => POINT_EXECUTE_SHARE,
    Scan => POINT_EXECUTE_SCAN,
    ScanBind => POINT_EXECUTE_SCAN_BIND,
    ScanDemand => POINT_EXECUTE_SCAN_DEMAND,
    ScanReadParse => POINT_EXECUTE_SCAN_READ_PARSE,
    ScanContents => POINT_EXECUTE_SCAN_CONTENTS,
    ScanFill => POINT_EXECUTE_SCAN_FILL,
    ScanChecks => POINT_EXECUTE_SCAN_CHECKS,
    ScanPublish => POINT_EXECUTE_SCAN_PUBLISH,
    ScanNamed => POINT_EXECUTE_SCAN_NAMED,
    ScanEvaluation => POINT_EXECUTE_SCAN_EVALUATION,
    ScanProjectTables => POINT_EXECUTE_SCAN_PROJECT_TABLES,
    ScanClear => POINT_EXECUTE_SCAN_CLEAR,
    ScanNextFile => POINT_EXECUTE_SCAN_NEXT_FILE,
    RuleBinding => POINT_EXECUTE_RULE_BINDING,
    RuleFrame => POINT_EXECUTE_RULE_FRAME,
    RuleCoverage => POINT_EXECUTE_RULE_COVERAGE,
    RuleEvaluate => POINT_EXECUTE_RULE_EVALUATE,
    RuleCarry => POINT_EXECUTE_RULE_CARRY,
    CarryGather => POINT_EXECUTE_CARRY_GATHER,
    RuleLocate => POINT_EXECUTE_RULE_LOCATE,
    Close => POINT_EXECUTE_CLOSE,
});

wire_name_map!(ScanCount => CountName : count_literal {
    RuleOrdinal => COUNT_RULE_ORDINAL,
    RowsIn => COUNT_ROWS_IN,
    RowsOut => COUNT_ROWS_OUT,
});

wire_name_map!(ScanOutcome => OutcomeName : outcome_literal {
    Skipped => WIRE_OUTCOME_SKIPPED,
    Certified => WIRE_OUTCOME_CERTIFIED,
    Productive => WIRE_OUTCOME_PRODUCTIVE,
    Empty => WIRE_OUTCOME_EMPTY,
    Computed => WIRE_OUTCOME_COMPUTED,
    Reused => WIRE_OUTCOME_REUSED,
    NoTable => WIRE_OUTCOME_NO_TABLE,
    Complete => WIRE_OUTCOME_COMPLETE,
    Partial => WIRE_OUTCOME_PARTIAL,
    Refused => WIRE_OUTCOME_REFUSED,
});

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

impl<'a, 'p, Owner, SW> From<(&'a Owner, &'p [Owner::Host], &'p [SW], &'p SW)>
    for ScanPrepReader<'a, 'p, Owner, SW>
where
    Owner: ScanWorkersServicePort,
{
    fn from(
        (owner, hosted, source_words, unclaimed_words): (
            &'a Owner,
            &'p [Owner::Host],
            &'p [SW],
            &'p SW,
        ),
    ) -> Self {
        Self::with(owner, hosted, source_words, unclaimed_words)
    }
}

impl<'p, E, Demand, Visit, Lend, SW> ScanPreparationServicePort<'p>
    for ScanPrepReader<'_, 'p, ScanService<E, Demand, Visit, Lend, E::Instruments>, SW>
where
    E: ScanFamilyServicePort,
    E::Host: 'p,
    SW: SourceWordsServicePort + 'p,
    Demand: DemandServicePort,
    Visit: FileVisitServicePort<E::Stores, Locate = E::Locate>,
    Lend: FileLendServicePort<<E::Stores as StoreFactory>::Store, E::Instruments>,
{
    type Shared = SharedScan<'p, <<E::Stores as StoreFactory>::Store as PackTables>::Packed>;
    fn share(self, inputs: ScanInputs<'p>) -> Self::Shared {
        FilePreparationServicePort::share_with_hosts(
            Visit::Preparation::from((
                &self.owner.visit,
                self.hosted,
                self.source_words,
                self.unclaimed_words,
            )),
            inputs,
        )
    }
}
