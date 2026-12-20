//! Merging prepared bindings, step-phase classification, and entry publishing.
use super::interface::BindingMergeServicePort;
use super::types::EffectiveCut;
use super::types::GraphReuse;
use super::types::{
    BindingSlot, BindingSlots, EngineSupply, FingerprintHasher, MergedBuild, PublishedEntries,
    PublishedEntry, PublishedTailSplit, StepPhase,
};
use crate::bind::concepts::binding_merge::types::PublishedReads;
use crate::bind::concepts::classification::types::TreePartition;
use crate::bind::concepts::classification::types::{
    BindStepReach, FilledCandidate, PreparedAttempt, PreparedAttempts,
};
use crate::bind::types::{
    BindEntry, BoundEmit, BoundRule, FilledRead, RuleReads, SlicePlanFingerprint, TreeNeed,
};
use crate::load::errors::RuleRefusal;
use crate::load::types::CompactCatalog;
use crate::load::types::CompactPlannedRule;
use crate::load::types::Programs;
use crate::load::types::SharedLoadedPlan;
use core::hash::{Hash as _, Hasher};
use instrumentation::Instruments;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::prepare::types::ColumnSet;
use ryo_operators::prepare::types::Demand;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::prepare::types::PreparedOverview;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleDemands;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::prepare::types::SubjectScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::expansion::types::RelationSource;
use ryo_plan::expansion::types::RuleEmit;
use ryo_plan::lower::types::BindingSlice;
use ryo_plan::lower::types::StepNodes;
use ryo_plan::partition::types::RuleCut;
use ryo_plan::partition::types::RuleSlice;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextCount;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::Count;
use ryo_table::table::types::NameText;
use ryo_table::table::types::TableOrdinal;
use std::collections::HashMap;
use std::sync::Arc;

/// Classify whether a catalog relation is supplied directly by the filesystem engine.
impl From<Relation> for EngineSupply {
    fn from(relation: Relation) -> Self {
        if matches!(
            relation,
            Relation::FilesystemFile
                | Relation::FilesystemExecutable
                | Relation::FilesystemReadFailure
                | Relation::FilesystemLineCount
                | Relation::FilesystemLine
        ) {
            EngineSupply::Filesystem
        } else {
            EngineSupply::LanguageOrCatalog
        }
    }
}

/// Resolve the effective cut for a binding given its selected slice.
impl From<(&CompactPlannedRule, BindingSlice)> for EffectiveCut {
    fn from((planned, slice): (&CompactPlannedRule, BindingSlice)) -> Self {
        Self(match slice {
            BindingSlice::Ordinary => planned.cut.clone(),
            BindingSlice::FileSlice => RuleCut::FileLocal,
        })
    }
}

/// Classify whether a step runs in the file phase under the selected cut and slice.
impl From<(&CompactPlannedRule, &RuleCut, BindingSlice, Count)> for StepPhase {
    fn from(
        (planned, cut, slice, step_index): (&CompactPlannedRule, &RuleCut, BindingSlice, Count),
    ) -> Self {
        let index = usize::from(step_index);
        let scope = match slice {
            BindingSlice::FileSlice => match &planned.slice {
                RuleSlice::Sliced(file_slice) => file_slice
                    .steps
                    .get(index)
                    .copied()
                    .unwrap_or(StepScope::PerFile),
                RuleSlice::Unsliced => planned
                    .scopes
                    .get(index)
                    .copied()
                    .unwrap_or(StepScope::PerFile),
            },
            BindingSlice::Ordinary => match cut {
                RuleCut::ProjectOnly => StepScope::CrossFile,
                RuleCut::FileLocal => planned
                    .scopes
                    .get(index)
                    .copied()
                    .unwrap_or(StepScope::PerFile),
                RuleCut::Split(split) => split
                    .steps
                    .get(index)
                    .or_else(|| planned.scopes.get(index))
                    .copied()
                    .unwrap_or(StepScope::PerFile),
            },
        };
        match scope {
            StepScope::PerFile => StepPhase::File,
            StepScope::CrossFile => StepPhase::Closed,
        }
    }
}

