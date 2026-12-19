//! Owner-side screen preparation and two-pass per-file screening service.
use super::concepts::{
    clause_binding::interface::ClauseBindingServicePort,
    clauses::{
        interface::{ClausesServicePort, ClausesSessionServicePort as _},
        types::{ClauseBinding, ClauseTable},
    },
    compile::{
        interface::CompileServicePort,
        types::{
            CompileTarget, FactAvailability, RootIndex, ScopeTag, TargetOffer, WitnessProgram,
        },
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
    Availability, CertifiedNodes, CertifiedNodesIter, DeferredExclusion, LocatedNodes,
    LocatedNodesIter, NodeSet, NodeSetIter, NonAsciiBareWord, Occupancy, RootColumnsIter,
    ScreenCount, ScreenDemand, ScreenOutcome, ScreenPlan, ScreenPoint, ScreenRequirements,
    ScreenScratch, ScreenTarget, ScreenText, Screens, Verdict,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::marker::PhantomData;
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
use std::collections::BTreeMap;
use std::collections::{BTreeSet, hash_map::RandomState};
use std::hash::BuildHasher as _;
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

/// Constructed [`ScreenServicePort`] service owning screening collaborators and scope counter.
pub(super) struct ScreenService<P, D, C, W, Compiler, Certificates, I> {
    /// Cost-ordering strategy for witness programs.
    price: P,
    /// Literal clause binder.
    binder: D,
    /// Contents-pass strategy.
    clauses: C,
    /// Checks-pass strategy.
    witness_run: W,
    /// Witness and requirement compiler owning comparison, exact analysis, and relation description.
    compiler: Compiler,
    /// Finalizes and counts the exact root proofs.
    certificates: Certificates,
    /// Measuring adapter.
    instruments: I,
    /// Per-instance salted monotonic scope counter tagging each prepared `Screens` for worker caches.
    next_scope: AtomicU64,
}

impl<P, D, C, W, Compiler, Certificates, I> Debug
    for ScreenService<P, D, C, W, Compiler, Certificates, I>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(ScreenService))
            .finish_non_exhaustive()
    }
}

/// Borrowed screen-preparation reader binding a [`ScreenService`] owner to a language classifier.
pub(super) struct ScreenPrepReader<'a, P, Cl> {
    /// Borrowed owner service.
    owner: &'a P,
    /// Target language identifier classifier.
    classifier: &'a Cl,
}

impl<'a, P, Cl> ScreenPrepReader<'a, P, Cl> {
    /// Binds a screen owner and language classifier for shared preparation.
    pub(super) fn with(owner: &'a P, classifier: &'a Cl) -> Self {
        Self { owner, classifier }
    }
}

/// Borrowed per-file screening writer binding a [`ScreenService`] owner, file, and worker scratch.
pub(super) struct ScreenSessionWriter<'a, P, F> {
    /// Borrowed owner service.
    owner: &'a P,
    /// Current file being screened.
    file: &'a F,
    /// Exclusive worker buffers.
    buffers: &'a mut ScreenScratch,
}

impl<'a, P, F> ScreenSessionWriter<'a, P, F> {
    /// Binds a screen owner, borrowed file, and mutable worker scratch buffers.
    pub(super) fn with(owner: &'a P, file: &'a F, buffers: &'a mut ScreenScratch) -> Self {
        Self {
            owner,
            file,
            buffers,
        }
    }
}

/// File-end cleanup writer binding exclusive worker scratch buffers.
pub(super) struct ScreenCleanupWriter<'a, Owner> {
    /// Owning screen service marker.
    _owner: PhantomData<&'a Owner>,
    /// Exclusive worker buffers.
    buffers: &'a mut ScreenScratch,
}

impl<'a, Owner> ScreenCleanupWriter<'a, Owner> {
    /// Binds exclusive worker scratch buffers for file-end cleanup.
    pub(super) fn with(buffers: &'a mut ScreenScratch) -> Self {
        Self {
            _owner: PhantomData,
            buffers,
        }
    }
}

impl<'a, Owner> From<(&'a Owner, &'a mut ScreenScratch)> for ScreenCleanupWriter<'a, Owner> {
    fn from((_owner, buffers): (&'a Owner, &'a mut ScreenScratch)) -> Self {
        Self::with(buffers)
    }
}

