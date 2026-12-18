// ignore: idiomatic.arch/file-length - Cohesive screening facade and view-conversion layer combining ScreenService preparation/session/cleanup ports with ScreenPlan, ScreenDemand, LocatedNodesIter, NodeSetIter, and RootColumnsIter.
//! Owner-side screen preparation and two-pass per-file screening service.
use super::concepts::{
    clause_binding::interface::ClauseBindingServicePort,
    clauses::{
        interface::{ClausesServicePort, ClausesSessionServicePort as _},
        types::{ClauseBinding, ClauseTable},
    },
    compile::{
        interface::CompileServicePort,
        types::{CompileTarget, FactAvailability, ScopeTag, TargetOffer, WitnessProgram},
    },
    cost::interface::CostServicePort,
    exact::{
        interface::{BindingRequirementsServicePort as _, ExactServicePort},
        types::{LocationColumn, Proof},
    },
    roots::{interface::RootsServicePort, types::AdmittedBinding},
    witness_run::{
        constants::{
            BITS_PER_WORD, SOFT_CAP_ACTIVE_BINDINGS, SOFT_CAP_CLAUSE_SCRATCH,
            SOFT_CAP_DISTINCT_SEEN_WORDS, SOFT_CAP_DISTINCT_UNIQUE, SOFT_CAP_FACT_COLUMNS,
            SOFT_CAP_LITERAL_HEADS, SOFT_CAP_LITERAL_PREVIOUS, SOFT_CAP_VERDICT_MAPS,
        },
        interface::{WitnessRunServicePort, WitnessRunSessionServicePort as _},
        types::{BitWord, TaggedSlot},
    },
    word_patterns::types::PatternText,
};
use super::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_ABSENT, OUTCOME_DEFERRED_EMPTY, OUTCOME_EXACT_CANDIDATE,
    OUTCOME_RUN, OUTCOME_SKIP, POINT_CHECKS_EXACT, POINT_CHECKS_FACT_WORDS,
    POINT_CHECKS_ROW_GUARDS, POINT_CHECKS_WITNESS, POINT_CONTENTS_POPULATE, POINT_PREPARE_ARRANGE,
    POINT_PREPARE_BIND_ATOMS, POINT_PREPARE_BIND_CLAUSES, POINT_PREPARE_COMPACT,
    POINT_PREPARE_LIVE, POINT_PREPARE_PATTERN, POINT_PREPARE_PROOF, POINT_PREPARE_ROOTS,
    POINT_PREPARE_ROWS_AND_SKIPS, POINT_PREPARE_SCREENS, POINT_SCREEN_CHECKS,
    POINT_SCREEN_CONTENTS,
};
use super::interface::{
    ScreenCleanupServicePort, ScreenFileServicePort, ScreenPreparationServicePort,
    ScreenServicePort, ScreenSessionServicePort,
};
use super::types::{
    Availability, LocatedNodes, LocatedNodesIter, NodeSet, NodeSetIter, NonAsciiBareWord,
    Occupancy, RootColumnsIter, ScreenCleanupState, ScreenCount, ScreenDemand, ScreenOutcome,
    ScreenPlan, ScreenPoint, ScreenPolicies, ScreenPrepState, ScreenRequirements, ScreenResults,
    ScreenScratch, ScreenSessionState, ScreenTarget, ScreenText, Screens, Verdict,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::ops::Index;
use instrumentation::{
    CountAmount, CountName, Instruments, MeasurementCount, OutcomeName, PointName,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::{
    BoundBindingsView, BoundGateReadsView, BoundPrograms, BoundReadsView, TreeNeed,
};
use ryo_programs::load::types::Programs;
use ryo_symbols::{intern::types::Dictionary, lookup::types::TextCount};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};
use std::array;
use std::collections::{BTreeSet, hash_map::RandomState};
use std::hash::BuildHasher as _;
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

/// Constructed [`ScreenServicePort`] service or bound preparation/session/cleanup session.
pub(super) struct ScreenService<P, State = ()> {
    /// Retained collaborators and scope counter (borrowed `&ScreenPolicies` on active sessions, `()` on cleanup).
    policies: P,
    /// Idle `()` on root service, or active preparation/session/cleanup borrows.
    state: State,
}

impl<P, State> Debug for ScreenService<P, State> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScreenService))
            .finish_non_exhaustive()
    }
}

