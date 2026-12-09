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
use crate::screen::concepts::exact::service::{
    ColumnProvenance, ExactRowState, base_exact_row, input_column_kind, propagate_exact_row,
    trace_column_provenance,
};
use crate::screen::concepts::patterns::service::{compile_pattern, pattern_validity};
use crate::screen::concepts::patterns::types::{PatternKey, PatternMemo, PatternValidity};
use rustc_hash::FxHashMap;
use ryo_operators::{BoundSource, Compare, PlanNodeId, PreparedProgram, StepTest, TreeForm};
use ryo_programs::Programs;
use ryo_relations::{Catalog, Description, Expansions, Relation, TreeCoverage, TreeReading};
use ryo_table::CellKind;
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
                    .map_or(Expansions::Included, |item| item.expands);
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
        node: PlanNodeId,
        test: &StepTest,
        source: &BoundSource,
        input_witness: &NodeWitness,
        gate: &mut GateWitness,
        exact_valid: &mut PatternValidity,
    ) {
        let col_kind = input_column_kind(self.plan, source, test.column, self.catalog);
        let provenance = trace_column_provenance(
            self.plan,
            node,
            test.input,
            test.column,
            &self.target.offers,
            self.catalog,
        );
        let symbols = ryo_programs::symbols(self.loaded);
        if col_kind != Some(CellKind::File)
            && provenance == ColumnProvenance::SourceText
            && let Some(literal) = exact_literal_glob(test, symbols)
        {
            let text_dom = self.add_domain(ScreenDomain::Text(literal));
            gate.domain = self.add_domain(ScreenDomain::Both {
                left: gate.domain,
                right: text_dom,
            });
            return;
        }
        let Some(pattern_key) = build_pattern_key(test, symbols) else {
            *exact_valid = PatternValidity::Refused;
            return;
        };
        let can_attach = col_kind == Some(CellKind::File)
            || provenance == ColumnProvenance::SourceText
            || matches!(
                provenance,
                ColumnProvenance::FactColumn { relation, .. }
                    if input_witness.fact_slot.is_some()
                        && self.fact_by_relation.get(&relation) == input_witness.fact_slot.as_ref()
            );
        if !can_attach {
            *exact_valid = PatternValidity::Refused;
            return;
        }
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
            gate.need = self.add_need(ScreenNeed::Both {
                left: gate.need,
                right: invalid,
            });
            return;
        }
        if col_kind == Some(CellKind::File) {
            *exact_valid = PatternValidity::Refused;
            let path_need = self.add_need(ScreenNeed::PathMatches {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            gate.need = self.add_need(ScreenNeed::Both {
                left: gate.need,
                right: path_need,
            });
        } else {
            self.attach_pattern(
                pat_slot,
                provenance,
                input_witness.fact_slot,
                gate,
                exact_valid,
            );
        }
    }

    /// Attaches a compiled non-path pattern onto `(domain, need)` according to column provenance.
    fn attach_pattern(
        &mut self,
        pat_slot: PatternSlot,
        provenance: ColumnProvenance,
        fact_slot: Option<FactSlot>,
        gate: &mut GateWitness,
        exact_valid: &mut PatternValidity,
    ) {
        if let ColumnProvenance::FactColumn { column, .. } = provenance
            && let Some(slot) = fact_slot
        {
            let m_need = self.add_need(ScreenNeed::FactColumnMatches {
                slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            gate.need = self.add_need(ScreenNeed::Both {
                left: gate.need,
                right: m_need,
            });
            let m_dom = self.add_domain(ScreenDomain::FactMatching {
                slot,
                column,
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            gate.domain = self.add_domain(ScreenDomain::Both {
                left: gate.domain,
                right: m_dom,
            });
        } else if provenance == ColumnProvenance::SourceText {
            let m_dom = self.add_domain(ScreenDomain::TextMatching {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            gate.domain = self.add_domain(ScreenDomain::Both {
                left: gate.domain,
                right: m_dom,
            });
            let m_need = self.add_need(ScreenNeed::SyntaxMatches {
                pattern: pat_slot,
                polarity: Polarity::Positive,
            });
            gate.need = self.add_need(ScreenNeed::Both {
                left: gate.need,
                right: m_need,
            });
        } else {
            *exact_valid = PatternValidity::Refused;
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
        let mut gate = combine_gate_witnesses(&mut self.program, &summary.gate, &input_gates);
        let mut exact_valid = PatternValidity::Valid;
        for test in &summary.tests {
            if let (Some(src), Some(input_w)) = (
                sources.get(usize::from(test.input)),
                compiled_inputs.get(usize::from(test.input)),
            ) {
                self.apply_step_test(node, test, src, input_w, &mut gate, &mut exact_valid);
            } else {
                exact_valid = PatternValidity::Refused;
            }
        }
        let GateWitness { domain, mut need } = gate;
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
                && summary.tests.is_empty()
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
