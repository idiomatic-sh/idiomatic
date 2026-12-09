//! Inherent operations on [`WitnessProgram`]: empty construction, arrangement, and fact-slot scan.

use super::types::{
    DOMAIN_ANY, DOMAIN_EMPTY, DomainId, ExactEligibility, FactAvailability, FactSlot, GateWitness,
    NEED_ANY, NEED_EMPTY, NeedId, ScreenDomain, ScreenNeed, SyntaxOnlyFlag, TargetOffer,
    WitnessFact, WitnessProgram, WitnessProgramState,
};
use crate::screen::concepts::compact::service::compact_and_optimize;
use crate::screen::concepts::cost::schema::schedule_program;
use crate::screen::concepts::cost::types::WitnessFamily;
use crate::screen::concepts::patterns::types::{PatternKey, PatternText};
use rustc_hash::FxHashMap;
use ryo_operators::{Function, Gate, LiteralText, StepTest};
use ryo_relations::{Catalog, Class, Description, FactForm, FilledKey, Relation, RowScope};
use ryo_symbols::{FrozenDictionary, Lookup as _};
use ryo_table::{ColumnNumber, Count};
use ryo_tree::Presence;

impl WitnessProgram {
    /// Constructs an empty witness program containing only canonical `Any` and `Empty` slots.
    #[must_use = "Use the empty WitnessProgram when no rules are admitted."]
    pub(crate) fn empty() -> Self {
        Self::from(WitnessProgramState {
            domains: vec![ScreenDomain::Any, ScreenDomain::Empty],
            needs: vec![ScreenNeed::Any, ScreenNeed::Empty],
            facts: Vec::new(),
            patterns: Vec::new(),
            roots: Vec::new(),
            exact: Vec::new(),
            edges: vec![None, None],
            syntax_only: vec![SyntaxOnlyFlag::SyntaxOnly, SyntaxOnlyFlag::SyntaxOnly],
            by_binding: FxHashMap::default(),
            scope_tag: Count::from(0_usize),
        })
    }

    /// Orders tests by family cost, visiting exact outputs first, then roots, compacting and grouping.
    pub fn arrange_by(&mut self, price: impl Fn(WitnessFamily) -> Count) {
        let state = self.as_mut();
        let need_costs = schedule_program(state, price);
        compact_and_optimize(state, &need_costs);
    }

    /// Collects every `FactSlot` referenced by `domain` into `slots` (sorted and deduplicated).
    pub(crate) fn collect_fact_slots(&self, domain: DomainId, slots: &mut Vec<FactSlot>) {
        let mut stack = vec![domain];
        while let Some(current) = stack.pop() {
            match self.as_ref().domains.get(current.0) {
                Some(ScreenDomain::Fact { slot, .. } | ScreenDomain::FactMatching { slot, .. }) => {
                    slots.push(*slot);
                }
                Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                    stack.extend([*left, *right]);
                }
                Some(ScreenDomain::Parents(inner) | ScreenDomain::Children(inner)) => {
                    stack.push(*inner);
                }
                Some(
                    ScreenDomain::Any
                    | ScreenDomain::Empty
                    | ScreenDomain::HasParent
                    | ScreenDomain::Kind(_)
                    | ScreenDomain::Text(_)
                    | ScreenDomain::TextMatching { .. },
                )
                | None => {}
            }
        }
        slots.sort_unstable();
        slots.dedup();
    }
}

