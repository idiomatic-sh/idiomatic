//! Rule-group loading service, `Programs` constructor, and read-only selectors.

use super::constants::{
    ACCEPTED, BIND_POINT_NAME, BIND_RULE_POINT_NAME, LOAD_ASSEMBLE_POINT_NAME,
    LOAD_LOWER_POINT_NAME, LOAD_PARSE_POINT_NAME, LOAD_POINT_NAME, REFUSED, ROWS_IN, ROWS_OUT,
};
use super::interface::Load;
use super::types::{
    Admission, AdmittedRule, LoadEntry, LoadRequest, LoadedRules, PlanLocation, ProgramBase,
    Programs, ProgramsPoint, ProgramsState, RuleCoverage, RuleRefusal, SharedPrograms,
};
use crate::load::concepts::assembly::service::assemble_load;
use crate::load::concepts::assembly::types::OwnPlanBuild;
use crate::load::concepts::catalog_parse::service::{merge_declared_shapes, parse_packs};
use instrumentation::{CountAmount, Instruments, MeasurementCount, PointName, point_literal};
use ryo_operators::{HostedNumber, Prepare, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingSlice, Lower, LowerRequest, Plan, PlanEmit, PlannedRule, RuleCut, RuleEmit};
use ryo_relations::{KindVocabularies, Terms};
use ryo_ryoql::Parse;
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Collaborator environment injected into [`LoadService`].
pub trait LoadEnv: Send + Sync {
    /// RyoQL's parser: each catalog parsed once, each pack's rules parsed.
    type Parse: Parse;
    /// Plan's lowering, called once per load over every pack.
    type Lower: Lower;
    /// Operators' prepare, which prepares each rule's own plan once at load.
    type Prepare: Prepare + Send + Sync;
    /// The declared terms used to seed ordinary public words.
    type Terms: Terms + Send + Sync;
    /// The measuring adapter.
    type Instruments: Instruments;
}

/// Concrete [`Load`] service holding its injected collaborators.
#[derive(Debug)]
pub struct LoadService<E: LoadEnv> {
    /// Parser collaborator.
    parse: E::Parse,
    /// Lowering collaborator.
    lower: E::Lower,
    /// Preparation collaborator.
    prepare: E::Prepare,
    /// Declared terms collaborator.
    terms: E::Terms,
    /// Measuring adapter.
    instruments: E::Instruments,
}

impl<E: LoadEnv> LoadService<E> {
    /// Receives the dependencies used to parse, lower, prepare, seed, and measure a load.
    #[must_use = "Constructing LoadService has no effect unless Load::load is called."]
    pub fn new(
        parse: E::Parse,
        lower: E::Lower,
        prepare: E::Prepare,
        terms: E::Terms,
        instruments: E::Instruments,
    ) -> Self {
        Self {
            parse,
            lower,
            prepare,
            terms,
            instruments,
        }
    }
}

/// Borrowed catalog plan and planned rule resolved for an original load ordinal.
pub(crate) struct PlannedEntry<'a> {
    /// Owning catalog plan.
    pub plan: &'a Plan,
    /// Planned rule inside `plan`.
    pub rule: &'a PlannedRule,
}