impl<P, D, C, W, Compiler, Certificates, I> ScreenService<P, D, C, W, Compiler, Certificates, I>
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
            price,
            binder,
            clauses,
            witness_run,
            compiler,
            certificates,
            instruments,
            next_scope: AtomicU64::new(initial_scope),
        }
    }
}

impl<'a, P, Cl> From<(&'a P, &'a Cl)> for ScreenPrepReader<'a, P, Cl> {
    fn from((owner, classifier): (&'a P, &'a Cl)) -> Self {
        Self::with(owner, classifier)
    }
}

impl<'a, P, F> From<(&'a P, &'a F, &'a mut ScreenScratch)> for ScreenSessionWriter<'a, P, F> {
    fn from((owner, file, buffers): (&'a P, &'a F, &'a mut ScreenScratch)) -> Self {
        Self::with(owner, file, buffers)
    }
}

/// Builds one measurement count entry for `name` and `value`.
fn count_entry(name: ScreenCount, value: Count) -> MeasurementCount {
    MeasurementCount {
        name: name.into(),
        value: CountAmount::from(u64::try_from(usize::from(value)).unwrap_or(u64::MAX)),
    }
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
        let mut flags = [false; 3];
        for &need in gate
            .gate_tree
            .iter()
            .chain(extra_tree_needs.get(&item.binding).into_iter().flatten())
        {
            match need {
                TreeNeed::Fields => flags[0] = true,
                TreeNeed::Render => flags[1] = true,
                TreeNeed::Words => flags[2] = true,
            }
        }
        if !flags[2]
            && program.by_binding.get(&item.binding).is_some_and(|plan| {
                plan.roots.iter().any(|root| {
                    program
                        .exact
                        .binary_search_by_key(root, |cert| cert.root)
                        .is_ok()
                })
            })
        {
            flags[2] = true;
        }
        let merged: Box<[TreeNeed]> = [TreeNeed::Fields, TreeNeed::Render, TreeNeed::Words]
            .into_iter()
            .zip(flags)
            .filter_map(|(need, active)| active.then_some(need))
            .collect();
        let _old = tree_needs.insert(item.binding, merged);
    }
    tree_needs
}

impl<P, D, C, W, Compiler, Certificates, I> ScreenServicePort
    for ScreenService<P, D, C, W, Compiler, Certificates, I>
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
        &self.instruments
    }
    type Preparation<'a, Cl>
        = ScreenPrepReader<'a, Self, Cl>
    where
        Self: 'a,
        Cl: SourceWordsServicePort + 'a;
    type Session<'a, F>
        = ScreenSessionWriter<'a, Self, F>
    where
        Self: 'a,
        F: ScreenFileServicePort + 'a;
    type Cleanup<'a>
        = ScreenCleanupWriter<'a, Self>
    where
        Self: 'a;
}

