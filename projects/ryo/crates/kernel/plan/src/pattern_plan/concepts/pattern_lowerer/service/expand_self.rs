//! Self-alias collection, kind-set resolution, `contains_self` merging, and per-branch edge builders.

use super::super::constants::MAX_EXPANDED_BRANCHES;
use super::super::types::{ClassMerge, KindWildcard, ResolvedKindSet, SelfMergeOutcome, WordKey};
use crate::pattern_plan::concepts::expanded_shape::schema::{
    ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern,
};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::PatternFault;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::description::types::{KindBits, KindVocabulary};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, PatternEdge, PatternPath, Quantifier, WrittenPattern,
    WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Record self-match aliases from one `ExpandedPattern` node into `map`.
pub(super) fn record_self_aliases(map: &mut BTreeMap<WordText, WordText>, node: &ExpandedPattern) {
    if let Some(canonical) = node.binds.first() {
        map.extend(
            node.self_aliases
                .iter()
                .map(|alias| (alias.clone(), canonical.clone())),
        );
    }
}

/// Resolve an `ExpandedHead` into sorted, deduplicated vocabulary kind codes.
fn resolve_kind_set(
    head: &ExpandedHead,
    class: ElementClass,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<ResolvedKindSet, PatternFault> {
    let all_for_class = || -> Result<Vec<KindBits>, PatternFault> {
        let boundary = usize::from(node_count);
        let range = match class {
            ElementClass::Element => 0..vocabulary.kinds.len(),
            ElementClass::Node => 0..boundary,
            ElementClass::Token => boundary..vocabulary.kinds.len(),
            ElementClass::File | ElementClass::Line => return Err(PatternFault::Element),
        };
        let mut out = Vec::with_capacity(range.len());
        for index in range {
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            out.push(KindBits::from(code));
        }
        Ok(out)
    };
    let resolve_word_list = |list: &[WordText]| -> Result<Vec<KindBits>, PatternFault> {
        if let [single] = list {
            if single.as_ref() == words::WILDCARD {
                return all_for_class();
            }
            let Some(index) = vocabulary
                .kinds
                .iter()
                .position(|item| item.as_ref() == single.as_ref())
            else {
                return Err(PatternFault::Kind(single.clone()));
            };
            if class != ElementClass::Element
                && (index < usize::from(node_count)) != (class == ElementClass::Node)
            {
                return Err(PatternFault::Element);
            }
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            return Ok(vec![KindBits::from(code)]);
        }
        let mut kind_map: FxHashMap<WordKey<'_>, Count> =
            FxHashMap::with_capacity_and_hasher(vocabulary.kinds.len(), FxBuildHasher);
        kind_map.extend(
            vocabulary
                .kinds
                .iter()
                .enumerate()
                .rev()
                .map(|(index, item)| (WordKey(item.as_ref()), Count(index))),
        );
        let mut out = Vec::with_capacity(list.len());
        let mut unknown = ControlFlow::Continue(());
        for word in list {
            if word.as_ref() == words::WILDCARD {
                out.extend(all_for_class()?);
                continue;
            }
            let Some(&index) = kind_map.get(&WordKey(word.as_ref())) else {
                unknown = ControlFlow::Break(word);
                break;
            };
            if class != ElementClass::Element
                && (index.0 < usize::from(node_count)) != (class == ElementClass::Node)
            {
                return Err(PatternFault::Element);
            }
            let Ok(code) = u16::try_from(index.0) else {
                return Err(PatternFault::Range);
            };
            out.push(KindBits::from(code));
        }
        if let ControlFlow::Break(word) = unknown {
            return Err(PatternFault::Kind(word.clone()));
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    };
    match head {
        ExpandedHead::Resolved(codes) => Ok(ResolvedKindSet {
            kinds: codes.clone(),
            wildcard: KindWildcard::Explicit,
        }),
        ExpandedHead::Kinds(list) => {
            if matches!(class, ElementClass::File | ElementClass::Line) {
                return Ok(ResolvedKindSet {
                    kinds: Vec::new(),
                    wildcard: KindWildcard::Explicit,
                });
            }
            let wildcard = if list.iter().any(|word| word.as_ref() == words::WILDCARD) {
                KindWildcard::Wildcard
            } else {
                KindWildcard::Explicit
            };
            Ok(ResolvedKindSet {
                kinds: resolve_word_list(list)?,
                wildcard,
            })
        }
        ExpandedHead::Except(list) => {
            let excluded = resolve_word_list(list)?;
            let mut kinds = all_for_class()?;
            kinds.retain(|code| excluded.binary_search(code).is_err());
            Ok(ResolvedKindSet {
                kinds,
                wildcard: KindWildcard::Explicit,
            })
        }
    }
}

/// Merge two element classes for a `contains_self` self-match branch.
fn merge_classes(left: ElementClass, right: ElementClass) -> ClassMerge {
    match (left, right) {
        (ElementClass::Node, ElementClass::Node | ElementClass::Element)
        | (ElementClass::Element, ElementClass::Node) => ClassMerge::Merged(ElementClass::Node),
        (ElementClass::Token, ElementClass::Token | ElementClass::Element)
        | (ElementClass::Element, ElementClass::Token) => ClassMerge::Merged(ElementClass::Token),
        (ElementClass::Element, ElementClass::Element) => ClassMerge::Merged(ElementClass::Element),
        _ => ClassMerge::Incompatible,
    }
}

/// Intersect `parent` and `target` for a `contains_self` self-match branch.
fn try_self_merge(
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<SelfMergeOutcome, PatternFault> {
    let parent_set = resolve_kind_set(&parent.head, parent.class, vocabulary, node_count)?;
    let target_set = resolve_kind_set(&target.head, target.class, vocabulary, node_count)?;
    let ClassMerge::Merged(class) = merge_classes(parent.class, target.class) else {
        return Ok(SelfMergeOutcome::Disjoint);
    };
    let intersection: Vec<KindBits> = parent_set
        .kinds
        .iter()
        .copied()
        .filter(|code| target_set.kinds.binary_search(code).is_ok())
        .collect();
    if intersection.is_empty() {
        return Ok(SelfMergeOutcome::Disjoint);
    }
    let head = if parent_set.wildcard == KindWildcard::Wildcard
        && target_set.wildcard == KindWildcard::Wildcard
        && parent.class == class
        && target.class == class
    {
        ExpandedHead::Kinds(vec![WordText::from(words::WILDCARD.to_owned())])
    } else {
        ExpandedHead::Resolved(intersection)
    };
    let (binds, self_aliases) = if parent.binds.is_empty() {
        let mut aliases = Vec::with_capacity(parent.self_aliases.len() + target.self_aliases.len());
        aliases.extend(parent.self_aliases.iter().cloned());
        aliases.extend(target.self_aliases.iter().cloned());
        let mut merged_binds = Vec::with_capacity(target.binds.len());
        merged_binds.extend(target.binds.iter().cloned());
        (merged_binds, aliases)
    } else {
        let mut aliases = Vec::with_capacity(
            parent.self_aliases.len() + target.binds.len() + target.self_aliases.len(),
        );
        aliases.extend(parent.self_aliases.iter().cloned());
        aliases.extend(target.binds.iter().cloned());
        aliases.extend(target.self_aliases.iter().cloned());
        let mut merged_binds = Vec::with_capacity(parent.binds.len());
        merged_binds.extend(parent.binds.iter().cloned());
        (merged_binds, aliases)
    };
    let mut properties = Vec::with_capacity(parent.properties.len() + target.properties.len());
    properties.extend(parent.properties.iter().cloned());
    properties.extend(target.properties.iter().cloned());
    let mut edges = Vec::with_capacity(parent.edges.len() + target.edges.len());
    edges.extend(parent.edges.iter().cloned());
    edges.extend(target.edges.iter().cloned());
    Ok(SelfMergeOutcome::Merged(ExpandedPattern {
        binds,
        self_aliases,
        head,
        class,
        spatial: WrittenSpatialFilter::Any,
        properties,
        edges,
    }))
}

/// Statically exclude one `not exists contains_self` target from `parent` and append its absent edge.
fn exclude_contains_self_target(
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    through: &PatternPath,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<ExpandedPattern, PatternFault> {
    let parent_set = resolve_kind_set(&parent.head, parent.class, vocabulary, node_count)?;
    let target_set = resolve_kind_set(&target.head, target.class, vocabulary, node_count)?;
    let mut updated = parent.clone();
    if merge_classes(parent.class, target.class) != ClassMerge::Incompatible
        && parent_set
            .kinds
            .iter()
            .any(|code| target_set.kinds.binary_search(code).is_ok())
    {
        if !target.properties.is_empty() || !target.edges.is_empty() || target.class != parent.class
        {
            return Err(PatternFault::Element);
        }
        let mut remaining = parent_set.kinds;
        remaining.retain(|code| target_set.kinds.binary_search(code).is_err());
        if remaining.is_empty() {
            return Err(PatternFault::Element);
        }
        updated.head = ExpandedHead::Resolved(remaining);
    }
    updated.edges.push(ExpandedEdge {
        axis: ExpandedAxis::Contains,
        through: through.clone(),
        seal: Quantifier::Absent,
        key: EdgeKeySpec::Unkeyed,
        target: target.clone(),
    });
    Ok(updated)
}

/// Exclude every `not exists contains_self` target from `parent`.
pub(super) fn exclude_contains_self_batch(
    parent: &mut ExpandedPattern,
    targets: &[ExpandedPattern],
    through: &PatternPath,
    vocabulary: &KindVocabulary,
    node_count: Count,
) -> Result<(), PatternFault> {
    targets.iter().try_for_each(|target| {
        *parent = exclude_contains_self_target(parent, target, through, vocabulary, node_count)?;
        Ok(())
    })
}

/// Attach `tree`'s local bind, spatial filter, and properties onto `base`.
pub(super) fn attach_local_pattern(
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

/// Build a cloned standard `ExpandedEdge` from borrowed components.
pub(super) fn clone_standard_edge(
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

/// Build an owned standard `ExpandedEdge` from an owned target.
pub(super) fn owned_standard_edge(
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

/// Append cloned `Quantifier::Absent` standard edges for `targets` onto `parent`.
pub(super) fn push_absent_standard_edges(
    parent: &mut ExpandedPattern,
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    targets: &[ExpandedPattern],
) {
    parent.edges.reserve(targets.len());
    parent.edges.extend(
        targets
            .iter()
            .map(|target| clone_standard_edge(axis, edge, Quantifier::Absent, target)),
    );
}

/// Clone `parent` and append one existential standard edge.
pub(super) fn parent_with_standard_edge(
    parent: &ExpandedPattern,
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    target: &ExpandedPattern,
) -> ExpandedPattern {
    let mut next = parent.clone();
    next.edges
        .push(clone_standard_edge(axis, edge, Quantifier::Exists, target));
    next
}

/// Build direct and descendant-through-wrapper edges for one `field: contains_self` target.
pub(super) fn build_field_contains_self_edges(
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
pub(super) fn build_field_contains_self_branch_pair(
    parent: &ExpandedPattern,
    target: &ExpandedPattern,
    field: &WordText,
    through: &PatternPath,
    wrapper_head: &ExpandedHead,
) -> [ExpandedPattern; 2] {
    let [direct_edge, desc_edge] =
        build_field_contains_self_edges(field, through, wrapper_head, Quantifier::Exists, target);
    let mut direct = parent.clone();
    direct.edges.push(direct_edge);
    let mut desc = parent.clone();
    desc.edges.push(desc_edge);
    [direct, desc]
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
        try_self_merge(parent, target, vocabulary, node_count)?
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