/// Build `rows_in` and `rows_out` measurement counts.
fn row_counts(input: Count, output: Count) -> [MeasurementCount; 2] {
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

impl From<ProgramsPoint> for PointName {
    fn from(point: ProgramsPoint) -> Self {
        match point {
            ProgramsPoint::Load => point_literal(LOAD_POINT_NAME),
            ProgramsPoint::LoadParse => point_literal(LOAD_PARSE_POINT_NAME),
            ProgramsPoint::LoadLower => point_literal(LOAD_LOWER_POINT_NAME),
            ProgramsPoint::LoadAssemble => point_literal(LOAD_ASSEMBLE_POINT_NAME),
            ProgramsPoint::Bind => point_literal(BIND_POINT_NAME),
            ProgramsPoint::BindRule => point_literal(BIND_RULE_POINT_NAME),
        }
    }
}

impl<E: LoadEnv> Load for LoadService<E> {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let load_start = self.instruments.enter(ProgramsPoint::Load.into());
        let total_rules: usize = request.packs.iter().map(|pack| pack.rules.len()).sum();

        let parse_start = self.instruments.enter(ProgramsPoint::LoadParse.into());
        let parsed = parse_packs(&request, &|modules| self.parse.modules(modules), &|texts| {
            self.parse.rules(texts)
        });
        self.instruments.leave(
            parse_start,
            &row_counts(Count::from(total_rules), parsed.parsed_count),
        );

        let declared = merge_declared_shapes(request.languages);
        let kinds = KindVocabularies(
            request
                .languages
                .iter()
                .map(|language| language.vocabulary.clone())
                .collect(),
        );

        let lower_start = self.instruments.enter(ProgramsPoint::LoadLower.into());
        let pack_count = Count::from(parsed.packs.len());
        let plan = if parsed.packs.is_empty() {
            Plan {
                relations: Vec::new(),
                rules: Vec::new(),
                unplanned: Vec::new(),
                indices: HashMap::new(),
            }
        } else {
            self.lower.lower(LowerRequest {
                packs: &parsed.packs,
                hosted: request.hosted,
                declared: &declared,
                kinds: &kinds,
            })
        };
        let planned_count = Count::from(plan.rules.len());
        self.instruments
            .leave(lower_start, &row_counts(pack_count, planned_count));

        let assemble_start = self.instruments.enter(ProgramsPoint::LoadAssemble.into());
        let assembled = assemble_load(
            plan,
            &parsed,
            request.hosted,
            self.terms.declared_terms(),
            &|plan_data, worker, dictionary| {
                self.lower
                    .logical(plan_data, std::slice::from_ref(worker), |logical, nodes| {
                        let prepared = self.prepare.prepare(logical, &[], dictionary);
                        OwnPlanBuild { prepared, nodes }
                    })
            },
        );
        for entry in &assembled.entries {
            let label = if entry.result.is_ok() {
                ACCEPTED
            } else {
                REFUSED
            };
            self.instruments
                .outcome(ProgramsPoint::LoadAssemble.into(), label);
        }
        let built = programs(
            assembled.symbols,
            assembled.absent,
            assembled.catalogs,
            assembled.entries,
        );
        let accepted_count = Count::from(built.as_ref().admitted.len());
        let loaded = LoadedRules {
            programs: built,
            refused: assembled.refused,
        };
        self.instruments
            .leave(assemble_start, &row_counts(planned_count, accepted_count));

        self.instruments.leave(
            load_start,
            &row_counts(Count::from(total_rules), accepted_count),
        );
        loaded
    }
}

/// Owns the seed, its reserved absent word, lowered catalogs, and ordered rule outcomes.
#[must_use = "Keep the constructed Programs value to read prepared rules and pass it to Bind::bind."]
pub fn programs(
    symbols: FrozenDictionary,
    absent: TextId,
    catalogs: Vec<Plan>,
    rules: Vec<LoadEntry>,
) -> Programs {
    let mut refusals = BTreeMap::new();
    let mut admitted_index = BTreeMap::new();
    let mut admitted = Vec::new();
    let mut emit_index = BTreeMap::new();
    let mut emits = Vec::new();
    let mut ordinary_coverage = BTreeMap::new();
    let mut slice_coverage = BTreeMap::new();
    let mut coverages = Vec::new();
    let mut plan_index = BTreeMap::new();

    for (catalog_pos, catalog) in catalogs.iter().enumerate() {
        for (rule_pos, planned) in catalog.rules.iter().enumerate() {
            let _prev = plan_index.insert(
                planned.rule,
                PlanLocation {
                    catalog: Count::from(catalog_pos),
                    planned: Count::from(rule_pos),
                },
            );
            if let RuleEmit::Written(emit_info) = &planned.emit {
                let pos = Count::from(emits.len());
                emits.push(emit_info.clone());
                let _prev_emit = emit_index.insert(planned.rule, pos);
            }
        }
    }

    for entry in rules {
        match entry.result {
            Ok(mut admitted_rule) => {
                for (slice, rule_coverage) in admitted_rule.coverage.drain(..) {
                    let cov_pos = Count::from(coverages.len());
                    coverages.push(rule_coverage);
                    match slice {
                        BindingSlice::Ordinary => {
                            let _prev = ordinary_coverage.insert(entry.rule, cov_pos);
                        }
                        BindingSlice::FileSlice => {
                            let _prev = slice_coverage.insert(entry.rule, cov_pos);
                        }
                    }
                }
                let pos = Count::from(admitted.len());
                admitted.push(admitted_rule);
                let _prev = admitted_index.insert(entry.rule, pos);
            }
            Err(refusal) => {
                let _prev = refusals.insert(entry.rule, refusal);
            }
        }
    }

    Programs::from(SharedPrograms(Arc::new(ProgramsState {
        symbols,
        absent,
        catalogs,
        refusals,
        admitted_index,
        admitted,
        emit_index,
        emits,
        ordinary_coverage,
        slice_coverage,
        coverages,
        plan_index,
    })))
}

