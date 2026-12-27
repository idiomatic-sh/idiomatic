//! Single-edge and single-branch construction helpers for pattern disjunction and `contains_self` expansion.

use super::super::self_match::{
    SelfMergeOutcome, clone_absent_standard_edge, exclude_one_contains_self_target,
};
use super::super::{
    ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern, MAX_EXPANDED_BRANCHES,
};
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternEdge, PatternPath, Quantifier, WrittenPattern,
    WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Attach `tree`'s local bind, spatial filter, and properties onto one base shape.
pub(in crate::pattern_plan::concepts::expand::schema) fn attach_local_to_base(
    base: &mut ExpandedPattern,
    tree: &WrittenPattern,
) -> Result<(), PatternFault> {
    if let CaptureName::Named(name) = &tree.bind {
        base.binds.push(name.clone());
    }
    if tree.spatial != WrittenSpatialFilter::Any {
        if base.spatial != WrittenSpatialFilter::Any && base.spatial != tree.spatial {
            return Err(PatternFault::Element);
        }
        base.spatial = tree.spatial.clone();
    }
    base.properties.extend(tree.properties.iter().cloned());
    Ok(())
}

/// Build the two field-rooted edges (`direct` and `descendant-through-wrapper`) for one target.
pub(super) fn field_contains_self_edge_pair(
    field: &WordText,
    through: &PatternPath,
    wrapper_head: &ExpandedHead,
    seal: Quantifier,
    target: &ExpandedPattern,
) -> [ExpandedEdge; 2] {
    let direct = ExpandedEdge {
        axis: ExpandedAxis::Field(field.clone()),
        through: PatternPath::Direct,
        seal,
        key: EdgeKeySpec::Unkeyed,
        target: target.clone(),
    };
    let desc = ExpandedEdge {
        axis: ExpandedAxis::Field(field.clone()),
        through: PatternPath::Direct,
        seal,
        key: EdgeKeySpec::Unkeyed,
        target: ExpandedPattern {
            binds: Vec::new(),
            self_aliases: Vec::new(),
            head: wrapper_head.clone(),
            class: ElementClass::Node,
            spatial: WrittenSpatialFilter::Any,
            properties: Vec::new(),
            edges: vec![ExpandedEdge {
                axis: ExpandedAxis::Contains,
                through: through.clone(),
                seal: Quantifier::Exists,
                key: EdgeKeySpec::Unkeyed,
                target: target.clone(),
            }],
        },
    };
    [direct, desc]
}

/// Build the two existential branch shapes for one `(parent, target)` pair on `field: contains_self`.
pub(super) fn field_contains_self_branch_pair(
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    field: &WordText,
    through: &PatternPath,
    wrapper_head: &ExpandedHead,
) -> [ExpandedPattern; 2] {
    let [direct_edge, desc_edge] =
        field_contains_self_edge_pair(field, through, wrapper_head, Quantifier::Exists, target);
    let mut direct = parent.clone();
    direct.edges.push(direct_edge);
    let mut desc = parent.clone();
    desc.edges.push(desc_edge);
    [direct, desc]
}

/// Exclude every `not exists contains_self` target from `parent` in place and append absent descendant edges.
pub(super) fn exclude_contains_self_targets_in_place(
    parent: &mut ExpandedPattern,
    targets: &[ExpandedPattern],
    through: &PatternPath,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<(), PatternFault> {
    for target in targets {
        *parent =
            exclude_one_contains_self_target(&*parent, target, through, vocabulary, node_count)?;
    }
    Ok(())
}

/// Append the self-match (if compatible) and descendant branch for one `(parent, target)` pair.
pub(super) fn append_contains_self_pair(
    out: &mut Vec<ExpandedPattern>,
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    through: &PatternPath,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<(), PatternFault> {
    if let SelfMergeOutcome::Merged(merged) =
        SelfMergeOutcome::try_from((parent, target, vocabulary, node_count))?
    {
        if out.len() + 1_usize > MAX_EXPANDED_BRANCHES {
            return Err(PatternFault::Range);
        }
        out.push(merged);
    }
    if out.len() + 1_usize > MAX_EXPANDED_BRANCHES {
        return Err(PatternFault::Range);
    }
    let mut desc = parent.clone();
    desc.edges.push(ExpandedEdge {
        axis: ExpandedAxis::Contains,
        through: through.clone(),
        seal: Quantifier::Exists,
        key: EdgeKeySpec::Unkeyed,
        target: target.clone(),
    });
    out.push(desc);
    Ok(())
}

/// Append cloned `Quantifier::Absent` standard edges for every target directly onto `parent`.
pub(super) fn push_absent_edges_cloned(
    parent: &mut ExpandedPattern,
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    targets: &[ExpandedPattern],
) {
    parent.edges.reserve(targets.len());
    for target in targets {
        parent
            .edges
            .push(clone_absent_standard_edge(axis, edge, target));
    }
}

/// Construct a standard concrete `ExpandedEdge` by cloning metadata and target.
pub(super) fn build_standard_edge(
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    seal: Quantifier,
    target: &ExpandedPattern,
) -> ExpandedEdge {
    ExpandedEdge {
        axis: axis.clone(),
        through: edge.through.clone(),
        seal,
        key: edge.key.clone(),
        target: target.clone(),
    }
}

/// Construct a standard `ExpandedEdge` by moving owned `target`.
pub(super) fn build_standard_edge_owned(
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    seal: Quantifier,
    target: ExpandedPattern,
) -> ExpandedEdge {
    ExpandedEdge {
        axis: axis.clone(),
        through: edge.through.clone(),
        seal,
        key: edge.key.clone(),
        target,
    }
}

/// Clone `parent` and append one standard existential edge.
pub(super) fn with_standard_edge(
    parent: &ExpandedPattern,
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    target: &ExpandedPattern,
) -> ExpandedPattern {
    let mut next = parent.clone();
    next.edges
        .push(build_standard_edge(axis, edge, Quantifier::Exists, target));
    next
}
