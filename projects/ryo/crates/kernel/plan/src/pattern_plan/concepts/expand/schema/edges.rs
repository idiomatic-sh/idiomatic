//! Edge application helpers for pattern disjunction and `contains_self` expansion.

use super::self_match::{SelfExcludedShape, SelfMergeOutcome};
use super::{ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern, MAX_EXPANDED_BRANCHES};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, PatternAxis, PatternEdge, PatternPath, Quantifier,
    WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

/// Concrete axis conversion for non-`contains_self` edges.
struct ConcreteAxis(ExpandedAxis);

impl TryFrom<&PatternAxis> for ConcreteAxis {
    type Error = PatternFault;

    fn try_from(axis: &PatternAxis) -> Result<Self, Self::Error> {
        Ok(Self(match axis {
            PatternAxis::Field(name) => ExpandedAxis::Field(name.clone()),
            PatternAxis::Has => ExpandedAxis::Has,
            PatternAxis::Contains => ExpandedAxis::Contains,
            PatternAxis::Nearest => ExpandedAxis::Nearest,
            PatternAxis::Parent => ExpandedAxis::Parent,
            PatternAxis::Ancestor => ExpandedAxis::Ancestor,
            PatternAxis::After => ExpandedAxis::After,
            PatternAxis::Before => ExpandedAxis::Before,
            PatternAxis::Prev => ExpandedAxis::Prev,
            PatternAxis::Prior => ExpandedAxis::Prior,
            PatternAxis::Leading => ExpandedAxis::Leading,
            PatternAxis::Next => ExpandedAxis::Next,
            PatternAxis::Declaration => ExpandedAxis::Declaration,
            PatternAxis::Shadowed => ExpandedAxis::Shadowed,
            PatternAxis::ContainsSelf | PatternAxis::FieldContainsSelf(_) => {
                return Err(PatternFault::Element);
            }
        }))
    }
}

