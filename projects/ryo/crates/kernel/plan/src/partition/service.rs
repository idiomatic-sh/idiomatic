//! Partition service: decides each rule's file/cross-file cut, crossings, and file slice.

use crate::expansion::service::{bases, calls, emit, shape};
use crate::expansion::types::Steps;
use crate::lower::constants::{PlanCount, PlanPoint};
use crate::lower::types::RuleEmit;
use crate::partition::concepts::anchors::service::{all_bases_scope_only, has_unsliced_host};
use crate::partition::concepts::anchors::types::{
    AnchorMode, HeldRead, HeldShape, ScopeOnly, UnslicedHost,
};
use crate::partition::concepts::columns::service::{locality_at, shape_columns, step_inputs_of};
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::crossings::service::RuleCuts;
use crate::partition::concepts::locality::service::{RuleLocality, compute_local_steps};
use crate::partition::constants::FILE_SUBJECT;
use crate::partition::interface::Partition;
use crate::partition::types::{
    BaseUse, FileSlice, KeyBytes, KeyStorage, PartitionedRule, PartitionedRuleData, RuleCut,
    RuleSlice,
};
use instrumentation::{Instruments, MeasurementCount};
use ryo_operators::{OperatorCall, RuleOrdinal, StepNumber, StepScope};
use ryo_relations::{Relation, RowScope};
use ryo_table::{CellKind, NameText};

/// Concrete [`Partition`] service deciding cuts and slices from expanded [`Steps`].
#[derive(Debug)]
pub struct PartitionService<I> {
    /// Classify ordinary step locality and convert it to worker scopes.
    locality: RuleLocality<I>,
    /// Determine the cut and the dependencies that cross the file boundary.
    cuts: RuleCuts<I>,
    /// Measuring adapter injected at construction.
    instruments: I,
}

impl<I> PartitionService<I> {
    /// Construct the partition service with its measuring adapter.
    #[must_use = "Constructing PartitionService has no effect unless handed to LowerService."]
    pub fn new(instruments: I) -> Self
    where
        I: Instruments,
    {
        Self {
            locality: RuleLocality::new(instruments.clone()),
            cuts: RuleCuts::new(instruments.clone()),
            instruments,
        }
    }
}

/// Push total single-source predicates out of cross-file selects into file-local filters.
pub(crate) fn pushdown_cut_filters(
    steps: &mut Steps,
    rule: RuleOrdinal,
    rule_emit: &mut RuleEmit,
) -> ryo_tree::Presence {
    crate::partition::concepts::pushdown::service::pushdown_cut_filters(steps, rule, rule_emit)
}

/// Construct a [`PartitionedRule`] from its cut, slice, and per-step ordinary scopes.
#[must_use = "Constructing PartitionedRule has no effect unless returned from Partition::cut."]
pub fn partitioned_rule(cut: RuleCut, slice: RuleSlice, scopes: Vec<StepScope>) -> PartitionedRule {
    PartitionedRule::from(PartitionedRuleData { cut, slice, scopes })
}

/// Borrow the bytes of a [`KeyBytes`] for interning at load time.
#[must_use = "Inspecting key bytes without using them has no effect."]
pub fn bytes(key: &KeyBytes) -> ryo_symbols::TextBytes<'_> {
    ryo_symbols::TextBytes::from(key.as_ref().as_ref())
}

impl<'a> From<ryo_symbols::TextBytes<'a>> for KeyBytes {
    fn from(value: ryo_symbols::TextBytes<'a>) -> Self {
        let raw: &[u8] = value.into();
        Self::from(KeyStorage::from(Box::from(raw)))
    }
}

impl<I: Instruments> Partition for PartitionService<I> {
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
                    value: u64::try_from(calls(steps).len()).unwrap_or(u64::MAX).into(),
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

impl<I: Instruments> PartitionService<I> {
    /// Compute the full [`PartitionedRule`] for one rule over expanded steps.
    fn partition_rule(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let held = project_catalog_relations(steps);
        let ordinary = self.locality.classify_scopes(steps, rule);
        let slice = compute_file_slice(steps, rule, &held);
        let cut = self
            .cuts
            .compute_rule_cut(steps, rule, &ordinary.local, &ordinary.scopes);
        partitioned_rule(cut, slice, ordinary.scopes)
    }
}

/// Collect distinct project-scoped catalog relations in step encounter order.
fn project_catalog_relations(steps: &Steps) -> Vec<Relation> {
    let mut relations = Vec::new();
    for place in 0..calls(steps).len() {
        for base in bases(steps, StepNumber::from(place)) {
            if let BaseUse::Catalog {
                relation,
                scope: RowScope::Project,
                ..
            } = base
                && !relations.contains(relation)
            {
                relations.push(*relation);
            }
        }
    }
    relations
}

/// Compute whether the rule's held project relations can be sliced per file.
fn compute_file_slice(steps: &Steps, rule: RuleOrdinal, held: &[Relation]) -> RuleSlice {
    if held.is_empty()
        || all_bases_scope_only(steps) == ScopeOnly::Yes
        || all_held_are_file_keyed(steps, held) != HeldShape::FileKeyed
    {
        return RuleSlice::Unsliced;
    }
    let RuleEmit::Written(written_emit) = emit(steps, rule) else {
        return RuleSlice::Unsliced;
    };
    if NameText::from(written_emit.subject.as_ref()) != FILE_SUBJECT {
        return RuleSlice::Unsliced;
    }
    let exact = compute_local_steps(steps, rule, AnchorMode::Sliced, held);
    if locality_at(&exact, written_emit.step) != Locality::Local
        || has_unsliced_host(steps, &exact) == UnslicedHost::Present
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

/// Verify every held project relation has exactly one File column and no Node or Span column.
fn all_held_are_file_keyed(steps: &Steps, held: &[Relation]) -> HeldShape {
    for &relation in held {
        let Some(place) = (0..calls(steps).len()).find(|&idx| {
            bases(steps, StepNumber::from(idx)).iter().any(|base| {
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
        let step_shape = shape(steps, StepNumber::from(place));
        let cols = shape_columns(step_shape);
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
    let mut reads_slice: Vec<HeldRead> = Vec::with_capacity(calls(steps).len());
    for (place, call) in calls(steps).iter().enumerate() {
        let step_num = StepNumber::from(place);
        let direct = bases(steps, step_num).iter().any(|base| {
            matches!(
                base,
                BaseUse::Catalog { relation, .. } if held.contains(relation)
            )
        });
        let indirect = step_inputs_of(steps, step_num).iter().any(|&src| {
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
