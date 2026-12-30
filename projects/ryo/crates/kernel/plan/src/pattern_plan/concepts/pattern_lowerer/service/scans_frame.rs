//! Per-frame initialization, ancestor nesting checks, and child-rollup merging for scan analysis.

use super::super::types::{EdgeFanout, RowCardinality, ScanFrame, ScanRollup, WordKey};
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, Navigation, PatternFault, Seal, StructuralEdge,
    StructuralMatch, StructuralTest, WrapperField,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_relations::description::types::{FieldMultiplicity, KindVocabulary, MultiValuedFields};
use ryo_relations::table::types::Count;

/// Classify whether navigating one structural edge can visit multiple candidates under one owner.
fn edge_fanout(edge: &StructuralEdge, multi_valued_fields: MultiValuedFields) -> EdgeFanout {
    let mut through_fans_out = false;
    match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => {}
        EdgePath::Through(wrapper) => {
            through_fans_out = multi_valued_fields[wrapper.field] == FieldMultiplicity::Multiple;
        }
        EdgePath::ThroughAny(branches) => {
            for branch in branches {
                let branch_multi = match branch.field {
                    WrapperField::Any => true,
                    WrapperField::Field(field) => {
                        multi_valued_fields[field] == FieldMultiplicity::Multiple
                    }
                };
                if branch_multi {
                    through_fans_out = true;
                    break;
                }
            }
        }
    }
    let is_multi_field = matches!(
        edge.navigation,
        Navigation::Field(field)
            if multi_valued_fields[field] == FieldMultiplicity::Multiple
    );
    if matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_fans_out
        || is_multi_field
    {
        EdgeFanout::Multiple
    } else {
        EdgeFanout::Single
    }
}

/// Validate that an `Ancestor` edge does not nest unbounded descendant or sibling scans.
fn check_ancestor_nesting(
    edge: &StructuralEdge,
    nested: Count,
    nested_sibs: Count,
    vocabulary: &KindVocabulary,
    root_set: &FxHashSet<WordKey<'_>>,
) -> Result<(), PatternFault> {
    if edge.navigation != Navigation::Ancestor || (nested.0 == 0 && nested_sibs.0 == 0) {
        return Ok(());
    }
    if nested.0 > 1 || nested_sibs.0 > 0 {
        return Err(PatternFault::Element);
    }
    if edge.target.kinds.is_empty() && !vocabulary.roots.is_empty() {
        return Err(PatternFault::Element);
    }
    for kind in &edge.target.kinds {
        let word = vocabulary
            .kinds
            .get(usize::from(u16::from(*kind)))
            .ok_or(PatternFault::Element)?;
        if root_set.contains(&WordKey(word.as_ref())) {
            return Err(PatternFault::Element);
        }
    }
    Ok(())
}

/// Seed a new post-order `ScanFrame` for `shape`.
pub(super) fn init_scan_frame<'a>(
    shape: &'a StructuralMatch,
    key_only_slots: &FxHashSet<Count>,
) -> ScanFrame<'a> {
    let mut cardinality = RowCardinality::AtMostOne;
    for test in &shape.tests {
        if matches!(test, StructuralTest::Capture(_)) {
            cardinality = RowCardinality::Unbounded;
            break;
        }
    }
    let exported_cap = match shape.capture {
        CaptureMode::Local | CaptureMode::KeyOnly(_) => Count::ZERO,
        CaptureMode::Project => Count(1),
        CaptureMode::Operand(slot) => Count(usize::from(!key_only_slots.contains(&slot))),
    };
    ScanFrame {
        shape,
        next_edge: Count::ZERO,
        descendants: Count::ZERO,
        range_siblings: Count::ZERO,
        direct_multi_row_siblings: Count::ZERO,
        unbounded_exporting_axes: Count::ZERO,
        streaming_field_set: FxHashSet::with_hasher(FxBuildHasher),
        cardinality,
        has_capture: exported_cap,
    }
}

/// Merge one completed child edge summary into its parent `ScanFrame`.
pub(super) fn merge_scan_child(
    parent: &mut ScanFrame<'_>,
    edge: &StructuralEdge,
    child: &ScanRollup,
    vocabulary: &KindVocabulary,
    root_set: &FxHashSet<WordKey<'_>>,
    multi_valued_fields: MultiValuedFields,
) -> Result<(), PatternFault> {
    check_ancestor_nesting(
        edge,
        child.descendants,
        child.range_siblings,
        vocabulary,
        root_set,
    )?;
    let fanout = edge_fanout(edge, multi_valued_fields);
    let edge_unbounded = edge.seal != Seal::Absent
        && (child.cardinality == RowCardinality::Unbounded
            || (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
                && fanout == EdgeFanout::Multiple
                && child.has_capture.0 > 0));
    let is_range_sib = matches!(edge.navigation, Navigation::After | Navigation::Before);
    if is_range_sib && (child.range_siblings.0 > 0 || child.descendants.0 > 0) {
        return Err(PatternFault::Element);
    }
    if is_range_sib && (matches!(edge.seal, Seal::Exists | Seal::MoreThan(_)) || edge_unbounded) {
        parent.direct_multi_row_siblings.0 += 1;
        if parent.direct_multi_row_siblings.0 > 1 {
            return Err(PatternFault::Element);
        }
    }
    let unkeyed_export = edge.key == EdgeKey::Unkeyed
        && matches!(edge.seal, Seal::Exists | Seal::MoreThan(_))
        && child.has_capture.0 > 0;
    if unkeyed_export {
        if fanout == EdgeFanout::Multiple || child.cardinality == RowCardinality::Unbounded {
            parent.unbounded_exporting_axes.0 += 1;
            if parent.unbounded_exporting_axes.0 > 1 {
                return Err(PatternFault::Element);
            }
        } else if let Navigation::Field(field) = edge.navigation {
            if !parent.streaming_field_set.insert(field) {
                return Err(PatternFault::Element);
            }
        } else {
            // Single-candidate axes do not multiply row cardinality.
        }
    }
    if edge.seal != Seal::Absent {
        parent.has_capture.0 += child.has_capture.0;
        if edge_unbounded {
            parent.cardinality = RowCardinality::Unbounded;
        }
    }
    parent.descendants.0 +=
        child.descendants.0 + usize::from(edge.navigation == Navigation::Descendant);
    parent.range_siblings.0 += child.range_siblings.0 + usize::from(is_range_sib);
    Ok(())
}