/// Simplifies and interns one node domain instruction inside `program`.
pub(crate) fn add_domain_inst(program: &mut WitnessProgram, domain: ScreenDomain) -> DomainId {
    match domain {
        ScreenDomain::Any => return DOMAIN_ANY,
        ScreenDomain::Empty => return DOMAIN_EMPTY,
        ScreenDomain::Both { left, right } if left == DOMAIN_EMPTY || right == DOMAIN_EMPTY => {
            return DOMAIN_EMPTY;
        }
        ScreenDomain::Both { left, right } if left == DOMAIN_ANY || left == right => {
            return right;
        }
        ScreenDomain::Both { left, right } if right == DOMAIN_ANY => return left,
        ScreenDomain::Either { left, right } if left == DOMAIN_EMPTY || left == right => {
            return right;
        }
        ScreenDomain::Either { left, right } if right == DOMAIN_EMPTY => return left,
        ScreenDomain::HasParent
        | ScreenDomain::Kind(_)
        | ScreenDomain::Text(_)
        | ScreenDomain::TextMatching { .. }
        | ScreenDomain::Fact { .. }
        | ScreenDomain::FactMatching { .. }
        | ScreenDomain::Both { .. }
        | ScreenDomain::Either { .. }
        | ScreenDomain::Parents(_)
        | ScreenDomain::Children(_) => {}
    }
    let state = program.as_mut();
    let id = DomainId(state.domains.len());
    state.domains.push(domain);
    id
}

/// Simplifies and interns one file need instruction inside `program`.
pub(crate) fn add_need_inst(program: &mut WitnessProgram, need: ScreenNeed) -> NeedId {
    match need {
        ScreenNeed::Any => return NEED_ANY,
        ScreenNeed::Empty => return NEED_EMPTY,
        ScreenNeed::Some(domain) if domain == DOMAIN_ANY => return NEED_ANY,
        ScreenNeed::Some(domain) if domain == DOMAIN_EMPTY => return NEED_EMPTY,
        ScreenNeed::Both { left, right } if left == NEED_EMPTY || right == NEED_EMPTY => {
            return NEED_EMPTY;
        }
        ScreenNeed::Both { left, right } if left == NEED_ANY || left == right => return right,
        ScreenNeed::Both { left, right } if right == NEED_ANY => return left,
        ScreenNeed::Either { left, right } if left == NEED_ANY || right == NEED_ANY => {
            return NEED_ANY;
        }
        ScreenNeed::Either { left, right } if left == NEED_EMPTY || left == right => {
            return right;
        }
        ScreenNeed::Either { left, right } if right == NEED_EMPTY => return left,
        ScreenNeed::Some(_)
        | ScreenNeed::Both { .. }
        | ScreenNeed::Either { .. }
        | ScreenNeed::Terms { .. }
        | ScreenNeed::PathMatches { .. }
        | ScreenNeed::SyntaxMatches { .. }
        | ScreenNeed::RowExists(_)
        | ScreenNeed::FactColumnMatches { .. }
        | ScreenNeed::InvalidPattern(_) => {}
    }
    let state = program.as_mut();
    let id = NeedId(state.needs.len());
    state.needs.push(need);
    id
}

/// Builds the [`WitnessFact`] descriptor for `relation` using catalog and target metadata.
#[must_use = "Push the constructed WitnessFact into WitnessProgramState::facts."]
pub(crate) fn build_fact_entry<Cat, Desc>(
    relation: Relation,
    offer: Option<TargetOffer>,
    catalog: &Cat,
    description: &Desc,
) -> WitnessFact
where
    Cat: Catalog,
    Desc: Description,
{
    let available = offer.map_or(FactAvailability::Available, |item| item.available);
    let absent = offer.map_or(Presence::Present, |item| item.absent);
    let scope = catalog.scope_of(relation);
    let family = if scope == RowScope::Project {
        WitnessFamily::Project
    } else if description.class_of(relation) == Class::Engine {
        WitnessFamily::Row
    } else {
        WitnessFamily::Fact
    };
    let form = catalog.fact_form(relation);
    let key_column = match form {
        FactForm::Filled {
            key: FilledKey::Unique(col) | FilledKey::Many(col),
            ..
        } => catalog
            .columns(relation)
            .iter()
            .position(|&candidate| candidate == col)
            .and_then(|pos| match u32::try_from(pos) {
                Ok(val) => Some(ColumnNumber::from(val)),
                Err(_) => None,
            }),
        FactForm::Filled {
            key: FilledKey::Whole,
            ..
        }
        | FactForm::NodeTable(_) => None,
    };
    let exact = if matches!(
        form,
        FactForm::Filled {
            key: FilledKey::Unique(_),
            ..
        }
    ) && scope == RowScope::File
        && available == FactAvailability::Available
    {
        ExactEligibility::Eligible
    } else {
        ExactEligibility::Ineligible
    };
    WitnessFact {
        relation,
        family,
        key_column,
        available,
        absent,
        exact,
    }
}