impl<P> AsRef<P> for ScreenService<P> {
    fn as_ref(&self) -> &P {
        &self.policies
    }
}

impl<P, D, C, W, Compiler, Certificates, I>
    ScreenService<ScreenPolicies<P, D, C, W, Compiler, Certificates, I>>
where
    P: CostServicePort,
    D: ClauseBindingServicePort,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
{
    /// Constructs the screen service from its injected collaborator bundle.
    #[must_use = "Constructing ScreenService has no effect unless its operations are called."]
    pub(super) fn new(
        price: P,
        binder: D,
        clauses: C,
        witness_run: W,
        compiler: Compiler,
        certificates: Certificates,
        instruments: I,
    ) -> Self {
        let salt_hash = RandomState::new().hash_one(0_u64);
        let high_prefix = (salt_hash & u64::from(u32::MAX - 1_u32)) << 32_u32;
        let initial_scope = high_prefix | 1_u64;
        Self {
            policies: ScreenPolicies {
                price,
                binder,
                clauses,
                witness_run,
                compiler,
                certificates,
                instruments,
                next_scope: AtomicU64::new(initial_scope),
            },
            state: (),
        }
    }
}

impl<'a, S, P, W> From<(&'a S, &'a W)> for ScreenService<&'a P, ScreenPrepState<'a, W>>
where
    S: AsRef<P>,
{
    fn from((owner, classifier): (&'a S, &'a W)) -> Self {
        Self {
            policies: owner.as_ref(),
            state: ScreenPrepState { classifier },
        }
    }
}

impl<'a, S, P, F> From<(&'a S, &'a F, &'a mut ScreenScratch)>
    for ScreenService<&'a P, ScreenSessionState<'a, F>>
where
    S: AsRef<P>,
{
    fn from((owner, file, buffers): (&'a S, &'a F, &'a mut ScreenScratch)) -> Self {
        Self {
            policies: owner.as_ref(),
            state: ScreenSessionState { file, buffers },
        }
    }
}

impl<'a, O> From<(&'a O, &'a mut ScreenScratch)> for ScreenService<(), ScreenCleanupState<'a>> {
    fn from((_owner, buffers): (&'a O, &'a mut ScreenScratch)) -> Self {
        Self {
            policies: (),
            state: ScreenCleanupState { buffers },
        }
    }
}

/// Builds a single `rows_in` count array for instrumentation.
fn in_count(input: Count) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: ScreenCount::RowsIn.into(),
        value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
    }]
}

/// Builds a single `rows_out` count array for instrumentation.
fn out_count(output: Count) -> [MeasurementCount; 1] {
    [MeasurementCount {
        name: ScreenCount::RowsOut.into(),
        value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
    }]
}

/// Builds a two-element `rows_in` / `rows_out` count array for instrumentation.
fn io_counts(input: Count, output: Count) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: ScreenCount::RowsIn.into(),
            value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
        },
        MeasurementCount {
            name: ScreenCount::RowsOut.into(),
            value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
        },
    ]
}