/// Resolve the emit key column numbers from the merged prepared program when keys are written.
fn resolve_emit_keys(
    prepared: &PreparedProgram,
    emit_node: PlanNodeId,
    emit_info: &PlanEmit,
) -> Result<Box<[ColumnNumber]>, RuleRefusal> {
    if emit_info.key.is_empty() {
        return Ok(Box::new([]));
    }
    let shape = PreparedNode::from((prepared, emit_node)).shape;
    if shape.as_ref().is_empty() {
        return Ok(Box::new([]));
    }
    let mut keys = Vec::with_capacity(emit_info.key.len());
    for column in &emit_info.key {
        let number = ColumnNumber::try_from((shape, NameText::from(column.as_ref())))
            .map_err(|_missing| RuleRefusal::NoEngineSchema)?;
        keys.push(number);
    }
    Ok(keys.into_boxed_slice())
}

/// Resolve demands for each filled relation candidate from the prepared merged program,
/// optionally filtering by gate vs tail [`BindStepReach`].
fn resolve_filled_reads(
    prepared: &PreparedProgram,
    dense: RuleOrdinal,
    candidates: &[FilledCandidate],
    target_reach: Option<BindStepReach>,
) -> Box<[FilledRead]> {
    let demands = RuleDemands::from((prepared, dense)).0;
    candidates
        .iter()
        .filter(|candidate| target_reach.is_none_or(|reach| candidate.reach == reach))
        .map(|candidate| {
            let demand = demands
                .iter()
                .find(|entry| entry.input == candidate.input)
                .map_or_else(
                    || Demand::Columns(ColumnSet(Box::new([]))),
                    |entry| entry.demand.clone(),
                );
            FilledRead {
                relation: candidate.relation,
                demand,
            }
        })
        .collect()
}

/// Builds one [`PublishedEntry`] for an attempted binding against the merged prepared program.
fn publish_one_attempt(
    attempt: PreparedAttempt,
    dense_ordinal: RuleOrdinal,
    merged: &Result<Arc<PreparedProgram>, OperatorFault>,
    partial_faults: &HashMap<RuleOrdinal, OperatorFault>,
    nodes: &StepNodes,
) -> PublishedEntry {
    let outcome = match merged {
        Err(global_fault) => Err(RuleRefusal::Operator(global_fault.clone())),
        Ok(program) => {
            if let Some(fault) = partial_faults.get(&dense_ordinal) {
                Err(RuleRefusal::Operator(fault.clone()))
            } else {
                let emit_node = nodes[(attempt.binding, attempt.emit.step)];
                resolve_emit_keys(program, emit_node, &attempt.emit).map(|keys| {
                    let filled =
                        resolve_filled_reads(program, dense_ordinal, &attempt.filled, None);
                    let has_tail_filled = attempt
                        .filled
                        .iter()
                        .any(|cand| cand.reach == BindStepReach::Tail);
                    let tail_split = (has_tail_filled
                        || matches!(attempt.tail_tree_split, TreePartition::Split(_)))
                    .then(|| {
                        let gate_filled = if has_tail_filled {
                            resolve_filled_reads(
                                program,
                                dense_ordinal,
                                &attempt.filled,
                                Some(BindStepReach::Gate),
                            )
                        } else {
                            filled.clone()
                        };
                        let tail_filled = if has_tail_filled {
                            resolve_filled_reads(
                                program,
                                dense_ordinal,
                                &attempt.filled,
                                Some(BindStepReach::Tail),
                            )
                        } else {
                            Box::new([])
                        };
                        let (gate_tree, tail_tree) = match attempt.tail_tree_split {
                            TreePartition::Split(split) => (split.gate_tree, split.tail_tree),
                            TreePartition::GateOnly => {
                                (attempt.tree.clone(), Box::<[TreeNeed]>::from([]))
                            }
                        };
                        PublishedTailSplit {
                            gate_filled,
                            tail_filled,
                            gate_tree,
                            tail_tree,
                        }
                    });
                    (
                        BoundRule {
                            emit: BoundEmit {
                                node: emit_node,
                                subject: attempt.emit.subject_column,
                                key: keys,
                            },
                            cut: attempt.cut,
                            reads: RuleReads {
                                filled,
                                declared: attempt.declared.into_boxed_slice(),
                                tree: attempt.tree,
                                hosted: attempt.hosted.into_boxed_slice(),
                            },
                            crossings: attempt.crossings,
                        },
                        tail_split,
                    )
                })
            }
        }
    };
    match outcome {
        Ok((rule, tail_split)) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Ok(rule),
            },
            tail_split: tail_split.map_or(PublishedReads::GateOnly, PublishedReads::Split),
        },
        Err(refusal) => PublishedEntry {
            entry: BindEntry {
                rule: attempt.rule,
                binding: attempt.binding,
                result: Err(refusal),
            },
            tail_split: PublishedReads::GateOnly,
        },
    }
}