/// Borrow the planned rule and its owning catalog plan for an original load ordinal.
pub(crate) fn planned_rule(programs: &Programs, rule: RuleOrdinal) -> Option<PlannedEntry<'_>> {
    let state = programs.as_ref();
    let location = state.plan_index.get(&rule)?;
    let catalog = state.catalogs.get(usize::from(location.catalog))?;
    let planned = catalog.rules.get(usize::from(location.planned))?;
    Some(PlannedEntry {
        plan: catalog,
        rule: planned,
    })
}

/// Borrow any load-time refusal recorded for an original load ordinal.
pub(crate) fn load_refusal(programs: &Programs, rule: RuleOrdinal) -> Option<&RuleRefusal> {
    programs.as_ref().refusals.get(&rule)
}

/// Borrow the admitted rule data for an admitted ordinal.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
fn admitted_rule(programs: &Programs, rule: RuleOrdinal) -> &AdmittedRule {
    let state = programs.as_ref();
    let position = std::ops::Index::index(&state.admitted_index, &rule);
    std::ops::Index::index(&state.admitted, usize::from(*position))
}

/// Lends the frozen load dictionary that workers seed from.
#[must_use = "Seed worker dictionaries or resolve interned words from this FrozenDictionary."]
pub fn symbols(programs: &Programs) -> &FrozenDictionary {
    &programs.as_ref().symbols
}

/// Returns the reserved absent word preserved in every worker seed.
#[must_use = "Use the absent TextId as the reserved NULL sentinel during evaluation."]
pub fn absent_word(programs: &Programs) -> TextId {
    programs.as_ref().absent
}

/// Lends the rule's own prepared graph prepared against the load dictionary.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Borrow the PreparedProgram to evaluate or inspect this rule's own plan."]
pub fn plan(programs: &Programs, rule: RuleOrdinal) -> &PreparedProgram {
    &admitted_rule(programs, rule).plan
}

/// Lends the rule's lowered base occurrences for closed execution to select relations and seed inputs.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Inspect the returned ProgramBase slice to seed closed-phase base nodes."]
pub fn bases(programs: &Programs, rule: RuleOrdinal) -> &[ProgramBase] {
    &admitted_rule(programs, rule).bases
}

/// Lends the rule's referenced host declaration indices.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Inspect the referenced HostedNumber slice to attach caller tables."]
pub fn hosted(programs: &Programs, rule: RuleOrdinal) -> &[HostedNumber] {
    &admitted_rule(programs, rule).hosted
}

/// Lends the rule's load-time admission flags.
///
/// # Panics
///
/// Panics if `rule` was not admitted in `programs`.
#[must_use = "Use the returned Admission flags to select the execution path."]
pub fn admission(programs: &Programs, rule: RuleOrdinal) -> &Admission {
    &admitted_rule(programs, rule).admission
}

/// Lends the rule's coverage for the selected binding slice.
///
/// # Panics
///
/// Panics if `rule` has no coverage recorded for `slice`.
#[must_use = "Inspect the RuleCoverage to evaluate reachability and negative dependencies."]
pub fn coverage(programs: &Programs, rule: RuleOrdinal, slice: BindingSlice) -> &RuleCoverage {
    let state = programs.as_ref();
    let table = match slice {
        BindingSlice::Ordinary => &state.ordinary_coverage,
        BindingSlice::FileSlice => &state.slice_coverage,
    };
    let position = std::ops::Index::index(table, &rule);
    std::ops::Index::index(&state.coverages, usize::from(*position))
}

/// Lends the rule's emit descriptor from its lowered plan.
///
/// # Panics
///
/// Panics if `rule` has no written emit descriptor in `programs`.
#[must_use = "Inspect the PlanEmit descriptor to map findings."]
pub fn emit(programs: &Programs, rule: RuleOrdinal) -> &PlanEmit {
    let state = programs.as_ref();
    let position = std::ops::Index::index(&state.emit_index, &rule);
    std::ops::Index::index(&state.emits, usize::from(*position))
}

/// Lends the rule's original lowered cut.
///
/// # Panics
///
/// Panics if `rule` is not present in `programs`.
#[must_use = "Inspect the RuleCut to partition file and closed work."]
pub fn cut(programs: &Programs, rule: RuleOrdinal) -> &RuleCut {
    let state = programs.as_ref();
    let location = std::ops::Index::index(&state.plan_index, &rule);
    let catalog = std::ops::Index::index(&state.catalogs, usize::from(location.catalog));
    let planned = std::ops::Index::index(&catalog.rules, usize::from(location.planned));
    &planned.cut
}