/// Collects per-binding tree needs combining `gate_tree`, clause needs, and exact-certificate word demand.
fn collect_binding_tree_needs(
    program: &WitnessProgram,
    bound: &BoundPrograms,
    witness_bindings: &[AdmittedBinding],
    extra_tree_needs: &FxHashMap<BindingNumber, Vec<TreeNeed>>,
) -> FxHashMap<BindingNumber, Box<[TreeNeed]>> {
    let mut tree_needs: FxHashMap<BindingNumber, Box<[TreeNeed]>> =
        FxHashMap::with_capacity_and_hasher(witness_bindings.len(), FxBuildHasher);
    for item in witness_bindings {
        let Ok(gate) = BoundGateReadsView::from((bound, item.binding)).0 else {
            continue;
        };
        let mut need_fields = false;
        let mut need_render = false;
        let mut need_words = false;
        let mut record = |need: TreeNeed| match need {
            TreeNeed::Fields => need_fields = true,
            TreeNeed::Render => need_render = true,
            TreeNeed::Words => need_words = true,
        };
        for &need in gate.gate_tree {
            record(need);
        }
        if let Some(extra) = extra_tree_needs.get(&item.binding) {
            for &need in extra {
                record(need);
            }
        }
        if !need_words
            && program.by_binding.get(&item.binding).is_some_and(|plan| {
                plan.roots.iter().any(|root_idx| {
                    program
                        .exact
                        .binary_search_by_key(root_idx, |cert| cert.root)
                        .is_ok()
                })
            })
        {
            need_words = true;
        }
        let count = usize::from(need_fields) + usize::from(need_render) + usize::from(need_words);
        let mut merged = Vec::with_capacity(count);
        if need_fields {
            merged.push(TreeNeed::Fields);
        }
        if need_render {
            merged.push(TreeNeed::Render);
        }
        if need_words {
            merged.push(TreeNeed::Words);
        }
        let _old = tree_needs.insert(item.binding, merged.into_boxed_slice());
    }
    tree_needs
}

impl<P, D, C, W, Compiler, Certificates, I> ScreenServicePort
    for ScreenService<ScreenPolicies<P, D, C, W, Compiler, Certificates, I>>
where
    P: CostServicePort,
    D: ClauseBindingServicePort,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
{
    type Recorder = I;
    fn instruments(&self) -> &I {
        &self.policies.instruments
    }
    type Preparation<'a, Cl>
        = ScreenService<
        &'a ScreenPolicies<P, D, C, W, Compiler, Certificates, I>,
        ScreenPrepState<'a, Cl>,
    >
    where
        Self: 'a,
        Cl: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = ScreenService<
        &'a ScreenPolicies<P, D, C, W, Compiler, Certificates, I>,
        ScreenSessionState<'a, F>,
    >
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a>
        = ScreenService<(), ScreenCleanupState<'a>>
    where
        Self: 'a;
}

impl<P, D, C, W, Compiler, Certificates, I, Cl> ScreenPreparationServicePort
    for ScreenService<
        &'_ ScreenPolicies<P, D, C, W, Compiler, Certificates, I>,
        ScreenPrepState<'_, Cl>,
    >
