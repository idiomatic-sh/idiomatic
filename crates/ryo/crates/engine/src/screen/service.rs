//! Owner-side screen preparation and two-pass per-file screening service.

use super::concepts::clauses::interface::Clauses;
use super::concepts::clauses::schema::bind_all_clauses;
use super::concepts::clauses::service::run_contents_pass;
use super::concepts::clauses::types::{ClauseBinding, ClauseTable};
use super::concepts::compile::service::CompileTarget;
use super::concepts::compile::types::{FactAvailability, TargetOffer, WitnessProgram};
use super::concepts::cost::interface::Price;
use super::concepts::evaluate::interface::WitnessRun;
use super::concepts::evaluate::service::run_checks_pass;
use super::concepts::patterns::types::PatternMemo;
use super::concepts::roots::service::{AdmittedBinding, CompileContext, compile_witness_program};
use super::constants::{
    ROWS_IN, ROWS_OUT, SCREEN_CHECKS, SCREEN_CONTENTS, SCREEN_PREPARE, SCREEN_PREPARE_BIND_CLAUSES,
    SCREEN_PREPARE_LIVE, SCREEN_PREPARE_PROOF,
};
use super::interface::{Screen, ScreenFile};
use super::types::{
    Availability, ScreenRequirements, ScreenScratch, ScreenTarget, Screens, ScreensState, Verdict,
};
use instrumentation::{CountAmount, Instruments, MeasurementCount, Off};
use rustc_hash::FxHashMap;
use ryo_operators::{Compare, RuleOrdinal};
use ryo_plan::BindingNumber;
use ryo_programs::{BoundPrograms, Programs, TreeNeed};
use ryo_relations::{Catalog, Description, Relation};
use ryo_symbols::Intern;
use ryo_table::Count;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    /// Measuring adapter for screen points and outcomes.
    type Instruments: Instruments;
}

/// Concrete [`Screen`] service holding its injected collaborators and shared pattern memo.
#[derive(Debug)]
pub struct ScreenService<E: ScreenEnv> {
    /// Cost-ordering strategy for witness programs.
    price: E::Price,
    /// Contents-pass strategy.
    clauses: E::Clauses,
    /// Checks-pass strategy.
    witness_run: E::WitnessRun,
    /// Literal comparison compiler.
    compare: E::Compare,
    /// Catalog lookup.
    catalog: E::Catalog,
    /// Relation description lookup.
    description: E::Description,
    /// Measuring adapter.
    instruments: E::Instruments,
    /// Thread-safe per-key memo of compiled regexes and grouped glob lists.
    pattern_memo: PatternMemo,
    /// Monotonic scope counter tagging each prepared `Screens` for the worker 4096-slot cache.
    next_scope: AtomicUsize,
}

impl<E: ScreenEnv> ScreenService<E> {
    /// Receives every collaborator at composition time in the contract's order.
    #[must_use = "Constructing ScreenService has no effect unless Screen methods are called."]
    pub fn new(
        price: E::Price,
        clauses: E::Clauses,
        witness_run: E::WitnessRun,
        compare: E::Compare,
        catalog: E::Catalog,
        description: E::Description,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            price,
            clauses,
            witness_run,
            compare,
            catalog,
            description,
            instruments,
            pattern_memo: PatternMemo::default(),
            next_scope: AtomicUsize::new(1_usize),
        }
    }
}