impl<P, D, C, W, Compiler, Certificates, I, Cl> ScreenPreparationServicePort
    for ScreenPrepReader<'_, ScreenService<P, D, C, W, Compiler, Certificates, I>, Cl>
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
        let owner = self.owner;
        let start = owner.instruments.enter(ScreenPoint::PrepareScreens.into());
        if admitted.is_empty() {
            let counts = [
                count_entry(ScreenCount::RowsIn, Count::from(0_usize)),
                count_entry(ScreenCount::RowsOut, Count::from(0_usize)),
            ];
            owner.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let live_start = owner.instruments.enter(ScreenPoint::PrepareLive.into());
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
        let live_counts = [count_entry(
            ScreenCount::RowsIn,
            Count::from(witness_bindings.len()),
        )];
        owner.instruments.leave(live_start, &live_counts);
        if witness_bindings.is_empty() {
            let counts = [
                count_entry(ScreenCount::RowsIn, Count::from(admitted.len())),
                count_entry(ScreenCount::RowsOut, Count::from(0_usize)),
            ];
            owner.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let raw_scope = owner.next_scope.fetch_add(1_u64, Ordering::Relaxed);
        let scope_tag = ScopeTag(raw_scope);
        let mut program = owner.compiler.compile_witness_roots(
            programs,
            bound,
            &witness_bindings,
            &compile_target,
            scope_tag,
        );
        owner.certificates.finalize(&mut program.exact);

        owner.price.arrange(&mut program);

        let derived = Compiler::Requirements::from((&owner.compiler, self.classifier))
            .derive_binding_requirements(programs, requirements, bound, &clause_bindings, target);

        let prepared_clauses = owner
            .binder
            .bind_clause_atoms(&derived, bound, target, words, &program);

        let rows_start = owner
            .instruments
            .enter(ScreenPoint::PrepareRowsAndSkips.into());
        let asked_first = owner
            .compiler
            .collect_asked_first(&program, bound, &witness_bindings);
        let tree_needs = collect_binding_tree_needs(
            &program,
            bound,
            &witness_bindings,
            &prepared_clauses.extra_tree_needs,
        );
        let word_intern_bindings = owner
            .certificates
            .collect_word_intern_bindings(&program, &witness_bindings);
        let rows_counts = [count_entry(
            ScreenCount::RowsOut,
            Count::from(program.roots.len()),
        )];
        owner.instruments.leave(rows_start, &rows_counts);

        let counts = [
            count_entry(ScreenCount::RowsIn, Count::from(admitted.len())),
            count_entry(ScreenCount::RowsOut, Count::from(witness_bindings.len())),
        ];
        owner.instruments.leave(start, &counts);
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
    for ScreenSessionWriter<'_, ScreenService<P, D, C, W, Compiler, Certificates, I>, F>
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
        C::Session::from((&self.owner.clauses, self.file, &mut *self.buffers))
            .contents(screens, bindings, verdicts);
    }

    fn checks(&mut self, screens: &Screens, bindings: &[BindingNumber], verdicts: &mut [Verdict]) {
        W::Session::from((&self.owner.witness_run, self.file, &mut *self.buffers))
            .checks(screens, bindings, verdicts);
    }
}