where
    P: CostServicePort,
    D: ClauseBindingServicePort,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
    Cl: SourceWordsServicePort,
{
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut Dictionary,
    ) -> Screens {
        let start = self
            .policies
            .instruments
            .enter(ScreenPoint::PrepareScreens.into());
        if admitted.is_empty() {
            let counts = io_counts(Count::from(0_usize), Count::from(0_usize));
            self.policies.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let live_start = self
            .policies
            .instruments
            .enter(ScreenPoint::PrepareLive.into());
        let mut distinct_rules = BTreeSet::new();
        let mut witness_bindings = Vec::new();
        let mut clause_bindings = Vec::new();
        for &rule in admitted {
            if !distinct_rules.insert(rule) {
                continue;
            }
            for &binding in BoundBindingsView::from((bound, rule)).0 {
                if BoundReadsView::from((bound, binding)).0.is_ok() {
                    witness_bindings.push(AdmittedBinding { rule, binding });
                    clause_bindings.push(ClauseBinding { rule, binding });
                }
            }
        }
        let compile_target = build_compile_target(target);
        let live_counts = in_count(Count::from(witness_bindings.len()));
        self.policies.instruments.leave(live_start, &live_counts);
        if witness_bindings.is_empty() {
            let counts = io_counts(Count::from(admitted.len()), Count::from(0_usize));
            self.policies.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let raw_scope = self.policies.next_scope.fetch_add(1_u64, Ordering::Relaxed);
        let scope_tag = ScopeTag(raw_scope);
        let mut program = self.policies.compiler.compile_witness_roots(
            programs,
            bound,
            &witness_bindings,
            &compile_target,
            scope_tag,
        );
        self.policies.certificates.finalize(&mut program.exact);

        self.policies.price.arrange(&mut program);

        let derived =
            Compiler::Requirements::from((&self.policies.compiler, self.state.classifier))
                .derive_binding_requirements(
                    programs,
                    requirements,
                    bound,
                    &clause_bindings,
                    target,
                );

        let prepared_clauses = self
            .policies
            .binder
            .bind_clause_atoms(&derived, bound, target, words, &program);

        let rows_start = self
            .policies
            .instruments
            .enter(ScreenPoint::PrepareRowsAndSkips.into());
        let asked_first =
            self.policies
                .compiler
                .collect_asked_first(&program, bound, &witness_bindings);
        let tree_needs = collect_binding_tree_needs(
            &program,
            bound,
            &witness_bindings,
            &prepared_clauses.extra_tree_needs,
        );
        let word_intern_bindings = self
            .policies
            .certificates
            .collect_word_intern_bindings(&program, &witness_bindings);
        let rows_counts = out_count(Count::from(program.roots.len()));
        self.policies.instruments.leave(rows_start, &rows_counts);

        let counts = io_counts(
            Count::from(admitted.len()),
            Count::from(witness_bindings.len()),
        );
        self.policies.instruments.leave(start, &counts);
        Screens {
            program,
            clauses: prepared_clauses.table,
            asked_first,
            tree_needs,
            word_intern_bindings,
            requirement_programs: prepared_clauses.insertions,
        }
    }
}

impl<P, D, C, W, Compiler, Certificates, I, F: ScreenFileServicePort> ScreenSessionServicePort
    for ScreenService<
        &'_ ScreenPolicies<P, D, C, W, Compiler, Certificates, I>,
        ScreenSessionState<'_, F>,
    >
where
    P: CostServicePort,
    D: ClauseBindingServicePort,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    Compiler: CompileServicePort<Analysis: ExactServicePort>,
    Certificates: RootsServicePort,
    I: Instruments,
{
    fn contents(
        &mut self,
        screens: &Screens,
        bindings: &[BindingNumber],
        verdicts: &mut [Verdict],
    ) {
        C::Session::from((
            &self.policies.clauses,
            self.state.file,
            &mut *self.state.buffers,
        ))
        .contents(screens, bindings, verdicts);
    }

    fn checks(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]) {
        W::Session::from((
            &self.policies.witness_run,
            self.state.file,
            &mut *self.state.buffers,
        ))
        .checks(screens, bindings, verdicts);
    }
}

/// Converts a public [`ScreenTarget`] into the compiler's internal [`CompileTarget`].
fn build_compile_target(target: ScreenTarget<'_>) -> CompileTarget {
    match target {
        ScreenTarget::Unclaimed => CompileTarget {
            offers: FxHashMap::default(),
            kinds: FxHashMap::default(),
            fields: FxHashMap::default(),
        },
        ScreenTarget::Claimed(lang) => {
            let mut offers = FxHashMap::default();
            for entry in lang.relations {
                let available = match entry.offered.available {
                    Availability::Available => FactAvailability::Available,
                    Availability::Unavailable => FactAvailability::Unavailable,
                };
                let _old = offers.insert(
                    entry.relation,
                    TargetOffer {
                        available,
                        expands: entry.offered.expands,
                        absent: entry.offered.absent,
                    },
                );
            }
            let mut kinds = FxHashMap::default();
            for (idx, &name) in lang.kinds.iter().enumerate() {
                if let Ok(code) = u16::try_from(idx) {
                    let spelling: &str = name.into();
                    let _old = kinds.insert(PatternText(Box::from(spelling)), KindBits::from(code));
                }
            }
            let mut fields = FxHashMap::default();
            for (idx, &name) in lang.fields.iter().enumerate() {
                if let Ok(code) = u16::try_from(idx) {
                    let spelling: &str = name.into();
                    if !spelling.is_empty() {
                        let _old =
                            fields.insert(PatternText(Box::from(spelling)), FieldCode::from(code));
                    }
                }
            }
            CompileTarget {
                offers,
                kinds,
                fields,
            }
        }
    }
}

impl<'a> NodeSet<'a> {
    /// Constructs a `NodeSet` over a borrowed bitset word slice.
    #[must_use = "Return NodeSet inside LocatedNodes to expose proved positions."]
    pub(crate) fn from_words(words: &'a [BitWord]) -> Self {
        Self { words }
    }
}

