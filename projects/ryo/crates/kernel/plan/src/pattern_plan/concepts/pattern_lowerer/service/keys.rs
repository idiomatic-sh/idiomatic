//! Entry driver for acyclic `EdgeKey::Equal` inference with linear scaling metrics.

use super::keys_engine;
use super::keys_match;
use super::keys_summary;
use crate::pattern_plan::concepts::lowerer_invert::types::InvertPresence;
use crate::pattern_plan::concepts::lowerer_keys::types::{
    EnclosingSeal, FramePhase, KeyInferEngine, KeyInferMetrics, KeyInferState, KeyInferTarget,
    KeyedNestedSibling, PushFrameCtx, ShapeId,
};
use crate::pattern_plan::types::{
    Comparison, MatchCondition, MatchValue, Seal, StructuralMatch, StructuralTest,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::MultiValuedFields;
use ryo_relations::table::types::Count;

/// Fast check for whether `shape` + `conditions` contain any equality condition or inline join.
fn has_any_key_source(shape: &StructuralMatch, conditions: &[MatchCondition]) -> InvertPresence {
    let has_cond_eq = conditions.iter().any(|cond| {
        cond.comparison == Comparison::Equal
            && matches!(
                (&cond.left, &cond.right),
                (MatchValue::Read(..), MatchValue::Read(..))
            )
    });
    if has_cond_eq {
        return InvertPresence::Yes;
    }
    let mut stack = vec![(shape, shape.tests.as_slice())];
    while let Some((cur, tests)) = stack.pop() {
        if let Some((first, rest)) = tests.split_first() {
            if matches!(first, StructuralTest::Join { .. }) {
                return InvertPresence::Yes;
            }
            stack.push((cur, rest));
            continue;
        }
        stack.extend(
            cur.edges
                .iter()
                .map(|edge| (&edge.target, edge.target.tests.as_slice())),
        );
    }
    InvertPresence::No
}

/// Infer acyclic `EdgeKey::Equal` keys across `target.shape` and return linear scaling metrics.
pub(super) fn infer_keys_with_metrics(
    target: &mut KeyInferTarget<'_>,
    conditions: &[MatchCondition],
    enclosing: EnclosingSeal,
    multi_valued_fields: MultiValuedFields,
) -> KeyInferMetrics {
    if target.shape.edges.is_empty()
        || has_any_key_source(target.shape, conditions) == InvertPresence::No
    {
        return KeyInferMetrics {
            shape_visits: Count(1),
            frame_inspections: Count::ZERO,
        };
    }
    let summary = keys_summary::build_pattern_tree_summary(target.shape);
    let cond_index = keys_match::build_condition_key_index(conditions);
    let mut engine = KeyInferEngine {
        state: KeyInferState {
            conditions,
            cond_index,
            multi_valued_fields,
            names: target.names,
            summary,
            owner_set: FxHashSet::with_hasher(FxBuildHasher),
            owner_slot_pos: FxHashMap::with_hasher(FxBuildHasher),
            restricted_owners: FxHashSet::with_hasher(FxBuildHasher),
            sibling_scratch: FxHashSet::with_hasher(FxBuildHasher),
            undo_slots: Vec::with_capacity(8_usize),
            shape_visits: Count::ZERO,
            frame_inspections: Count::ZERO,
        },
        stack: Vec::with_capacity(8_usize),
        active_keyed_frames: Vec::new(),
    };
    keys_engine::push_shape_frame(
        PushFrameCtx {
            engine: &mut engine,
            shape: target.shape,
        },
        ShapeId(0),
        enclosing,
        Seal::Exists,
        KeyedNestedSibling::Absent,
    );
    while !engine.stack.is_empty() {
        keys_engine::apply_pending_post(&mut engine);
        let Some(phase) = engine.stack.last().map(|top| top.phase) else {
            break;
        };
        match phase {
            FramePhase::Direct => keys_engine::step_direct_phase(&mut engine),
            FramePhase::Sibling => keys_engine::step_sibling_phase(&mut engine),
        }
    }
    KeyInferMetrics {
        shape_visits: engine.state.shape_visits,
        frame_inspections: engine.state.frame_inspections,
    }
}
