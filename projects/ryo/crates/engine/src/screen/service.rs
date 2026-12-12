//! Owner-side screen preparation and two-pass per-file screening service.

use super::concepts::clauses::interface::Clauses;
use super::concepts::clauses::service::{bind_clause_atoms, run_contents_pass_unmeasured};
use super::concepts::clauses::types::{ClauseBinding, ClauseTable};
use super::concepts::compile::service::WitnessCompiler;
use super::concepts::compile::types::{
    CompileTarget, FactAvailability, ScopeTag, ScreenDomain, TargetOffer, WitnessProgram,
};
use super::concepts::cost::interface::Price;
use super::concepts::evaluate::constants::BITS_PER_WORD;
use super::concepts::evaluate::interface::WitnessRun;
use super::concepts::evaluate::service::run_checks_pass_unmeasured;
use super::concepts::evaluate::types::BitWord;
use super::concepts::patterns::types::PatternText;
use super::concepts::roots::service::{
    AdmittedBinding, collect_word_intern_bindings, finalize_exact_certificates,
};
use super::interface::{Screen, ScreenFile};
use super::types::{
    Availability, CertifiedNodes, LocatedNodes, NodeSet, Occupancy, ScreenCount, ScreenPoint,
    ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{Compare, OperatorCatalog, RuleOrdinal};
use ryo_plan::BindingNumber;
use ryo_programs::{BoundPrograms, Programs, TreeNeed};
use ryo_relations::{Catalog, Description, Relation};
use ryo_symbols::{Intern, TextBytes, TextCount};
use ryo_table::{Count, Position};
use ryo_tree::{FieldCode, KindBits, Presence};
use std::collections::BTreeSet;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Collaborator environment injected into [`ScreenService`].
pub trait ScreenEnv: Send + Sync {
    /// Orders witness tests by family cost during preparation.
    type Price: Price;
    /// Runs the pre-fill contents pass over deduplicated clauses.
    type Clauses: Clauses;
    /// Runs the post-fill checks pass over compiled witness programs.
    type WitnessRun: WitnessRun;
    /// Binds regex and grouped glob comparisons for shared screens.
    type Compare: Compare + Send + Sync + 'static;
    /// Classifies relation forms, scopes, and tree readings.
    type Catalog: Catalog + Send + Sync;
    /// Classifies relation classes (such as engine vs provider relations).
    type Description: Description + Send + Sync;
    /// Resolves operator names for exact-certificate propagation.
    type Operators: OperatorCatalog + Send + Sync;
    /// Measuring adapter for screen points and outcomes.
    type Instruments: Instruments;
}

/// Collaborator bundle passed to [`ScreenService::new`].
#[derive(Debug)]
pub struct ScreenParts<E: ScreenEnv> {
    /// Cost-ordering strategy for witness programs.
    pub price: E::Price,
    /// Contents-pass strategy.
    pub clauses: E::Clauses,
    /// Checks-pass strategy.
    pub witness_run: E::WitnessRun,
    /// Comparison binder for regex and grouped glob patterns.
    pub compare: E::Compare,
    /// Static relation catalog.
    pub catalog: E::Catalog,
    /// Static relation description lookup.
    pub description: E::Description,
    /// Operator catalog resolving operator names.
    pub operators: E::Operators,
    /// Measuring adapter.
    pub instruments: E::Instruments,
}

/// Concrete [`Screen`] service holding its injected collaborators and per-instance scope counter.
#[derive(Debug)]
pub struct ScreenService<E: ScreenEnv> {
    /// Cost-ordering strategy for witness programs.
    price: E::Price,
    /// Contents-pass strategy.
    clauses: E::Clauses,
    /// Checks-pass strategy.
    witness_run: E::WitnessRun,
    /// Constructed witness and requirement compiler owning `Compare`, `Catalog`, `Description`, and `Operators`.
    compiler: WitnessCompiler<E::Compare, E::Catalog, E::Description, E::Operators>,
    /// Measuring adapter.
    instruments: E::Instruments,
    /// Per-instance salted monotonic scope counter tagging each prepared `Screens` for worker caches.
    next_scope: AtomicU64,
}

impl<E: ScreenEnv> ScreenService<E> {
    /// Constructs the screen service from its injected collaborator bundle.
    #[must_use = "Constructing ScreenService has no effect unless Screen methods are called."]
    pub fn new(
        ScreenParts {
            price,
            clauses,
            witness_run,
            compare,
            catalog,
            description,
            operators,
            instruments,
        }: ScreenParts<E>,
    ) -> Self {
        let salt_hash = RandomState::new().hash_one(0_u64);
        let high_prefix = (salt_hash & u64::from(u32::MAX - 1_u32)) << 32_u32;
        let initial_scope = high_prefix | 1_u64;
        Self {
            price,
            clauses,
            witness_run,
            compiler: WitnessCompiler::new(compare, catalog, description, operators),
            instruments,
            next_scope: AtomicU64::new(initial_scope),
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
        FxHashMap::with_capacity_and_hasher(witness_bindings.len(), rustc_hash::FxBuildHasher);
    for item in witness_bindings {
        let Ok(gate) = ryo_programs::gate_reads(bound, item.binding) else {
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

impl<E: ScreenEnv> Screen for ScreenService<E> {
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut impl Intern,
    ) -> Screens {
        let start = self.instruments.enter(ScreenPoint::PrepareScreens.into());
        if admitted.is_empty() {
            let counts = io_counts(Count::from(0_usize), Count::from(0_usize));
            self.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let live_start = self.instruments.enter(ScreenPoint::PrepareLive.into());
        let mut distinct_rules = BTreeSet::new();
        let mut witness_bindings = Vec::new();
        let mut clause_bindings = Vec::new();
        for &rule in admitted {
            if !distinct_rules.insert(rule) {
                continue;
            }
            for &binding in ryo_programs::bindings(bound, rule) {
                if ryo_programs::reads(bound, binding).is_ok() {
                    witness_bindings.push(AdmittedBinding { rule, binding });
                    clause_bindings.push(ClauseBinding { rule, binding });
                }
            }
        }
        let compile_target = build_compile_target(target);
        let live_counts = in_count(Count::from(witness_bindings.len()));
        self.instruments.leave(live_start, &live_counts);
        if witness_bindings.is_empty() {
            let counts = io_counts(Count::from(admitted.len()), Count::from(0_usize));
            self.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let roots_start = self.instruments.enter(ScreenPoint::PrepareRoots.into());
        let raw_scope = self.next_scope.fetch_add(1_u64, Ordering::Relaxed);
        let scope_tag = ScopeTag(raw_scope);
        let mut program = self.compiler.compile_witness_roots(
            programs,
            bound,
            &witness_bindings,
            &compile_target,
            scope_tag,
        );
        self.instruments.leave(roots_start, &[]);

        let proof_start = self.instruments.enter(ScreenPoint::PrepareProof.into());
        let certified_roots = finalize_exact_certificates(&mut program);
        let proof_counts = out_count(certified_roots);
        self.instruments.leave(proof_start, &proof_counts);

        self.price.arrange(&mut program);

        let bind_clauses_start = self
            .instruments
            .enter(ScreenPoint::PrepareBindClauses.into());
        let derived = self.compiler.derive_binding_requirements(
            programs,
            requirements,
            bound,
            &clause_bindings,
            target,
        );
        let bind_clause_counts = in_count(Count::from(derived.entries.len()));
        self.instruments
            .leave(bind_clauses_start, &bind_clause_counts);

        let bind_atoms_start = self.instruments.enter(ScreenPoint::PrepareBindAtoms.into());
        let prepared_clauses = bind_clause_atoms(&derived, bound, target, words);
        for domain in &program.domains {
            if let ScreenDomain::Text(spelling) = domain {
                let _id = words.intern(TextBytes::from(spelling.0.as_bytes()));
            }
        }
        self.instruments.leave(bind_atoms_start, &[]);

        let rows_start = self
            .instruments
            .enter(ScreenPoint::PrepareRowsAndSkips.into());
        let asked_first = self
            .compiler
            .collect_asked_first(&program, bound, &witness_bindings);
        let tree_needs = collect_binding_tree_needs(
            &program,
            bound,
            &witness_bindings,
            &prepared_clauses.extra_tree_needs,
        );
        let word_intern_bindings = collect_word_intern_bindings(&program, &witness_bindings);
        let rows_counts = out_count(Count::from(program.roots.len()));
        self.instruments.leave(rows_start, &rows_counts);

        let counts = io_counts(
            Count::from(admitted.len()),
            Count::from(witness_bindings.len()),
        );
        self.instruments.leave(start, &counts);
        Screens {
            program,
            clauses: prepared_clauses.table,
            asked_first,
            tree_needs,
            word_intern_bindings,
            requirement_programs: prepared_clauses.insertions,
        }
    }

    fn contents<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.clauses
            .contents(screens, bindings, file, scratch, verdicts);
    }

    fn checks<F>(
        &self,
        screens: &Screens,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        self.witness_run
            .checks(screens, bindings, file, scratch, verdicts);
    }
}

/// Converts a public [`ScreenTarget`] into the compiler's internal [`CompileTarget`].
fn build_compile_target(target: ScreenTarget<'_>) -> CompileTarget {
    use std::collections::BTreeMap;
    match target {
        ScreenTarget::Unclaimed => CompileTarget {
            offers: FxHashMap::default(),
            kinds: BTreeMap::new(),
            fields: BTreeMap::new(),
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
            let mut kinds = BTreeMap::new();
            for (idx, &name) in lang.kinds.iter().enumerate() {
                if let Ok(code) = u16::try_from(idx) {
                    let spelling: &str = name.into();
                    let _old = kinds.insert(PatternText(Box::from(spelling)), KindBits::from(code));
                }
            }
            let mut fields = BTreeMap::new();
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

/// Iterator over set bit positions within one 64-bit word.
struct BitWordIter {
    /// Starting position index of this word (`word_idx * 64`).
    base: Count,
    /// Remaining unread set bits.
    bits: BitWord,
}

impl Iterator for BitWordIter {
    type Item = Position;

    fn next(&mut self) -> Option<Self::Item> {
        if self.bits.0 == 0_u64 {
            return None;
        }
        let tz = usize::try_from(self.bits.0.trailing_zeros()).unwrap_or(0_usize);
        self.bits.0 &= self.bits.0.wrapping_sub(1_u64);
        let pos = u32::try_from(usize::from(self.base).saturating_add(tz)).unwrap_or(u32::MAX);
        Some(Position::from(pos))
    }
}

impl<'a> NodeSet<'a> {
    /// Constructs a `NodeSet` over a borrowed bitset word slice.
    #[must_use = "Return NodeSet inside LocatedNodes to expose proved positions."]
    pub(crate) fn from_words(words: &'a [BitWord]) -> Self {
        Self { words }
    }

    /// Yields each position once, in ascending order.
    pub fn iter(&self) -> impl Iterator<Item = Position> + '_ {
        self.words
            .iter()
            .enumerate()
            .flat_map(|(word_idx, word)| BitWordIter {
                base: Count::from(word_idx.saturating_mul(BITS_PER_WORD)),
                bits: *word,
            })
    }

    /// Reports whether the set holds any position.
    #[must_use = "Inspect occupancy before preparing rows for an ExactCandidate verdict."]
    pub fn occupancy(&self) -> Occupancy {
        if self.words.iter().any(|word| word.0 != 0_u64) {
            Occupancy::Occupied
        } else {
            Occupancy::Empty
        }
    }
}

impl ScreenScratch {
    /// For an `Absent` rule: per carried input, whether this file has none.
    #[must_use = "Inspect the returned Presence slice to skip absent carried inputs."]
    pub fn absent(&self, binding: BindingNumber) -> &[Presence] {
        self.absent.get(&binding).map_or(&[], Vec::as_slice)
    }

    /// For an `ExactCandidate` rule: the proved nodes, one item per emit (location-only certificates).
    pub fn located<'a>(
        &'a self,
        screens: &'a Screens,
        binding: BindingNumber,
    ) -> impl Iterator<Item = LocatedNodes<'a>> {
        let masks = self.exact.get(&binding).map_or(&[][..], Vec::as_slice);
        let prog_state = &screens.program;
        let roots = prog_state
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        roots
            .iter()
            .zip(masks.iter())
            .filter_map(|(root_idx, mask)| {
                let Ok(cert_pos) = prog_state
                    .exact
                    .binary_search_by_key(root_idx, |cert| cert.root)
                else {
                    return None;
                };
                let cert = prog_state.exact.get(cert_pos)?;
                let columns = cert.location_columns.as_deref()?;
                Some(LocatedNodes {
                    columns,
                    nodes: NodeSet::from_words(&mask.words),
                })
            })
    }

    /// For an `ExactCandidate` rule: the proved nodes and generalized output columns per emit.
    pub(crate) fn certified<'a>(
        &'a self,
        screens: &'a Screens,
        binding: BindingNumber,
    ) -> impl Iterator<Item = CertifiedNodes<'a>> {
        let masks = self.exact.get(&binding).map_or(&[][..], Vec::as_slice);
        let prog_state = &screens.program;
        let roots = prog_state
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        roots
            .iter()
            .zip(masks.iter())
            .filter_map(|(root_idx, mask)| {
                let Ok(cert_pos) = prog_state
                    .exact
                    .binary_search_by_key(root_idx, |cert| cert.root)
                else {
                    return None;
                };
                let cert = prog_state.exact.get(cert_pos)?;
                Some(CertifiedNodes {
                    columns: &cert.columns,
                    distinct: cert.distinct,
                    nodes: NodeSet::from_words(&mask.words),
                })
            })
    }

    /// New positions indexed on demand in this file; reset at entry and counts only extensions.
    #[must_use = "Read the last-file literal position delta into execution counters."]
    pub fn literal_positions(&self) -> Count {
        self.eval.literal_positions.scanned_delta
    }

    /// Whole bindings reaching witness evaluation after exclusion, before testing all exact roots.
    #[must_use = "Read the last-file distinct pairs delta into execution counters."]
    pub fn distinct_pairs(&self) -> Count {
        self.eval.distinct_pairs
    }

    /// Clears cached pattern verdicts whose subject `TextId` lies at or above `base_count`,
    /// keeping allocated capacity and base-dictionary hits intact.
    pub(crate) fn clear_ephemeral_words(&mut self, base_count: TextCount) {
        let limit = u64::from(base_count);
        for slot in &mut self.eval.tag_cache.slots {
            if u64::from(u32::from(slot.subject)) >= limit {
                *slot = super::concepts::evaluate::types::TaggedSlot::default();
            }
        }
    }

    /// Reports whether `binding` was proved excluded during `contents` and deferred to `checks`.
    #[must_use = "Inspect presence to avoid projecting words for deferred-excluded bindings."]
    pub(crate) fn is_deferred_excluded(&self, binding: BindingNumber) -> Presence {
        if self.clauses.deferred_excluded.contains(&binding) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Releases per-file witness indexes, domain bitsets, and certified node masks immediately
    /// after file evaluation, shrinking oversized buffers back to soft caps.
    pub(crate) fn end_file_and_shrink(&mut self) {
        use super::concepts::evaluate::constants::SOFT_CAP_VERDICT_MAPS;
        self.clauses.end_file_and_shrink();
        self.eval.end_file_and_shrink();
        self.absent.clear();
        if self.absent.capacity() > SOFT_CAP_VERDICT_MAPS {
            self.absent.shrink_to(SOFT_CAP_VERDICT_MAPS);
        }
        self.exact.clear();
        if self.exact.capacity() > SOFT_CAP_VERDICT_MAPS {
            self.exact.shrink_to(SOFT_CAP_VERDICT_MAPS);
        }
        self.symbol_word_cache.clear();
        if self.symbol_word_cache.capacity()
            > super::concepts::evaluate::constants::SOFT_CAP_LITERAL_PREVIOUS
        {
            self.symbol_word_cache
                .shrink_to(super::concepts::evaluate::constants::SOFT_CAP_LITERAL_PREVIOUS);
        }
        self.non_ascii_bare_word = super::types::NonAsciiBareWord::Absent;
    }
}

impl ScreenRequirements {
    /// Creates the per-program requirement cache belonging to one loaded [`Programs`] instance.
    #[must_use = "Retain ScreenRequirements alongside Programs across calls to share derived clauses."]
    pub fn for_programs(_programs: &Programs) -> Self {
        Self {
            programs: Mutex::new(FxHashMap::default()),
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

    /// Reports whether `binding` has any pre-fill content word clauses (including split crossings).
    #[must_use = "Inspect presence to decide whether contents pass needs projected position words."]
    pub(crate) fn has_word_clauses(&self, binding: BindingNumber) -> Presence {
        if self.clauses.by_binding.get(&binding).is_some_and(|plan| {
            !plan.word_clauses.is_empty()
                || plan
                    .crossings
                    .iter()
                    .any(|crossing| !crossing.word_clauses.is_empty())
        }) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// Reports whether `binding` evaluates pattern predicates over unseen position words.
    #[must_use = "Inspect presence to decide whether position words must be interned or lookup-only."]
    pub(crate) fn needs_word_interning(&self, binding: BindingNumber) -> Presence {
        if self.word_intern_bindings.contains(&binding) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    /// The relations to fill in one provider call before the checks pass runs.
    #[must_use = "Fill these relations ahead of checks when scheduling provider reads."]
    pub fn asked_first(&self) -> &[Relation] {
        &self.asked_first
    }

    /// The screen's projection demand to union with the binding's base reads.
    #[must_use = "Union these TreeNeeds with the binding's execution tree demands."]
    pub fn tree_needs(&self, binding: BindingNumber) -> &[TreeNeed] {
        self.tree_needs.get(&binding).map_or(&[], |list| list)
    }

    /// Number of first requirement insertions performed during this preparation.
    #[must_use = "Read the requirement_programs count into owner preparation counters."]
    pub fn requirement_programs(&self) -> Count {
        self.requirement_programs
    }

    /// Number of exact root certificates proved during this preparation.
    #[must_use = "Read the certified_roots count into owner preparation bound_proofs counters."]
    pub fn certified_roots(&self) -> Count {
        Count::from(self.program.exact.len())
    }

    /// Runs the built-in contents pass directly so external `Clauses` strategies can delegate to it.
    pub fn contents<F>(
        &self,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        run_contents_pass_unmeasured(self, bindings, file, scratch, verdicts);
    }

    /// Runs the built-in checks pass directly so external `WitnessRun` strategies can delegate to it.
    pub fn checks<F>(
        &self,
        bindings: &[BindingNumber],
        file: &F,
        scratch: &mut ScreenScratch,
        verdicts: &mut [Verdict],
    ) where
        F: ScreenFile,
    {
        run_checks_pass_unmeasured(self, bindings, file, scratch, verdicts);
    }
}