impl ScreenRequirements {
    /// Creates the per-program requirement cache belonging to one loaded [`Programs`] instance.
    #[must_use = "Retain ScreenRequirements alongside Programs across calls to share derived clauses."]
    pub fn for_programs(_programs: &Programs) -> Self {
        Self {
            buckets: Box::new(array::from_fn(|_| OnceLock::new())),
        }
    }
}

impl Screens {
    /// Constructs the zero-binding result directly when no bindings are admitted.
    #[must_use = "Return Screens::empty() when no bindings are admitted."]
    pub(crate) fn empty() -> Self {
        Self {
            program: WitnessProgram::empty(),
            clauses: ClauseTable::default(),
            asked_first: Box::new([]),
            tree_needs: FxHashMap::default(),
            word_intern_bindings: FxHashSet::default(),
            requirement_programs: Count::from(0_usize),
        }
    }
}

impl ScreenCleanupServicePort for ScreenService<(), ScreenCleanupState<'_>> {
    fn clear_ephemeral_words(&mut self, base_count: TextCount) {
        let limit = u64::from(base_count);
        for slot in &mut self.state.buffers.eval.tag_cache.slots {
            if u64::from(u32::from(slot.subject)) >= limit {
                *slot = TaggedSlot::default();
            }
        }
    }

    fn end_file_and_shrink(&mut self) {
        let buffers = &mut *self.state.buffers;
        let clauses = &mut buffers.clauses;
        clauses.present_fields.clear();
        clauses.present_fields.shrink_to(SOFT_CAP_CLAUSE_SCRATCH);
        clauses.deferred_excluded.clear();
        clauses.deferred_excluded.shrink_to(SOFT_CAP_CLAUSE_SCRATCH);
        let eval = &mut buffers.eval;
        eval.fact_index.columns.clear();
        eval.fact_index.columns.shrink_to(SOFT_CAP_FACT_COLUMNS);
        let words = &mut eval.fact_words;
        words.columns.clear();
        words.columns.shrink_to(SOFT_CAP_FACT_COLUMNS);
        words.unique_scratch.clear();
        words.unique_scratch.shrink_to(SOFT_CAP_DISTINCT_UNIQUE);
        // Truncate before shrinking. The bitset length can exceed the retention cap.
        if words.seen.capacity() > SOFT_CAP_DISTINCT_SEEN_WORDS {
            words.seen.clear();
            words.seen.shrink_to(SOFT_CAP_DISTINCT_SEEN_WORDS);
        }
        let literals = &mut eval.literal_positions;
        literals.heads.clear();
        literals.heads.shrink_to(SOFT_CAP_LITERAL_HEADS);
        literals.previous.clear();
        literals.previous.shrink_to(SOFT_CAP_LITERAL_PREVIOUS);
        literals.scanned_delta = Count::from(0_usize);
        let distinct = &mut eval.distinct_words;
        distinct.unique.clear();
        distinct.unique.shrink_to(SOFT_CAP_DISTINCT_UNIQUE);
        distinct.seen.clear();
        distinct.seen.shrink_to(SOFT_CAP_DISTINCT_SEEN_WORDS);
        distinct.cursor = Count::from(0_usize);
        eval.domain_answers.clear();
        eval.active_bindings.clear();
        eval.active_bindings.shrink_to(SOFT_CAP_ACTIVE_BINDINGS);
        buffers.absent.clear();
        buffers.absent.shrink_to(SOFT_CAP_VERDICT_MAPS);
        buffers.exact.clear();
        buffers.exact.shrink_to(SOFT_CAP_VERDICT_MAPS);
        buffers.symbol_word_cache.clear();
        buffers
            .symbol_word_cache
            .shrink_to(SOFT_CAP_LITERAL_PREVIOUS);
        buffers.non_ascii_bare_word = NonAsciiBareWord::Absent;
    }
}

