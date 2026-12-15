//! Partitioning service. decides each rule's file/cross-file cut, crossings, and file slice.
use super::interface::PartitionServicePort;
use crate::expansion::service as expansion;
use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::lower::types::RuleEmit;
use crate::partition::concepts::anchors::interface::AnchorsServicePort;
use crate::partition::concepts::anchors::service as anchors;
use crate::partition::concepts::anchors::types::{
    AnchorMode, HeldRead, HeldShape, ScopeOnly, UnslicedHost,
};
use crate::partition::concepts::columns::service as columns;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::crossings::interface::CrossingsServicePort;
use crate::partition::concepts::locality::interface::LocalityServicePort;
use crate::partition::constants::FILE_SUBJECT;
use crate::partition::types::{
    BaseUse, FileSlice, KeyBytes, KeyStorage, PartitionedRule, PartitionedRuleData, RuleCut,
    RuleSlice,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{OperatorCall, RuleOrdinal, StepNumber, StepScope};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellKind, NameText};

/// Concrete [`PartitionServicePort`] service deciding cuts and slices from expanded [`Steps`].
#[derive(Debug)]
pub(super) struct PartitionService<I, Policy, Relations, Cuts> {
    /// Classify ordinary step locality and convert it to worker scopes.
    locality: Policy,
    /// Identify project relations held for possible file slicing.
    relations: Relations,
    /// Determine the cut and the dependencies that cross the file boundary.
    cuts: Cuts,
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<
    I: Instruments,
    Policy: LocalityServicePort,
    Relations: AnchorsServicePort,
    Cuts: CrossingsServicePort,
> PartitionService<I, Policy, Relations, Cuts>
{
    /// Bind the supplied recorder and direct collaborators.
    pub(super) const fn new(
        instruments: I,
        locality: Policy,
        relations: Relations,
        cuts: Cuts,
    ) -> Self {
        Self {
            locality,
            relations,
            cuts,
            instruments,
        }
    }

    /// Compute the full [`PartitionedRule`] for one rule over expanded steps.
    fn partition_rule(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let held = self.relations.project_catalog_relations(steps);
        let ordinary = self.locality.classify_scopes(steps, rule);
        let slice = self.compute_file_slice(steps, rule, &held);
        let cut = self
            .cuts
            .compute_rule_cut(steps, rule, &ordinary.local, &ordinary.scopes);
        partitioned_rule(cut, slice, ordinary.scopes)
    }

    /// Compute whether the rule's held project relations can be sliced per file.
    fn compute_file_slice(&self, steps: &Steps, rule: RuleOrdinal, held: &[Relation]) -> RuleSlice {
        if held.is_empty()
            || anchors::all_bases_scope_only(steps) == ScopeOnly::Yes
            || all_held_are_file_keyed(steps, held) != HeldShape::FileKeyed
        {
            return RuleSlice::Unsliced;
        }
        let RuleEmit::Written(written_emit) = expansion::emit(steps, rule) else {
            return RuleSlice::Unsliced;
        };
        if NameText::from(written_emit.subject.as_ref()) != FILE_SUBJECT {
            return RuleSlice::Unsliced;
        }
        let exact = self
            .locality
            .compute_local_steps(steps, rule, AnchorMode::Sliced, held);
        if columns::locality_at(&exact, written_emit.step) != Locality::Local
            || anchors::has_unsliced_host(steps, &exact) == UnslicedHost::Present
        {
            return RuleSlice::Unsliced;
        }
        if rank_reads_held(steps, held) == HeldRead::ReadsHeld {
            return RuleSlice::Unsliced;
        }
        let sliced_scopes = exact
            .iter()
            .map(|&loc| match loc {
                Locality::Local => StepScope::PerFile,
                Locality::Wide => StepScope::CrossFile,
            })
            .collect();
        RuleSlice::Sliced(FileSlice {
            relations: held.to_vec(),
            steps: sliced_scopes,
        })
    }
}

/// Construct a [`PartitionedRule`] from its cut, slice, and per-step ordinary scopes.
#[must_use = "Constructing PartitionedRule has no effect unless returned from PartitionServicePort::cut."]
pub fn partitioned_rule(cut: RuleCut, slice: RuleSlice, scopes: Vec<StepScope>) -> PartitionedRule {
    PartitionedRule::from(PartitionedRuleData { cut, slice, scopes })
}

/// Borrow the bytes of a [`KeyBytes`] for interning at load time.
#[must_use = "Inspecting key bytes without using them has no effect."]
pub fn bytes(key: &KeyBytes) -> TextBytes<'_> {
    TextBytes::from(key.as_ref().as_ref())
}