/// Combines upstream `(domain, need)` pairs according to `Gate`.
pub(crate) fn combine_gate_witnesses(
    program: &mut WitnessProgram,
    gate: &Gate,
    inputs: &[GateWitness],
) -> GateWitness {
    match gate {
        Gate::Always => GateWitness {
            domain: DOMAIN_ANY,
            need: NEED_ANY,
        },
        Gate::AllOf(required) => {
            let mut acc_need = NEED_ANY;
            let mut acc_dom = DOMAIN_ANY;
            let mut first = true;
            for &input_num in &required.0 {
                if let Some(item) = inputs.get(usize::from(input_num)) {
                    acc_need = add_need_inst(
                        program,
                        ScreenNeed::Both {
                            left: acc_need,
                            right: item.need,
                        },
                    );
                    if first {
                        acc_dom = item.domain;
                        first = false;
                    } else if acc_dom != item.domain {
                        acc_dom = DOMAIN_ANY;
                    } else {
                        // Equal domains stay narrowed.
                    }
                }
            }
            GateWitness {
                domain: acc_dom,
                need: acc_need,
            }
        }
        Gate::AnyOf(branches) => {
            let mut acc_need = NEED_EMPTY;
            let mut acc_dom = DOMAIN_EMPTY;
            for &input_num in &branches.0 {
                if let Some(item) = inputs.get(usize::from(input_num)) {
                    acc_need = add_need_inst(
                        program,
                        ScreenNeed::Either {
                            left: acc_need,
                            right: item.need,
                        },
                    );
                    acc_dom = add_domain_inst(
                        program,
                        ScreenDomain::Either {
                            left: acc_dom,
                            right: item.domain,
                        },
                    );
                }
            }
            GateWitness {
                domain: acc_dom,
                need: acc_need,
            }
        }
    }
}

/// Returns the exact literal spelling when `test` is a single wildcard-free glob.
#[must_use = "Use the returned PatternText for a direct ScreenDomain::Text literal filter."]
pub(crate) fn exact_literal_glob(
    test: &StepTest,
    symbols: &FrozenDictionary,
) -> Option<PatternText> {
    if test.function != Function::GlobAny || test.literals.len() != 1_usize {
        return None;
    }
    let word = *test.literals.first()?;
    let raw: &[u8] = symbols.text(word).into();
    if raw
        .iter()
        .any(|&byte| matches!(byte, b'*' | b'?' | b'[' | b']' | b'{' | b'}' | b'\\'))
    {
        return None;
    }
    Some(PatternText(
        String::from_utf8_lossy(raw).into_owned().into_boxed_str(),
    ))
}

/// Extracts a [`PatternKey`] from a static `StepTest` when it uses glob or regex matching.
#[must_use = "Compile the returned PatternKey into the WitnessProgram pattern table."]
pub(crate) fn build_pattern_key(test: &StepTest, symbols: &FrozenDictionary) -> Option<PatternKey> {
    match test.function {
        Function::GlobAny => {
            let mut globs = Vec::with_capacity(test.literals.len());
            for &word in &test.literals {
                let raw: &[u8] = symbols.text(word).into();
                globs.push(LiteralText::from(String::from_utf8_lossy(raw).into_owned()));
            }
            if globs.is_empty() {
                None
            } else {
                Some(PatternKey::Globs(globs.into_boxed_slice()))
            }
        }
        Function::Matches => {
            let first = *test.literals.first()?;
            let raw: &[u8] = symbols.text(first).into();
            Some(PatternKey::Regex(PatternText(
                String::from_utf8_lossy(raw).into_owned().into_boxed_str(),
            )))
        }
        Function::StartsWith
        | Function::EndsWith
        | Function::Camel
        | Function::Concat
        | Function::FloatTextGreaterOrEqual
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::NaturalLess
        | Function::NumericGreaterOrEqual
        | Function::Pascal
        | Function::Snake => None,
    }
}