impl From<ScreenPoint> for PointName {
    fn from(value: ScreenPoint) -> Self {
        match value {
            ScreenPoint::PrepareScreens => {
                const { instrumentation::point_literal(POINT_PREPARE_SCREENS) }
            }
            ScreenPoint::PrepareLive => {
                const { instrumentation::point_literal(POINT_PREPARE_LIVE) }
            }
            ScreenPoint::PrepareProof => {
                const { instrumentation::point_literal(POINT_PREPARE_PROOF) }
            }
            ScreenPoint::PrepareRowsAndSkips => {
                const { instrumentation::point_literal(POINT_PREPARE_ROWS_AND_SKIPS) }
            }
            ScreenPoint::PrepareRoots => {
                const { instrumentation::point_literal(POINT_PREPARE_ROOTS) }
            }
            ScreenPoint::PrepareCompact => {
                const { instrumentation::point_literal(POINT_PREPARE_COMPACT) }
            }
            ScreenPoint::PreparePattern => {
                const { instrumentation::point_literal(POINT_PREPARE_PATTERN) }
            }
            ScreenPoint::PrepareArrange => {
                const { instrumentation::point_literal(POINT_PREPARE_ARRANGE) }
            }
            ScreenPoint::PrepareBindClauses => {
                const { instrumentation::point_literal(POINT_PREPARE_BIND_CLAUSES) }
            }
            ScreenPoint::PrepareBindAtoms => {
                const { instrumentation::point_literal(POINT_PREPARE_BIND_ATOMS) }
            }
            ScreenPoint::ScreenContents => {
                const { instrumentation::point_literal(POINT_SCREEN_CONTENTS) }
            }
            ScreenPoint::ContentsPopulate => {
                const { instrumentation::point_literal(POINT_CONTENTS_POPULATE) }
            }
            ScreenPoint::ScreenChecks => {
                const { instrumentation::point_literal(POINT_SCREEN_CHECKS) }
            }
            ScreenPoint::ChecksFactWords => {
                const { instrumentation::point_literal(POINT_CHECKS_FACT_WORDS) }
            }
            ScreenPoint::ChecksRowGuards => {
                const { instrumentation::point_literal(POINT_CHECKS_ROW_GUARDS) }
            }
            ScreenPoint::ChecksWitness => {
                const { instrumentation::point_literal(POINT_CHECKS_WITNESS) }
            }
            ScreenPoint::ChecksExact => {
                const { instrumentation::point_literal(POINT_CHECKS_EXACT) }
            }
        }
    }
}