/// Reconcile worker attempts with the shared graph, preserving input order.
#[derive(Debug)]
pub(super) struct BindingMergeService<I> {
    /// Recorder shared with the binding owner.
    instruments: I,
}
impl<I: Instruments> BindingMergeService<I> {
    /// Construct the publisher once per binding service.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> BindingMergeServicePort for BindingMergeService<I> {
    fn publish_entries(
        &self,
        slots: BindingSlots,
        attempts: PreparedAttempts,
        build: &MergedBuild,
    ) -> PublishedEntries {
        self.instruments
            .measure(super::constants::PUBLISH_ENTRIES.into(), || {
                let merged = &build.prepared;
                let nodes = &build.nodes;
                let dense_ordinals: &[RuleOrdinal] = build.as_ref();
                let mut partial_faults: HashMap<RuleOrdinal, OperatorFault> = HashMap::new();
                if let Ok(program) = merged {
                    for fault in PreparedOverview::from(program.as_ref()).refused {
                        let _entry = partial_faults
                            .entry(fault.rule)
                            .or_insert_with(|| fault.fault.clone());
                    }
                }

                let mut attempt_results: Vec<Option<PublishedEntry>> = attempts
                    .0
                    .into_iter()
                    .enumerate()
                    .map(|(dense_index, attempt)| {
                        let dense_ordinal =
                            dense_ordinals.get(dense_index).copied().unwrap_or_else(|| {
                                RuleOrdinal::from(TableOrdinal::from_index(dense_index).0)
                            });
                        Some(publish_one_attempt(
                            attempt,
                            dense_ordinal,
                            merged,
                            &partial_faults,
                            nodes,
                        ))
                    })
                    .collect();

                let mut published = Vec::with_capacity(slots.0.len());
                for slot in slots.0 {
                    let item = match slot {
                        BindingSlot::Refused {
                            rule,
                            binding,
                            refusal,
                        } => PublishedEntry {
                            entry: BindEntry {
                                rule,
                                binding,
                                result: Err(refusal),
                            },
                            tail_split: PublishedReads::GateOnly,
                        },
                        BindingSlot::Attempted {
                            dense,
                            rule,
                            binding,
                        } => attempt_results
                            .get_mut(usize::from(dense))
                            .and_then(Option::take)
                            .unwrap_or(PublishedEntry {
                                entry: BindEntry {
                                    rule,
                                    binding,
                                    result: Err(RuleRefusal::NoEngineSchema),
                                },
                                tail_split: PublishedReads::GateOnly,
                            }),
                    };
                    published.push(item);
                }
                PublishedEntries(published)
            })
    }
}

impl FingerprintHasher {
    /// Starts a new deterministic 128-bit digest state.
    const fn initial() -> Self {
        Self([0xCBF2_9CE4_8422_2325_u64, 0x8422_2325_CBF2_9CE4_u64])
    }

    /// Extracts the finished 128-bit fingerprint.
    const fn finalize(self) -> SlicePlanFingerprint {
        SlicePlanFingerprint(self.0)
    }

    /// Hashes every column name and cell kind of `shape`.
    fn hash_shape(&mut self, shape: &Shape) {
        let cols = shape.as_ref();
        cols.len().hash(self);
        for col in cols {
            col.name.as_ref().hash(self);
            core::mem::discriminant(&col.kind).hash(self);
        }
    }

    /// Hashes a [`RelationSource`] including its inner catalog, hosted, or observation payload.
    fn hash_relation_source(&mut self, source: RelationSource) {
        match source {
            RelationSource::Catalog(rel) => {
                0_u8.hash(self);
                rel.hash(self);
            }
            RelationSource::Declared => 1_u8.hash(self),
            RelationSource::Hosted(num) => {
                2_u8.hash(self);
                num.hash(self);
            }
            RelationSource::Observation(obs) => {
                3_u8.hash(self);
                obs.hash(self);
            }
        }
    }

