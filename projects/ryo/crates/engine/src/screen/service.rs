//! Owner-side screen preparation and two-pass per-file screening service.

use super::concepts::clauses::interface::ClausesServicePort;
use super::concepts::clauses::service::ClauseBinder;
use super::concepts::clauses::types::{ClauseBinding, ClauseTable};
use super::concepts::compile::service::WitnessCompiler;
use super::concepts::compile::types::{
    CompileTarget, FactAvailability, ScopeTag, ScreenDomain, TargetOffer, WitnessProgram,
};
use super::concepts::cost::interface::CostServicePort;
use super::concepts::exact::interface::ExactServicePort;
use super::concepts::patterns::types::PatternText;
use super::concepts::roots::service::{
    AdmittedBinding, ExactCertificates, collect_word_intern_bindings,
};
use super::concepts::witness_run::constants::BITS_PER_WORD;
use super::concepts::witness_run::interface::WitnessRunServicePort;
use super::concepts::witness_run::types::BitWord;
use super::interface::{ScreenFile, ScreenServicePort};
use super::types::{
    Availability, LocatedNodes, NodeSet, Occupancy, ScreenCount, ScreenPoint, ScreenRequirements,
    ScreenScratch, ScreenTarget, Screens, Verdict,
};
use crate::screen::concepts::clause_scratch::interface::ClauseScratch as _;
use crate::screen::concepts::exact::types::{LocationColumn, Proof};
use crate::screen::concepts::proved_nodes::interface::ProvedNodes;
use crate::screen::concepts::screen_cleanup::interface::ScreenCleanup;
use crate::screen::concepts::screen_plan::interface::ScreenPlan;
use crate::screen::concepts::screen_results::interface::ScreenResults;
use crate::screen::concepts::witness_scratch::interface::WitnessScratch as _;
use crate::screen::concepts::word_demand::interface::WordDemand;
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{CompareServicePort, RuleOrdinal};
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::{BoundPrograms, Programs, TreeNeed};
use ryo_relations::{catalog::types::Relation, description::interface::Description};
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::table::types::{Count, Position};
use ryo_tree::tree_read::types::{FieldCode, KindBits, Presence};
use std::collections::BTreeSet;
use std::collections::hash_map::RandomState;
use std::hash::BuildHasher as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Concrete [`ScreenServicePort`] service holding its injected collaborators and per-instance scope counter.
pub(super) struct ScreenService<P, D, C, W, M, A, R, I>
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    M: CompareServicePort + Send + Sync + 'static,
    A: ExactServicePort + Send + Sync,
    R: Description + Send + Sync,
    I: Instruments,
{
    /// Cost-ordering strategy for witness programs.
    price: P,
    /// Literal clause binder.
    binder: ClauseBinder<D>,
    /// Contents-pass strategy.
    clauses: C,
    /// Checks-pass strategy.
    witness_run: W,
    /// Constructed witness and requirement compiler owning comparison, exact analysis and relation description.
    compiler: WitnessCompiler<M, A, R, I>,
    /// Finalizes and counts the exact root proofs.
    certificates: ExactCertificates<I>,
    /// Measuring adapter.
    instruments: I,
    /// Per-instance salted monotonic scope counter tagging each prepared `Screens` for worker caches.
    next_scope: AtomicU64,
}

impl<P, D, C, W, M, A, R, I> core::fmt::Debug for ScreenService<P, D, C, W, M, A, R, I>
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    M: CompareServicePort + Send + Sync + 'static,
    A: ExactServicePort + Send + Sync,
    R: Description + Send + Sync,
    I: Instruments,
    P: core::fmt::Debug,
    C: core::fmt::Debug,
    W: core::fmt::Debug,
    WitnessCompiler<M, A, R, I>: core::fmt::Debug,
    I: core::fmt::Debug,
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(stringify!(ScreenService))
            .field(stringify!(price), &self.price)
            .field(stringify!(clauses), &self.clauses)
            .field(stringify!(witness_run), &self.witness_run)
            .field(stringify!(compiler), &self.compiler)
            .field(stringify!(certificates), &self.certificates)
            .field(stringify!(instruments), &self.instruments)
            .field(stringify!(next_scope), &self.next_scope)
            .finish_non_exhaustive()
    }
}