impl From<ScreenCount> for CountName {
    fn from(value: ScreenCount) -> Self {
        match value {
            ScreenCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            ScreenCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl From<ScreenOutcome> for OutcomeName {
    fn from(value: ScreenOutcome) -> Self {
        match value {
            ScreenOutcome::Run => const { instrumentation::outcome_literal(OUTCOME_RUN) },
            ScreenOutcome::Absent => const { instrumentation::outcome_literal(OUTCOME_ABSENT) },
            ScreenOutcome::Skip => const { instrumentation::outcome_literal(OUTCOME_SKIP) },
            ScreenOutcome::ExactCandidate => {
                const { instrumentation::outcome_literal(OUTCOME_EXACT_CANDIDATE) }
            }
            ScreenOutcome::DeferredEmpty => {
                const { instrumentation::outcome_literal(OUTCOME_DEFERRED_EMPTY) }
            }
        }
    }
}

impl<'a> From<&'a Screens> for ScreenPlan<'a> {
    fn from(screens: &'a Screens) -> Self {
        Self {
            asked_first: &screens.asked_first,
            requirement_programs: screens.requirement_programs,
            certified_roots: Count::from(screens.program.exact.len()),
        }
    }
}
impl<'a> From<(&'a Screens, BindingNumber)> for ScreenDemand<'a> {
    fn from((screens, binding): (&'a Screens, BindingNumber)) -> Self {
        Self {
            tree_needs: screens.tree_needs.get(&binding).map_or(&[], |list| list),
            has_word_clauses: if screens
                .clauses
                .by_binding
                .get(&binding)
                .is_some_and(|plan| !plan.word_clauses.is_empty())
            {
                Presence::Present
            } else {
                Presence::Absent
            },
            needs_word_interning: if screens.word_intern_bindings.contains(&binding) {
                Presence::Present
            } else {
                Presence::Absent
            },
        }
    }
}
impl From<&ScreenScratch> for ScreenResults {
    fn from(state: &ScreenScratch) -> Self {
        Self {
            literal_positions: state.eval.literal_positions.scanned_delta,
            distinct_pairs: state.eval.distinct_pairs,
        }
    }
}
impl Index<BindingNumber> for ScreenScratch {
    type Output = [Presence];
    fn index(&self, index: BindingNumber) -> &Self::Output {
        let binding = index;
        self.absent.get(&binding).map_or(&[], Vec::as_slice)
    }
}
impl<'a> From<(&'a ScreenScratch, &'a Screens, BindingNumber)> for LocatedNodesIter<'a> {
    fn from((state, screens, binding): (&'a ScreenScratch, &'a Screens, BindingNumber)) -> Self {
        let masks = state.exact.get(&binding).map_or(&[][..], Vec::as_slice);
        let roots = screens
            .program
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        Self {
            program: &screens.program,
            roots: roots.iter().zip(masks),
        }
    }
}
impl<'a> Iterator for LocatedNodesIter<'a> {
    type Item = LocatedNodes<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.roots.find_map(|(root, mask)| {
            let Ok(index) = self
                .program
                .exact
                .binary_search_by_key(root, |cert| cert.root)
            else {
                return None;
            };
            let cert = self.program.exact.get(index)?;
            Some(LocatedNodes {
                columns: &cert.columns,
                nodes: NodeSet::from_words(&mask.words),
            })
        })
    }
}
impl<'a> From<LocatedNodes<'a>> for &'a [LocationColumn] {
    fn from(located: LocatedNodes<'a>) -> Self {
        located.columns
    }
}
impl<'a> From<LocatedNodes<'a>> for NodeSet<'a> {
    fn from(located: LocatedNodes<'a>) -> Self {
        located.nodes
    }
}
impl From<&NodeSet<'_>> for Occupancy {
    fn from(nodes: &NodeSet<'_>) -> Self {
        if nodes.words.iter().any(|word| word.0 != 0_u64) {
            Self::Occupied
        } else {
            Self::Empty
        }
    }
}
impl<'a> IntoIterator for NodeSet<'a> {
    type IntoIter = NodeSetIter<'a>;
    type Item = Position;
    fn into_iter(self) -> Self::IntoIter {
        NodeSetIter {
            rest: self.words.iter().enumerate(),
            base: Count::from(0_usize),
            bits: BitWord(0_u64),
        }
    }
}
impl Iterator for NodeSetIter<'_> {
    type Item = Position;
    fn next(&mut self) -> Option<Self::Item> {
        while self.bits.0 == 0_u64 {
            let (idx, word) = self.rest.next()?;
            self.base = Count::from(idx.saturating_mul(BITS_PER_WORD));
            self.bits = *word;
        }
        let tz = usize::try_from(self.bits.0.trailing_zeros()).unwrap_or(0_usize);
        self.bits.0 &= self.bits.0.wrapping_sub(1_u64);
        let pos = u32::try_from(usize::from(self.base).saturating_add(tz)).unwrap_or(u32::MAX);
        Some(Position::from(pos))
    }
}

impl AsRef<[u8]> for ScreenText<'_> {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Direct(bytes) => bytes,
            Self::Lent(loan) => loan,
        }
    }
}

impl<'a> From<(&'a Screens, BindingNumber)> for RootColumnsIter<'a> {
    fn from((screens, binding): (&'a Screens, BindingNumber)) -> Self {
        let program = &screens.program;
        let roots = program
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        Self {
            program,
            roots: roots.iter(),
        }
    }
}
impl<'a> Iterator for RootColumnsIter<'a> {
    type Item = Proof<&'a [LocationColumn]>;
    fn next(&mut self) -> Option<Self::Item> {
        let root = self.roots.next()?;
        Some(
            match self
                .program
                .exact
                .binary_search_by_key(root, |cert| cert.root)
            {
                Ok(index) => self
                    .program
                    .exact
                    .get(index)
                    .map_or(Proof::Unproven, |cert| Proof::Proven(&cert.columns)),
                Err(_) => Proof::Unproven,
            },
        )
    }
}