/// Builds a two-element `rows_in` / `rows_out` count array for instrumentation.
fn io_counts(input: Count, output: Count) -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: ROWS_IN,
            value: CountAmount::from(u64::try_from(usize::from(input)).unwrap_or(u64::MAX)),
        },
        MeasurementCount {
            name: ROWS_OUT,
            value: CountAmount::from(u64::try_from(usize::from(output)).unwrap_or(u64::MAX)),
        },
    ]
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
        let start = self.instruments.enter(SCREEN_PREPARE);
        if admitted.is_empty() {
            let counts = io_counts(Count::from(0_usize), Count::from(0_usize));
            self.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let mut distinct_rules = BTreeSet::new();
        let mut witness_bindings = Vec::new();
        let mut clause_bindings = Vec::new();
        for &rule in admitted {
            if !distinct_rules.insert(rule) {
                continue;
            }
            for &binding in ryo_programs::bind::service::bindings(bound, rule) {
                if ryo_programs::bind::service::reads(bound, binding).is_ok() {
                    witness_bindings.push(AdmittedBinding { rule, binding });
                    clause_bindings.push(ClauseBinding { rule, binding });
                }
            }
        }
        if witness_bindings.is_empty() {
            let counts = io_counts(Count::from(admitted.len()), Count::from(0_usize));
            self.instruments.leave(start, &counts);
            return Screens::empty();
        }

        let live_start = self.instruments.enter(SCREEN_PREPARE_LIVE);
        let compile_target = build_compile_target(target);
        let scope_tag = Count::from(self.next_scope.fetch_add(1_usize, Ordering::Relaxed));
        let compile_ctx = CompileContext {
            programs,
            bound,
            admitted: &witness_bindings,
            target: &compile_target,
            memo: &self.pattern_memo,
            compare: &self.compare,
            catalog: &self.catalog,
            description: &self.description,
            scope_tag,
        };
        let mut compiled = compile_witness_program(&compile_ctx);
        self.instruments.leave(live_start, &[]);

        let proof_start = self.instruments.enter(SCREEN_PREPARE_PROOF);
        self.price.arrange(&mut compiled.program);
        self.instruments.leave(proof_start, &[]);

        let bind_start = self.instruments.enter(SCREEN_PREPARE_BIND_CLAUSES);
        let prepared_clauses = bind_all_clauses(
            programs,
            requirements,
            bound,
            &clause_bindings,
            target,
            words,
        );
        self.instruments.leave(bind_start, &[]);

        let mut tree_needs: FxHashMap<BindingNumber, Box<[TreeNeed]>> = FxHashMap::default();
        for item in &witness_bindings {
            let Ok(reads) = ryo_programs::bind::service::reads(bound, item.binding) else {
                continue;
            };
            let mut merged = BTreeSet::new();
            for &need in &reads.tree {
                let _inserted = merged.insert(need);
            }
            if let Some(extra) = prepared_clauses.extra_tree_needs.get(&item.binding) {
                for &need in extra {
                    let _inserted = merged.insert(need);
                }
            }
            let _old = tree_needs.insert(item.binding, merged.into_iter().collect());
        }

        let counts = io_counts(
            Count::from(admitted.len()),
            Count::from(witness_bindings.len()),
        );
        self.instruments.leave(start, &counts);
        Screens::from(ScreensState {
            program: compiled.program,
            clauses: prepared_clauses.table,
            asked_first: compiled.asked_first,
            tree_needs,
            requirement_programs: prepared_clauses.insertions,
        })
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
        let start = self.instruments.enter(SCREEN_CONTENTS);
        self.clauses
            .contents(screens, bindings, file, scratch, verdicts);
        let surviving = verdicts
            .iter()
            .take(bindings.len())
            .filter(|&&verdict| verdict != Verdict::Skip)
            .count();
        let counts = io_counts(Count::from(bindings.len()), Count::from(surviving));
        self.instruments.leave(start, &counts);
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
        let start = self.instruments.enter(SCREEN_CHECKS);
        self.witness_run
            .checks(screens, bindings, file, scratch, verdicts);
        let surviving = verdicts
            .iter()
            .take(bindings.len())
            .filter(|&&verdict| verdict == Verdict::Run)
            .count();
        let counts = io_counts(Count::from(bindings.len()), Count::from(surviving));
        self.instruments.leave(start, &counts);
    }
}

/// Converts a public [`ScreenTarget`] into the compiler's internal [`CompileTarget`].
fn build_compile_target(target: ScreenTarget<'_>) -> CompileTarget {
    match target {
        ScreenTarget::Unclaimed => CompileTarget {
            offers: FxHashMap::default(),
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
            CompileTarget { offers }
        }
    }
}

impl Screens {
    /// Constructs the zero-binding result directly so any preparation implementation can return it.
    #[must_use = "Return Screens::empty() when no bindings are admitted."]
    pub fn empty() -> Self {
        Self::from(ScreensState {
            program: WitnessProgram::empty(),
            clauses: ClauseTable::default(),
            asked_first: Box::new([]),
            tree_needs: FxHashMap::default(),
            requirement_programs: Count::from(0_usize),
        })
    }

    /// The relations to fill in one provider call before the checks pass runs.
    #[must_use = "Fill these relations ahead of checks when scheduling provider reads."]
    pub fn asked_first(&self) -> &[Relation] {
        &self.as_ref().asked_first
    }

    /// The screen's projection demand to union with the binding's base reads.
    #[must_use = "Union these TreeNeeds with the binding's execution tree demands."]
    pub fn tree_needs(&self, binding: BindingNumber) -> &[TreeNeed] {
        self.as_ref()
            .tree_needs
            .get(&binding)
            .map_or(&[], |list| list)
    }

    /// Number of first requirement insertions performed during this preparation.
    #[must_use = "Read the requirement_programs count into owner preparation counters."]
    pub fn requirement_programs(&self) -> Count {
        self.as_ref().requirement_programs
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
        let _survivors = run_contents_pass(self, bindings, file, scratch, verdicts, &Off);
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
        let _survivors = run_checks_pass(self, bindings, file, scratch, verdicts, &Off);
    }
}
