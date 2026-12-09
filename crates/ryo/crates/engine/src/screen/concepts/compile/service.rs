//! Step-level witness compiler translating `PreparedProgram` steps into witness domains and needs.

use super::schema::{
    add_domain_inst, add_need_inst, build_fact_entry, build_pattern_key, combine_gate_witnesses,
    exact_literal_glob,
};
use super::types::{
    DOMAIN_ANY, DOMAIN_EMPTY, DomainId, FactAvailability, FactSlot, GateWitness, NEED_ANY,
    NEED_EMPTY, NeedId, PatternSlot, Polarity, ScreenDomain, ScreenNeed, TargetOffer,
    WitnessProgram,
};
use crate::screen::concepts::exact::service::{ExactRowState, base_exact_row, propagate_exact_row};
use crate::screen::concepts::patterns::service::{compile_pattern, pattern_validity};
use crate::screen::concepts::patterns::types::{PatternKey, PatternMemo, PatternValidity};
use rustc_hash::FxHashMap;
use ryo_operators::{BoundSource, Compare, PlanNodeId, PreparedProgram, StepTest, TreeForm};
use ryo_programs::Programs;
use ryo_relations::{Catalog, Description, Expansions, Relation, TreeCoverage, TreeReading};
use ryo_table::{CellKind, ColumnNumber};
use ryo_tree::Presence;

/// Target relation-offer summary passed into the witness compiler.
#[derive(Debug)]
pub(crate) struct CompileTarget {
    /// Offered availability, expansions, and absence per catalog relation.
    pub offers: FxHashMap<Relation, TargetOffer>,
}

/// Compiled node summary combining its node domain, file need, and optional exact row.
#[derive(Clone, Debug)]
pub(crate) struct NodeWitness {
    /// Node domain characterizing surviving tree anchors.
    pub domain: DomainId,
    /// File need that must hold for this step to emit any row.
    pub need: NeedId,
    /// Optional exact row provenance for certificate generation.
    pub exact: Option<ExactRowState>,
    /// Optional fact slot when this step directly reflects a filled relation.
    pub fact_slot: Option<FactSlot>,
}

/// Stateful compiler walking `PreparedProgram` bottom-up without matching `OperatorCall`.
pub(crate) struct WitnessBuilder<'a, C, Cat, Desc> {
    /// Program being built.
    pub program: WitnessProgram,
    /// Loaded programs (provides `FrozenDictionary` spellings).
    pub loaded: &'a Programs,
    /// Merged prepared program.
    pub plan: &'a PreparedProgram,
    /// Target relation offers.
    pub target: &'a CompileTarget,
    /// Shared pattern memo.
    pub memo: &'a PatternMemo,
    /// Injected pattern compiler.
    pub compare: &'a C,
    /// Injected catalog lookup.
    pub catalog: &'a Cat,
    /// Injected relation description lookup.
    pub description: &'a Desc,
    /// Map from catalog `Relation` to `FactSlot`.
    pub fact_by_relation: FxHashMap<Relation, FactSlot>,
    /// Memoized node compilation results by `PlanNodeId`.
    pub nodes: FxHashMap<PlanNodeId, NodeWitness>,
}