impl<P, D, C, W, M, A, R, I> ScreenService<P, D, C, W, M, A, R, I>
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    M: CompareServicePort + Send + Sync + 'static,
    A: ExactServicePort + Send + Sync,
    R: Description + Send + Sync,
    I: Instruments,
{
    /// Constructs the screen service from its injected collaborator bundle.
    #[must_use = "Constructing ScreenService has no effect unless its operations are called."]
    pub(super) fn new(
        price: P,
        binder: ClauseBinder<D>,
        clauses: C,
        witness_run: W,
        compiler: WitnessCompiler<M, A, R, I>,
        certificates: ExactCertificates<I>,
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

impl<P, D, C, W, M, A, R, I> ScreenServicePort for ScreenService<P, D, C, W, M, A, R, I>
where
    P: CostServicePort,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    C: ClausesServicePort,
    W: WitnessRunServicePort,
    M: CompareServicePort + Send + Sync + 'static,
    A: ExactServicePort + Send + Sync,
    R: Description + Send + Sync,
    I: Instruments,
{
    fn prepare_screens(
        &self,
        programs: &Programs,
        requirements: &ScreenRequirements,
        bound: &BoundPrograms,
        admitted: &[RuleOrdinal],
        target: ScreenTarget<'_>,
        words: &mut ryo_symbols::intern::types::Dictionary,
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

        let raw_scope = self.next_scope.fetch_add(1_u64, Ordering::Relaxed);
        let scope_tag = ScopeTag(raw_scope);
        let mut program = self.compiler.compile_witness_roots(
            programs,
            bound,
            &witness_bindings,
            &compile_target,
            scope_tag,
        );
        self.certificates.finalize(&mut program);

        self.price.arrange(&mut program);

        let derived = self.compiler.derive_binding_requirements(
            programs,
            requirements,
            bound,
            &clause_bindings,
            target,
        );

        let bind_atoms_start = self.instruments.enter(ScreenPoint::PrepareBindAtoms.into());
        let prepared_clauses = self
            .binder
            .bind_clause_atoms(&derived, bound, target, words);
        for domain in &program.domains {
            if let ScreenDomain::Text(spelling) = domain {
                let _id = self
                    .binder
                    .intern(words, TextBytes::from(spelling.0.as_bytes()));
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
}

impl ProvedNodes for NodeSet<'_> {
    fn iter(&self) -> impl Iterator<Item = Position> + '_ {
        self.words
            .iter()
            .enumerate()
            .flat_map(|(word_idx, word)| BitWordIter {
                base: Count::from(word_idx.saturating_mul(BITS_PER_WORD)),
                bits: *word,
            })
    }

    fn occupancy(&self) -> Occupancy {
        if self.words.iter().any(|word| word.0 != 0_u64) {
            Occupancy::Occupied
        } else {
            Occupancy::Empty
        }
    }
}

impl ScreenResults for ScreenScratch {
    fn absent(&self, binding: BindingNumber) -> &[Presence] {
        self.absent.get(&binding).map_or(&[], Vec::as_slice)
    }

    fn located<'a>(
        &'a self,
        screens: &'a impl ScreenPlan,
        binding: BindingNumber,
    ) -> impl Iterator<Item = LocatedNodes<'a>> {
        let masks = self.exact.get(&binding).map_or(&[][..], Vec::as_slice);
        screens
            .root_columns(binding)
            .zip(masks)
            .filter_map(|(columns, mask)| {
                let Proof::Proven(columns) = columns else {
                    return None;
                };
                Some(LocatedNodes {
                    columns,
                    nodes: NodeSet::from_words(&mask.words),
                })
            })
    }

    fn literal_positions(&self) -> Count {
        self.eval.literal_positions.scanned_delta
    }

    fn distinct_pairs(&self) -> Count {
        self.eval.distinct_pairs
    }
}

impl ScreenCleanup for ScreenScratch {
    fn clear_ephemeral_words(&mut self, base_count: TextCount) {
        let limit = u64::from(base_count);
        for slot in &mut self.eval.tag_cache.slots {
            if u64::from(u32::from(slot.subject)) >= limit {
                *slot = super::concepts::witness_run::types::TaggedSlot::default();
            }
        }
    }

    fn end_file_and_shrink(&mut self) {
        use super::concepts::witness_run::constants::SOFT_CAP_VERDICT_MAPS;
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
            > super::concepts::witness_run::constants::SOFT_CAP_LITERAL_PREVIOUS
        {
            self.symbol_word_cache
                .shrink_to(super::concepts::witness_run::constants::SOFT_CAP_LITERAL_PREVIOUS);
        }
        self.non_ascii_bare_word = super::types::NonAsciiBareWord::Absent;
    }
}

impl ScreenPlan for Screens {
    fn root_columns(
        &self,
        binding: BindingNumber,
    ) -> impl Iterator<Item = Proof<&[LocationColumn]>> {
        let roots = self
            .program
            .by_binding
            .get(&binding)
            .map_or(&[][..], |plan| plan.roots.as_ref());
        roots.iter().map(|root| {
            let Ok(index) = self
                .program
                .exact
                .binary_search_by_key(root, |cert| cert.root)
            else {
                return Proof::Unproven;
            };
            match self.program.exact.get(index) {
                Some(cert) => Proof::Proven(cert.columns.as_ref()),
                None => Proof::Unproven,
            }
        })
    }

    fn asked_first(&self) -> &[Relation] {
        &self.asked_first
    }

    fn tree_needs(&self, binding: BindingNumber) -> &[TreeNeed] {
        self.tree_needs.get(&binding).map_or(&[], |list| list)
    }

    fn requirement_programs(&self) -> Count {
        self.requirement_programs
    }

    fn certified_roots(&self) -> Count {
        Count::from(self.program.exact.len())
    }
}

impl WordDemand for Screens {
    fn has_word_clauses(&self, binding: BindingNumber) -> Presence {
        if self
            .clauses
            .by_binding
            .get(&binding)
            .is_some_and(|plan| !plan.word_clauses.is_empty())
        {
            Presence::Present
        } else {
            Presence::Absent
        }
    }

    fn needs_word_interning(&self, binding: BindingNumber) -> Presence {
        if self.word_intern_bindings.contains(&binding) {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}