/// Build the two field-rooted edges (`direct` and `descendant-through-wrapper`) for one target.
fn field_contains_self_edge_pair(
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
fn field_contains_self_branch_pair(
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

/// Append a slice of pre-built edges onto `parent`.
fn extend_parent_edges(parent: &mut ExpandedPattern, edges: &[ExpandedEdge]) {
    parent.edges.extend(edges.iter().cloned());
}

/// Apply a field-rooted `field: contains_self` edge across parent branches.
fn apply_field_contains_self(
    mut parents: Vec<ExpandedPattern>,
    field: &WordText,
    edge: &PatternEdge,
    targets: &[ExpandedPattern],
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    if matches!(edge.through, PatternPath::Through(_))
        || !matches!(edge.seal, Quantifier::Exists | Quantifier::Absent)
    {
        return Err(PatternFault::Element);
    }
    let wrapper_head = match &edge.through {
        PatternPath::Outside(stops) if !stops.is_empty() => ExpandedHead::Except(stops.clone()),
        PatternPath::Direct | PatternPath::Through(_) | PatternPath::Outside(_) => {
            ExpandedHead::Kinds(vec![WordText::from(words::WILDCARD.to_owned())])
        }
    };
    if edge.seal == Quantifier::Absent {
        let mut absent_edges = Vec::with_capacity(targets.len().saturating_mul(2));
        for target in targets {
            absent_edges.extend(field_contains_self_edge_pair(
                field,
                &edge.through,
                &wrapper_head,
                Quantifier::Absent,
                target,
            ));
        }
        if let Some((last, earlier)) = parents.split_last_mut() {
            for parent in earlier {
                extend_parent_edges(parent, &absent_edges);
            }
            last.edges.extend(absent_edges);
        }
        return Ok(parents);
    }
    let total = parents
        .len()
        .saturating_mul(targets.len())
        .saturating_mul(2);
    if total > MAX_EXPANDED_BRANCHES {
        return Err(PatternFault::Range);
    }
    let mut out = Vec::with_capacity(total);
    for (parent, target) in parents
        .iter()
        .flat_map(|parent| targets.iter().map(move |target| (parent, target)))
    {
        out.extend(field_contains_self_branch_pair(
            parent,
            target,
            field,
            &edge.through,
            &wrapper_head,
        ));
    }
    Ok(out)
}

/// Exclude one `not exists contains_self` target from a parent shape and append the absent descendant edge.
fn exclude_contains_self_target(
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    through: &PatternPath,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<ExpandedPattern, PatternFault> {
    let mut updated = SelfExcludedShape::try_from((parent, target, vocabulary, node_count))?.0;
    updated.edges.push(ExpandedEdge {
        axis: ExpandedAxis::Contains,
        through: through.clone(),
        seal: Quantifier::Absent,
        key: EdgeKeySpec::Unkeyed,
        target: target.clone(),
    });
    Ok(updated)
}

/// Append the self-match (if compatible) and descendant branch for one `(parent, target)` pair.
fn append_contains_self_pair(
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
        if out.len() + 1 > MAX_EXPANDED_BRANCHES {
            return Err(PatternFault::Range);
        }
        out.push(merged);
    }
    if out.len() + 1 > MAX_EXPANDED_BRANCHES {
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

/// Apply a standalone `contains_self` edge across parent branches.
fn apply_contains_self(
    parents: Vec<ExpandedPattern>,
    edge: &PatternEdge,
    targets: &[ExpandedPattern],
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    if matches!(edge.through, PatternPath::Through(_))
        || !matches!(edge.seal, Quantifier::Exists | Quantifier::Absent)
    {
        return Err(PatternFault::Element);
    }
    if edge.seal == Quantifier::Absent {
        let mut out = Vec::with_capacity(parents.len());
        for parent in parents {
            let updated = targets.iter().try_fold(parent, |acc, target| {
                exclude_contains_self_target(&acc, target, &edge.through, vocabulary, node_count)
            })?;
            out.push(updated);
        }
        return Ok(out);
    }
    let mut out = Vec::new();
    for (parent, target) in parents
        .iter()
        .flat_map(|parent| targets.iter().map(move |target| (parent, target)))
    {
        append_contains_self_pair(
            &mut out,
            parent,
            target,
            &edge.through,
            vocabulary,
            node_count,
        )?;
    }
    Ok(out)
}

/// Construct a standard concrete `ExpandedEdge` by cloning metadata and target.
fn build_standard_edge(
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
fn build_standard_edge_owned(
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
fn with_standard_edge(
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

/// Apply one standard (non-`contains_self`) edge across parent branches.
fn apply_standard_edge(
    mut parents: Vec<ExpandedPattern>,
    axis: ExpandedAxis,
    edge: &PatternEdge,
    mut targets: Vec<ExpandedPattern>,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    match edge.seal {
        Quantifier::Absent => {
            let mut absent_edges = Vec::with_capacity(targets.len());
            for target in targets {
                absent_edges.push(build_standard_edge_owned(
                    &axis,
                    edge,
                    Quantifier::Absent,
                    target,
                ));
            }
            if let Some((last, earlier)) = parents.split_last_mut() {
                for parent in earlier {
                    extend_parent_edges(parent, &absent_edges);
                }
                last.edges.extend(absent_edges);
            }
            Ok(parents)
        }
        Quantifier::Exists => {
            if parents.len() == 1 && targets.len() == 1 {
                if let (Some(parent), Some(target)) = (parents.first_mut(), targets.pop()) {
                    parent.edges.push(ExpandedEdge {
                        axis,
                        through: edge.through.clone(),
                        seal: Quantifier::Exists,
                        key: edge.key.clone(),
                        target,
                    });
                }
                return Ok(parents);
            }
            let total = parents.len().saturating_mul(targets.len());
            if total > MAX_EXPANDED_BRANCHES {
                return Err(PatternFault::Range);
            }
            let mut out = Vec::with_capacity(total);
            for (parent, target) in parents
                .iter()
                .flat_map(|parent| targets.iter().map(move |target| (parent, target)))
            {
                out.push(with_standard_edge(parent, &axis, edge, target));
            }
            Ok(out)
        }
        Quantifier::First | Quantifier::Last | Quantifier::Count(_) | Quantifier::MoreThan(_) => {
            if targets.len() != 1 {
                return Err(PatternFault::Element);
            }
            let Some(single) = targets.pop() else {
                return Err(PatternFault::Element);
            };
            if let Some((last, earlier)) = parents.split_last_mut() {
                for parent in earlier {
                    parent
                        .edges
                        .push(build_standard_edge(&axis, edge, edge.seal, &single));
                }
                last.edges.push(ExpandedEdge {
                    axis,
                    through: edge.through.clone(),
                    seal: edge.seal,
                    key: edge.key.clone(),
                    target: single,
                });
            }
            Ok(parents)
        }
    }
}

/// Apply one `PatternEdge` with pre-expanded `targets` across a disjunction of parent shapes.
pub(super) fn apply_expanded_edge(
    parents: Vec<ExpandedPattern>,
    edge: &PatternEdge,
    targets: Vec<ExpandedPattern>,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    match &edge.axis {
        PatternAxis::FieldContainsSelf(field) => {
            apply_field_contains_self(parents, field, edge, &targets)
        }
        PatternAxis::ContainsSelf => {
            apply_contains_self(parents, edge, &targets, vocabulary, node_count)
        }
        PatternAxis::Field(_)
        | PatternAxis::Has
        | PatternAxis::Contains
        | PatternAxis::Nearest
        | PatternAxis::Parent
        | PatternAxis::Ancestor
        | PatternAxis::After
        | PatternAxis::Before
        | PatternAxis::Prev
        | PatternAxis::Prior
        | PatternAxis::Leading
        | PatternAxis::Next
        | PatternAxis::Declaration
        | PatternAxis::Shadowed => {
            let ConcreteAxis(axis) = ConcreteAxis::try_from(&edge.axis)?;
            apply_standard_edge(parents, axis, edge, targets)
        }
    }
}