impl<C, Cat, Desc> WitnessBuilder<'_, C, Cat, Desc>
where
    C: Compare,
    Cat: Catalog,
    Desc: Description,
{
    /// Interns a node domain instruction, returning its [`DomainId`].
    pub(crate) fn add_domain(&mut self, domain: ScreenDomain) -> DomainId {
        add_domain_inst(&mut self.program, domain)
    }

    /// Interns a file need instruction, returning its [`NeedId`].
    pub(crate) fn add_need(&mut self, need: ScreenNeed) -> NeedId {
        add_need_inst(&mut self.program, need)
    }

    /// Compiles and records a pattern in `WitnessProgram`.
    fn add_pattern(&mut self, key: &PatternKey) -> PatternSlot {
        let compiled = compile_pattern(self.memo, key, self.compare);
        let state = self.program.as_mut();
        let slot = PatternSlot(state.patterns.len());
        state.patterns.push(compiled);
        slot
    }

    /// Ensures a catalog `Relation` has a [`FactSlot`] in `WitnessProgram`.
    fn fact_slot(&mut self, relation: Relation) -> FactSlot {
        if let Some(&existing) = self.fact_by_relation.get(&relation) {
            return existing;
        }
        let offer = self.target.offers.get(&relation).copied();
        let entry = build_fact_entry(relation, offer, self.catalog, self.description);
        let state = self.program.as_mut();
        let slot = FactSlot(state.facts.len());
        state.facts.push(entry);
        let _old = self.fact_by_relation.insert(relation, slot);
        slot
    }

    /// Compiles one `BoundSource` leaf into a [`NodeWitness`].
    fn compile_source(&mut self, source: &BoundSource, shape: &ryo_table::Shape) -> NodeWitness {
        match source {
            BoundSource::Node(target) => self.compile_node(*target),
            BoundSource::Tree { relation, form, .. } => {
                let expands = self
                    .target
                    .offers
                    .get(relation)
                    .map_or(Expansions::Excluded, |item| item.expands);
                let own_tree =
                    self.catalog.covers_own_tree_for(*relation, expands) == TreeCoverage::OwnTree;
                let domain = match (self.catalog.tree_reading(*relation), form) {
                    (TreeReading::Edges, _) | (_, TreeForm::Edges) => {
                        let has_parent = self.add_domain(ScreenDomain::HasParent);
                        let parents = self.add_domain(ScreenDomain::Parents(has_parent));
                        let _children = self.add_domain(ScreenDomain::Children(parents));
                        has_parent
                    }
                    (TreeReading::Nodes | TreeReading::Places, _)
                    | (_, TreeForm::Elements | TreeForm::Places) => DOMAIN_ANY,
                    (TreeReading::TokenLinks | TreeReading::Filled, TreeForm::TokenLinks) => {
                        let slot = self.fact_slot(*relation);
                        self.add_domain(ScreenDomain::Fact { slot, filter: None })
                    }
                };
                let need = self.add_need(ScreenNeed::Some(domain));
                let exact = if own_tree {
                    base_exact_row(source, shape, domain, &self.program)
                } else {
                    None
                };
                NodeWitness {
                    domain,
                    need,
                    exact,
                    fact_slot: None,
                }
            }
            BoundSource::Catalog { relation, .. } => {
                let slot = self.fact_slot(*relation);
                let fact = self.program.as_ref().facts.get(slot.0);
                if fact.is_some_and(|item| {
                    item.available == FactAvailability::Unavailable
                        && item.absent == Presence::Absent
                }) {
                    return NodeWitness {
                        domain: DOMAIN_EMPTY,
                        need: NEED_EMPTY,
                        exact: None,
                        fact_slot: Some(slot),
                    };
                }
                let domain = if fact.is_some_and(|item| item.key_column.is_some()) {
                    self.add_domain(ScreenDomain::Fact { slot, filter: None })
                } else {
                    DOMAIN_ANY
                };
                let need = self.add_need(ScreenNeed::RowExists(slot));
                let exact = base_exact_row(source, shape, domain, &self.program);
                NodeWitness {
                    domain,
                    need,
                    exact,
                    fact_slot: Some(slot),
                }
            }
            BoundSource::Other => NodeWitness {
                domain: DOMAIN_ANY,
                need: NEED_ANY,
                exact: None,
                fact_slot: None,
            },
        }
    }

    /// Applies one static `StepTest` from `StepSummary` onto `(domain, need)`.
    fn apply_step_test(
        &mut self,
        test: &StepTest,
        input_witness: &NodeWitness,
        col_kind: Option<CellKind>,
        domain: &mut DomainId,
        need: &mut NeedId,
        exact_valid: &mut PatternValidity,
    ) {
        let symbols = ryo_programs::load::service::symbols(self.loaded);
        if col_kind != Some(CellKind::File)
            && input_witness.fact_slot.is_none()
            && let Some(literal) = exact_literal_glob(test, symbols)
        {
            let text_dom = self.add_domain(ScreenDomain::Text(literal));
            *domain = self.add_domain(ScreenDomain::Both {
                left: *domain,
                right: text_dom,
            });
            return;
        }
        let Some(pattern_key) = build_pattern_key(test, symbols) else {
            return;
        };
        let pat_slot = self.add_pattern(&pattern_key);
        if self
            .program
            .as_ref()
            .patterns
            .get(pat_slot.0)
            .map_or(PatternValidity::Refused, pattern_validity)
            == PatternValidity::Refused
        {
            *exact_valid = PatternValidity::Refused;
            let invalid = self.add_need(ScreenNeed::InvalidPattern(pat_slot));
            *need = self.add_need(ScreenNeed::Both {
                left: *need,
                right: invalid,
            });
            return;
        }
        self.apply_bound_pattern(pat_slot, test.column, input_witness, col_kind, domain, need);
    }

    /// Attaches a valid bound pattern slot to `(domain, need)` according to column provenance.
    fn apply_bound_pattern(
        &mut self,
        pat_slot: PatternSlot,
        column: ColumnNumber,
        input_witness: &NodeWitness,
        col_kind: Option<CellKind>,
        domain: &mut DomainId,
        need: &mut NeedId,
    ) {
        if col_kind == Some(CellKind::File) {
            let path_need = self.add_need(ScreenNeed::PathMatches {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            *need = self.add_need(ScreenNeed::Both {
                left: *need,
                right: path_need,
            });
        } else if let Some(fact_slot) = input_witness.fact_slot {
            let m_need = self.add_need(ScreenNeed::FactColumnMatches {
                slot: fact_slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            *need = self.add_need(ScreenNeed::Both {
                left: *need,
                right: m_need,
            });
            let m_dom = self.add_domain(ScreenDomain::FactMatching {
                slot: fact_slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            *domain = self.add_domain(ScreenDomain::Both {
                left: *domain,
                right: m_dom,
            });
        } else {
            let m_dom = self.add_domain(ScreenDomain::TextMatching {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            *domain = self.add_domain(ScreenDomain::Both {
                left: *domain,
                right: m_dom,
            });
            let m_need = self.add_need(ScreenNeed::SyntaxMatches {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            *need = self.add_need(ScreenNeed::Both {
                left: *need,
                right: m_need,
            });
        }
    }

    /// Compiles one `PlanNodeId` in the merged `PreparedProgram` bottom-up.
    pub(crate) fn compile_node(&mut self, node: PlanNodeId) -> NodeWitness {
        if let Some(cached) = self.nodes.get(&node) {
            return cached.clone();
        }
        let shape = ryo_operators::prepare::service::shape(self.plan, node);
        let sources = ryo_operators::prepare::service::sources(self.plan, node);
        let summary = ryo_operators::prepare::service::summary(self.plan, node);
        let compiled_inputs: Vec<NodeWitness> = sources
            .iter()
            .map(|src| self.compile_source(src, shape))
            .collect();
        let input_gates: Vec<GateWitness> = compiled_inputs
            .iter()
            .map(|item| GateWitness {
                domain: item.domain,
                need: item.need,
            })
            .collect();
        let GateWitness {
            mut domain,
            mut need,
        } = combine_gate_witnesses(&mut self.program, &summary.gate, &input_gates);
        let mut exact_valid = PatternValidity::Valid;
        let shape_cols = ryo_table::table::service::columns(shape);
        for test in &summary.tests {
            if let Some(input_w) = compiled_inputs.get(usize::from(test.input)) {
                let col_kind = usize::try_from(u32::from(test.column))
                    .map_or(None, |idx| shape_cols.get(idx).map(|col| col.kind));
                self.apply_step_test(
                    test,
                    input_w,
                    col_kind,
                    &mut domain,
                    &mut need,
                    &mut exact_valid,
                );
            }
        }
        if domain != DOMAIN_ANY {
            let some_dom = self.add_need(ScreenNeed::Some(domain));
            need = self.add_need(ScreenNeed::Both {
                left: need,
                right: some_dom,
            });
        }
        let fact_slot = if compiled_inputs.len() == 1_usize {
            compiled_inputs.first().and_then(|item| item.fact_slot)
        } else {
            None
        };
        let input_exact: Vec<Option<ExactRowState>> = compiled_inputs
            .iter()
            .map(|item| item.exact.clone())
            .collect();
        let exact = if exact_valid == PatternValidity::Valid {
            if sources.len() == 1_usize
                && sources
                    .first()
                    .is_some_and(|src| !matches!(src, BoundSource::Node(_)))
            {
                compiled_inputs.first().and_then(|item| item.exact.clone())
            } else {
                propagate_exact_row(self.plan, node, domain, &input_exact)
            }
        } else {
            None
        };
        let witness = NodeWitness {
            domain,
            need,
            exact,
            fact_slot,
        };
        let _old = self.nodes.insert(node, witness.clone());
        witness
    }
}