    /// Hashes a [`RuleEmit`] including step, subject, subject column, and deduplication keys.
    fn hash_rule_emit(&mut self, emit: &RuleEmit) {
        match emit {
            RuleEmit::Unwritten => 0_u8.hash(self),
            RuleEmit::Written(info) => {
                1_u8.hash(self);
                info.step.hash(self);
                info.subject.hash(self);
                info.subject_column.hash(self);
                info.key.len().hash(self);
                for key_col in &info.key {
                    key_col.as_ref().hash(self);
                }
            }
        }
    }

    /// Hashes a [`RuleCut`] including split emit scope, step scopes, and crossing descriptors.
    fn hash_rule_cut(&mut self, cut: &RuleCut) {
        match cut {
            RuleCut::FileLocal => 0_u8.hash(self),
            RuleCut::ProjectOnly => 1_u8.hash(self),
            RuleCut::Split(split) => {
                2_u8.hash(self);
                split.emit.hash(self);
                split.steps.hash(self);
                split.crossing.len().hash(self);
                for crossing in &split.crossing {
                    crossing.step.hash(self);
                    match crossing.subject {
                        SubjectScope::AllRows => 0_u8.hash(self),
                        SubjectScope::AdmittedBy(col) => {
                            1_u8.hash(self);
                            col.hash(self);
                        }
                    }
                    self.hash_shape(&crossing.shape);
                }
            }
        }
    }
}

impl Hasher for FingerprintHasher {
    fn finish(&self) -> u64 {
        self.0[0] ^ self.0[1]
    }

    fn write(&mut self, bytes: &[u8]) {
        const P0: u64 = 0x9E37_79B9_7F4A_7C15_u64;
        const P1: u64 = 0xBF58_476D_1CE4_E5B9_u64;
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.0[0] = (self.0[0] ^ len).wrapping_mul(P0);
        self.0[1] = self.0[1]
            .rotate_left(13_u32)
            .wrapping_add(len)
            .wrapping_mul(P1);
        for &byte in bytes {
            self.0[0] = (self.0[0].rotate_left(7_u32) ^ u64::from(byte)).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(11_u32) ^ u64::from(byte)).wrapping_mul(P1);
        }
    }
}

/// Computes a deterministic 128-bit content fingerprint over `programs` and `compact` for
/// pointer-free `FileSlice` shared-plan cache lookup.
impl From<(&Programs, &CompactCatalog, &SharedLoadedPlan)> for SlicePlanFingerprint {
    fn from((programs, compact, shared): (&Programs, &CompactCatalog, &SharedLoadedPlan)) -> Self {
        let mut hasher = FingerprintHasher::initial();
        let state = programs.0.0.as_ref();
        u32::from(state.absent).hash(&mut hasher);
        let sym_count = u64::from(TextCount::from(&state.symbols));
        sym_count.hash(&mut hasher);
        for raw in 0_u64..sym_count {
            if let Ok(slot) = u32::try_from(raw) {
                let bytes: &[u8] = &state.symbols[TextId::from(slot)];
                bytes.hash(&mut hasher);
            }
        }
        compact.relations.len().hash(&mut hasher);
        for rel in &compact.relations {
            rel.name.as_ref().hash(&mut hasher);
            hasher.hash_relation_source(rel.source);
            hasher.hash_shape(&rel.shape);
        }
        compact.step_pool.len().hash(&mut hasher);
        for call in &compact.step_pool {
            call.hash(&mut hasher);
        }
        for rule in &compact.rules {
            if !shared.rule_bindings.contains_key(&rule.rule) {
                continue;
            }
            rule.rule.hash(&mut hasher);
            rule.step_indices.hash(&mut hasher);
            rule.scopes.hash(&mut hasher);
            hasher.hash_rule_emit(&rule.emit);
            hasher.hash_rule_cut(&rule.cut);
            match &rule.slice {
                RuleSlice::Unsliced => 0_u8.hash(&mut hasher),
                RuleSlice::Sliced(slice) => {
                    1_u8.hash(&mut hasher);
                    slice.steps.hash(&mut hasher);
                }
            }
        }
        hasher.finalize()
    }
}

/// Dense load ordinals for reused graphs. An empty mapping means preparation order.
impl AsRef<[RuleOrdinal]> for MergedBuild {
    fn as_ref(&self) -> &[RuleOrdinal] {
        match &self.reuse {
            GraphReuse::Fresh => &[],
            GraphReuse::Loaded(ids) | GraphReuse::Slice(ids, _) => ids,
        }
    }
}