/// Converts a public [`ScreenTarget`] into the compiler's internal [`CompileTarget`].
fn build_compile_target(target: ScreenTarget<'_>) -> CompileTarget {
    let ScreenTarget::Claimed(lang) = target else {
        return CompileTarget {
            offers: FxHashMap::default(),
            kinds: BTreeMap::new(),
            fields: BTreeMap::new(),
        };
    };
    let offers = lang
        .relations
        .iter()
        .map(|entry| {
            let available = match entry.offered.available {
                Availability::Available => FactAvailability::Available,
                Availability::Unavailable => FactAvailability::Unavailable,
            };
            (
                entry.relation,
                TargetOffer {
                    available,
                    expands: entry.offered.expands,
                    absent: entry.offered.absent,
                },
            )
        })
        .collect();
    let kinds = lang
        .kinds
        .iter()
        .enumerate()
        .filter_map(|(idx, &name)| match u16::try_from(idx) {
            Ok(code) => Some((
                PatternText(Box::from(<&str>::from(name))),
                KindBits::from(code),
            )),
            Err(_) => None,
        })
        .collect();
    let fields = lang
        .fields
        .iter()
        .enumerate()
        .filter_map(|(idx, &name)| {
            let spelling: &str = name.into();
            match (!spelling.is_empty(), u16::try_from(idx)) {
                (true, Ok(code)) => Some((PatternText(Box::from(spelling)), FieldCode::from(code))),
                _ => None,
            }
        })
        .collect();
    CompileTarget {
        offers,
        kinds,
        fields,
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
            pages: Box::new(array::from_fn(|_| OnceLock::new())),
            overflow: OnceLock::new(),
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

/// Clears `vec`/`map`/`set` and shrinks its retained capacity down to `cap`.
macro_rules! clear_cap {
    ($col:expr, $cap:expr) => {{
        $col.clear();
        $col.shrink_to($cap);
    }};
}

impl<P, D, C, W, Compiler, Certificates, I> ScreenCleanupServicePort
    for ScreenCleanupWriter<'_, ScreenService<P, D, C, W, Compiler, Certificates, I>>
{
    fn clear_ephemeral_words(&mut self, base_count: TextCount) {
        let limit = u64::from(base_count);
        for slot in &mut self.buffers.eval.tag_cache.slots {
            if u64::from(u32::from(slot.subject)) >= limit {
                *slot = TaggedSlot::default();
            }
        }
    }

    fn end_file_and_shrink(&mut self) {
        let buffers = &mut *self.buffers;
        clear_cap!(buffers.clauses.present_fields, SOFT_CAP_CLAUSE_SCRATCH);
        clear_cap!(buffers.clauses.deferred_excluded, SOFT_CAP_CLAUSE_SCRATCH);
        let eval = &mut buffers.eval;
        clear_cap!(eval.fact_index.columns, SOFT_CAP_FACT_COLUMNS);
        clear_cap!(eval.fact_words.columns, SOFT_CAP_FACT_COLUMNS);
        clear_cap!(eval.fact_words.unique_scratch, SOFT_CAP_DISTINCT_UNIQUE);
        // Truncate before shrinking. The bitset length can exceed the retention cap.
        if eval.fact_words.seen.capacity() > SOFT_CAP_DISTINCT_SEEN_WORDS {
            clear_cap!(eval.fact_words.seen, SOFT_CAP_DISTINCT_SEEN_WORDS);
        }
        clear_cap!(eval.literal_positions.heads, SOFT_CAP_LITERAL_HEADS);
        clear_cap!(eval.literal_positions.previous, SOFT_CAP_LITERAL_PREVIOUS);
        eval.literal_positions.scanned_delta = Count::from(0_usize);
        clear_cap!(eval.distinct_words.unique, SOFT_CAP_DISTINCT_UNIQUE);
        clear_cap!(eval.distinct_words.seen, SOFT_CAP_DISTINCT_SEEN_WORDS);
        eval.distinct_words.cursor = Count::from(0_usize);
        eval.domain_answers.clear();
        clear_cap!(eval.active_bindings, SOFT_CAP_ACTIVE_BINDINGS);
        clear_cap!(buffers.absent, SOFT_CAP_VERDICT_MAPS);
        clear_cap!(buffers.exact, SOFT_CAP_VERDICT_MAPS);
        buffers.exact_masks_len = Count::from(0_usize);
        if buffers.exact_masks.capacity() > SOFT_CAP_VERDICT_MAPS {
            clear_cap!(buffers.exact_masks, SOFT_CAP_VERDICT_MAPS);
        }
        clear_cap!(buffers.symbol_word_cache, SOFT_CAP_LITERAL_PREVIOUS);
        buffers.non_ascii_bare_word = NonAsciiBareWord::Absent;
    }
}

/// Maps static screen instrumentation enums onto literal wire identifiers.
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

wire_name_map!(ScreenPoint => PointName : point_literal {
    PrepareScreens => POINT_PREPARE_SCREENS,
    PrepareLive => POINT_PREPARE_LIVE,
    PrepareProof => POINT_PREPARE_PROOF,
    PrepareRowsAndSkips => POINT_PREPARE_ROWS_AND_SKIPS,
    PrepareRoots => POINT_PREPARE_ROOTS,
    PrepareCompact => POINT_PREPARE_COMPACT,
    PreparePattern => POINT_PREPARE_PATTERN,
    PrepareArrange => POINT_PREPARE_ARRANGE,
    PrepareBindClauses => POINT_PREPARE_BIND_CLAUSES,
    PrepareBindAtoms => POINT_PREPARE_BIND_ATOMS,
    ScreenContents => POINT_SCREEN_CONTENTS,
    ContentsPopulate => POINT_CONTENTS_POPULATE,
    ScreenChecks => POINT_SCREEN_CHECKS,
    ChecksFactWords => POINT_CHECKS_FACT_WORDS,
    ChecksRowGuards => POINT_CHECKS_ROW_GUARDS,
    ChecksWitness => POINT_CHECKS_WITNESS,
    ChecksExact => POINT_CHECKS_EXACT,
});

wire_name_map!(ScreenCount => CountName : count_literal {
    RowsIn => COUNT_ROWS_IN,
    RowsOut => COUNT_ROWS_OUT,
});

wire_name_map!(ScreenOutcome => OutcomeName : outcome_literal {
    Run => OUTCOME_RUN,
    Absent => OUTCOME_ABSENT,
    Skip => OUTCOME_SKIP,
    ExactCandidate => OUTCOME_EXACT_CANDIDATE,
    DeferredEmpty => OUTCOME_DEFERRED_EMPTY,
});

impl From<(&[Verdict], Count)> for Verdict {
    #[inline]
    fn from((verdicts, index): (&[Verdict], Count)) -> Self {
        verdicts
            .get(usize::from(index))
            .copied()
            .unwrap_or(Self::Run)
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
        let has_word_clauses = if screens
            .clauses
            .by_binding
            .get(&binding)
            .is_some_and(|plan| {
                !plan.word_clauses.is_empty()
                    || plan
                        .crossings
                        .iter()
                        .any(|crossing| !crossing.word_clauses.is_empty())
            }) {
            Presence::Present
        } else {
            Presence::Absent
        };
        let needs_word_interning = if screens.word_intern_bindings.contains(&binding) {
            Presence::Present
        } else {
            Presence::Absent
        };
        Self {
            tree_needs: screens.tree_needs.get(&binding).map_or(&[], |list| list),
            has_word_clauses,
            needs_word_interning,
        }
    }
}

impl Index<BindingNumber> for ScreenScratch {
    type Output = [Presence];
    fn index(&self, index: BindingNumber) -> &Self::Output {
        self.absent.get(&index).map_or(&[], Vec::as_slice)
    }
}

impl From<(&ScreenScratch, BindingNumber)> for DeferredExclusion {
    #[inline]
    fn from((scratch, binding): (&ScreenScratch, BindingNumber)) -> Self {
        if scratch.clauses.deferred_excluded.contains(&binding) {
            Self(Presence::Present)
        } else {
            Self(Presence::Absent)
        }
    }
}

impl<'a> From<(&'a ScreenScratch, &'a Screens, BindingNumber)> for LocatedNodesIter<'a> {
    fn from((state, screens, binding): (&'a ScreenScratch, &'a Screens, BindingNumber)) -> Self {
        let masks = state
            .exact
            .get(&binding)
            .and_then(|range| {
                state
                    .exact_masks
                    .get(usize::from(range.start)..usize::from(range.end))
            })
            .unwrap_or(&[][..]);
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

/// Looks up an exact location-only certificate in sorted `program.exact` by `root`.
fn find_cert(program: &WitnessProgram, root: RootIndex) -> Option<&[LocationColumn]> {
    let Ok(index) = program.exact.binary_search_by_key(&root, |cert| cert.root) else {
        return None;
    };
    program.exact.get(index)?.location_columns.as_deref()
}

impl<'a> Iterator for LocatedNodesIter<'a> {
    type Item = LocatedNodes<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.roots.find_map(|(&root, mask)| {
            Some(LocatedNodes {
                columns: find_cert(self.program, root)?,
                nodes: NodeSet::from_words(&mask.words),
            })
        })
    }
}

impl<'a> From<(&'a ScreenScratch, &'a Screens, BindingNumber)> for CertifiedNodesIter<'a> {
    fn from((state, screens, binding): (&'a ScreenScratch, &'a Screens, BindingNumber)) -> Self {
        let masks = state
            .exact
            .get(&binding)
            .and_then(|range| {
                state
                    .exact_masks
                    .get(usize::from(range.start)..usize::from(range.end))
            })
            .unwrap_or(&[][..]);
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

impl<'a> Iterator for CertifiedNodesIter<'a> {
    type Item = CertifiedNodes<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        self.roots.find_map(|(&root, mask)| {
            let Ok(index) = self
                .program
                .exact
                .binary_search_by_key(&root, |cert| cert.root)
            else {
                return None;
            };
            let cert = self.program.exact.get(index)?;
            Some(CertifiedNodes {
                columns: &cert.columns,
                distinct: cert.distinct,
                nodes: NodeSet::from_words(&mask.words),
            })
        })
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
        let &root = self.roots.next()?;
        Some(find_cert(self.program, root).map_or(Proof::Unproven, Proof::Proven))
    }
}
