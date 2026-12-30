//! Edge application across expanded parent branches during pattern DNF expansion.

use super::super::constants::MAX_EXPANDED_BRANCHES;
use super::expand_self;
use crate::pattern_plan::concepts::expanded_shape::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern,
};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::KindVocabulary;
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{PatternAxis, PatternEdge, PatternPath, Quantifier};
use ryo_ryoql::query_tokens::types::WordText;

/// Convert a non-`contains_self` surface `PatternAxis` into a concrete `ExpandedAxis`.
fn concrete_axis(axis: &PatternAxis) -> Result<ExpandedAxis, PatternFault> {
    Ok(match axis {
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
    })
}

/// Apply a `field: contains_self` edge across expanded parent branches.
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
        let mut absent_edges = Vec::with_capacity(targets.len().saturating_mul(2_usize));
        for target in targets {
            let pair = expand_self::build_field_contains_self_edges(
                field,
                &edge.through,
                &wrapper_head,
                Quantifier::Absent,
                target,
            );
            absent_edges.extend(pair);
        }
        if let Some((last, earlier)) = parents.split_last_mut() {
            for parent in earlier {
                parent.edges.extend(absent_edges.iter().cloned());
            }
            last.edges.extend(absent_edges);
        }
        return Ok(parents);
    }
    let total = parents
        .len()
        .saturating_mul(targets.len())
        .saturating_mul(2_usize);
    if total > MAX_EXPANDED_BRANCHES {
        return Err(PatternFault::Range);
    }
    let mut out = Vec::with_capacity(total);
    for (parent, target) in parents
        .iter()
        .flat_map(|parent| targets.iter().map(move |target| (parent, target)))
    {
        let pair = expand_self::build_field_contains_self_branch_pair(
            parent,
            target,
            field,
            &edge.through,
            &wrapper_head,
        );
        out.extend(pair);
    }
    Ok(out)
}

/// Apply a standalone `contains_self` edge across expanded parent branches.
fn apply_contains_self(
    mut parents: Vec<ExpandedPattern>,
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
        for parent in &mut parents {
            expand_self::exclude_contains_self_batch(
                parent,
                targets,
                &edge.through,
                vocabulary,
                node_count,
            )?;
        }
        return Ok(parents);
    }
    let estimated = parents
        .len()
        .saturating_mul(targets.len())
        .saturating_mul(2_usize)
        .min(MAX_EXPANDED_BRANCHES);
    let mut out = Vec::with_capacity(estimated);
    for (parent, target) in parents
        .iter()
        .flat_map(|parent| targets.iter().map(move |target| (parent, target)))
    {
        expand_self::append_contains_self_pair(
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

/// Apply a standard (non-`contains_self`) edge across expanded parent branches.
fn apply_standard_edge(
    mut parents: Vec<ExpandedPattern>,
    axis: ExpandedAxis,
    edge: &PatternEdge,
    mut targets: Vec<ExpandedPattern>,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    match edge.seal {
        Quantifier::Absent => {
            if let Some((last, earlier)) = parents.split_last_mut() {
                for parent in earlier {
                    expand_self::push_absent_standard_edges(
                        parent,
                        &axis,
                        edge,
                        targets.as_slice(),
                    );
                }
                last.edges.reserve(targets.len());
                for target in targets {
                    last.edges.push(expand_self::owned_standard_edge(
                        &axis,
                        edge,
                        Quantifier::Absent,
                        target,
                    ));
                }
            }
            Ok(parents)
        }
        Quantifier::Exists => {
            if parents.len() == 1_usize && targets.len() == 1_usize {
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
                out.push(expand_self::parent_with_standard_edge(
                    parent, &axis, edge, target,
                ));
            }
            Ok(out)
        }
        Quantifier::First | Quantifier::Last | Quantifier::Count(_) | Quantifier::MoreThan(_) => {
            if targets.len() != 1_usize {
                return Err(PatternFault::Element);
            }
            let Some(single) = targets.pop() else {
                return Err(PatternFault::Element);
            };
            if let Some((last, earlier)) = parents.split_last_mut() {
                for parent in earlier {
                    parent.edges.push(expand_self::clone_standard_edge(
                        &axis, edge, edge.seal, &single,
                    ));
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

/// Apply one `PatternEdge` with pre-expanded `targets` onto expanded parent branches.
pub(super) fn apply_expanded_edge(
    parents: Vec<ExpandedPattern>,
    edge: &PatternEdge,
    targets: Vec<ExpandedPattern>,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<Vec<ExpandedPattern>, PatternFault> {
    match &edge.axis {
        PatternAxis::FieldContainsSelf(field) => {
            apply_field_contains_self(parents, field, edge, targets.as_slice())
        }
        PatternAxis::ContainsSelf => {
            apply_contains_self(parents, edge, targets.as_slice(), vocabulary, node_count)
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
            let axis = concrete_axis(&edge.axis)?;
            apply_standard_edge(parents, axis, edge, targets)
        }
    }
}