impl<'a> From<TextBytes<'a>> for KeyBytes {
    fn from(value: TextBytes<'a>) -> Self {
        let raw: &[u8] = value.into();
        Self::from(KeyStorage::from(Box::from(raw)))
    }
}

impl<
    I: Instruments,
    Policy: LocalityServicePort,
    Relations: AnchorsServicePort,
    Cuts: CrossingsServicePort,
> PartitionServicePort for PartitionService<I, Policy, Relations, Cuts>
{
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let start = self.instruments.enter(PlanPoint::Partition.into());
        let answer = self.partition_rule(steps, rule);
        let crossing_count = match &answer.as_ref().cut {
            RuleCut::FileLocal | RuleCut::ProjectOnly => 0_usize,
            RuleCut::Split(cut) => cut.crossing.len(),
        };
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PlanCount::RowsIn.into(),
                    value: u64::try_from(expansion::calls(steps).len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: PlanCount::RowsOut.into(),
                    value: u64::try_from(crossing_count).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        answer
    }
}

/// Verify every held project relation has exactly one File column and no Node or Span column.
fn all_held_are_file_keyed(steps: &Steps, held: &[Relation]) -> HeldShape {
    for &relation in held {
        let Some(place) = (0..expansion::calls(steps).len()).find(|&idx| {
            expansion::bases(steps, StepNumber::from(idx))
                .iter()
                .any(|base| {
                    matches!(
                        base,
                        BaseUse::Catalog {
                            relation: candidate,
                            ..
                        } if *candidate == relation
                    )
                })
        }) else {
            return HeldShape::Unsliceable;
        };
        let step_shape = expansion::shape(steps, StepNumber::from(place));
        let cols = columns::shape_columns(step_shape);
        let file_count = cols.iter().filter(|col| col.kind == CellKind::File).count();
        let has_tree_cell = cols
            .iter()
            .any(|col| matches!(col.kind, CellKind::Node | CellKind::Span));
        if file_count != 1 || has_tree_cell {
            return HeldShape::Unsliceable;
        }
    }
    HeldShape::FileKeyed
}

/// Report whether any `rank` step transitively consumes one of the sliced project relations.
fn rank_reads_held(steps: &Steps, held: &[Relation]) -> HeldRead {
    let mut reads_slice: Vec<HeldRead> = Vec::with_capacity(expansion::calls(steps).len());
    for (place, call) in expansion::calls(steps).iter().enumerate() {
        let step_num = StepNumber::from(place);
        let direct = expansion::bases(steps, step_num).iter().any(|base| {
            matches!(
                base,
                BaseUse::Catalog { relation, .. } if held.contains(relation)
            )
        });
        let indirect = columns::step_inputs_of(steps, step_num).iter().any(|&src| {
            reads_slice
                .get(usize::from(src))
                .copied()
                .unwrap_or(HeldRead::Independent)
                == HeldRead::ReadsHeld
        });
        let status = if direct || indirect {
            HeldRead::ReadsHeld
        } else {
            HeldRead::Independent
        };
        if status == HeldRead::ReadsHeld && matches!(call, OperatorCall::Rank(_)) {
            return HeldRead::ReadsHeld;
        }
        reads_slice.push(status);
    }
    HeldRead::Independent
}
