//! Kind-set resolution and `contains_self` self-match intersection/exclusion helpers.

use super::{ExpandedAxis, ExpandedEdge, ExpandedHead, ExpandedPattern};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::PatternFault;
use rustc_hash::FxHashMap;
use ryo_relations::description::types::KindBits;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    EdgeKeySpec, ElementClass, PatternEdge, PatternPath, Quantifier, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::ops::ControlFlow;

/// Whether a resolved kind set represents an unconstrained wildcard for its class.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KindWildcard {
    /// Explicit restricted set.
    Explicit,
    /// Unconstrained wildcard (`_`).
    Wildcard,
}

/// Sorted, deduplicated vocabulary kind codes for an `ExpandedHead`.
struct ResolvedKindSet {
    /// Concrete vocabulary codes.
    kinds: Vec<KindBits>,
    /// Whether the head was an unrestricted wildcard for its class.
    wildcard: KindWildcard,
}

impl TryFrom<(&ExpandedHead, ElementClass, &KindVocabulary, Count)> for ResolvedKindSet {
    type Error = PatternFault;

    fn try_from(
        (head, class, vocabulary, node_count): (
            &ExpandedHead,
            ElementClass,
            &KindVocabulary,
            Count,
        ),
    ) -> Result<Self, Self::Error> {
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
            let kind_map: FxHashMap<&str, usize> = vocabulary
                .kinds
                .iter()
                .enumerate()
                .rev()
                .map(|(index, item)| (item.as_ref(), index))
                .collect();
            let mut out = Vec::with_capacity(list.len());
            let mut unknown = ControlFlow::Continue(());
            for word in list {
                if word.as_ref() == words::WILDCARD {
                    out.extend(all_for_class()?);
                    continue;
                }
                let Some(&index) = kind_map.get(word.as_ref()) else {
                    unknown = ControlFlow::Break(word);
                    break;
                };
                if class != ElementClass::Element
                    && (index < usize::from(node_count)) != (class == ElementClass::Node)
                {
                    return Err(PatternFault::Element);
                }
                let Ok(code) = u16::try_from(index) else {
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
            ExpandedHead::Resolved(codes) => Ok(Self {
                kinds: codes.clone(),
                wildcard: KindWildcard::Explicit,
            }),
            ExpandedHead::Kinds(list) => {
                if matches!(class, ElementClass::File | ElementClass::Line) {
                    return Ok(Self {
                        kinds: Vec::new(),
                        wildcard: KindWildcard::Explicit,
                    });
                }
                let wildcard = if list.iter().any(|w| w.as_ref() == words::WILDCARD) {
                    KindWildcard::Wildcard
                } else {
                    KindWildcard::Explicit
                };
                Ok(Self {
                    kinds: resolve_word_list(list)?,
                    wildcard,
                })
            }
            ExpandedHead::Except(list) => {
                let excluded = resolve_word_list(list)?;
                let mut kinds = all_for_class()?;
                kinds.retain(|code| excluded.binary_search(code).is_err());
                Ok(Self {
                    kinds,
                    wildcard: KindWildcard::Explicit,
                })
            }
        }
    }
}

/// Compatibility of two element classes when merging `contains_self` self-match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClassMerge {
    /// The two classes can never match the same syntax element.
    Incompatible,
    /// Compatible; narrowed to the more specific element class.
    Merged(ElementClass),
}

impl From<(ElementClass, ElementClass)> for ClassMerge {
    fn from((left, right): (ElementClass, ElementClass)) -> Self {
        match (left, right) {
            (ElementClass::Node, ElementClass::Node | ElementClass::Element)
            | (ElementClass::Element, ElementClass::Node) => Self::Merged(ElementClass::Node),
            (ElementClass::Token, ElementClass::Token | ElementClass::Element)
            | (ElementClass::Element, ElementClass::Token) => Self::Merged(ElementClass::Token),
            (ElementClass::Element, ElementClass::Element) => Self::Merged(ElementClass::Element),
            _ => Self::Incompatible,
        }
    }
}

/// Outcome of intersecting `parent` and `target` for a `contains_self` self-match branch.
pub(super) enum SelfMergeOutcome {
    /// Static classes or kinds are disjoint; self-match branch is unsatisfiable.
    Disjoint,
    /// Intersected self-match shape.
    Merged(ExpandedPattern),
}

impl TryFrom<(&ExpandedPattern, &ExpandedPattern, &KindVocabulary, Count)> for SelfMergeOutcome {
    type Error = PatternFault;

    fn try_from(
        (parent, target, vocabulary, node_count): (
            &ExpandedPattern,
            &ExpandedPattern,
            &KindVocabulary,
            Count,
        ),
    ) -> Result<Self, Self::Error> {
        let parent_set =
            ResolvedKindSet::try_from((&parent.head, parent.class, vocabulary, node_count))?;
        let target_set =
            ResolvedKindSet::try_from((&target.head, target.class, vocabulary, node_count))?;
        let ClassMerge::Merged(class) = ClassMerge::from((parent.class, target.class)) else {
            return Ok(Self::Disjoint);
        };
        let intersection: Vec<KindBits> = parent_set
            .kinds
            .iter()
            .copied()
            .filter(|code| target_set.kinds.binary_search(code).is_ok())
            .collect();
        if intersection.is_empty() {
            return Ok(Self::Disjoint);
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
            let mut aliases =
                Vec::with_capacity(parent.self_aliases.len() + target.self_aliases.len());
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
        Ok(Self::Merged(ExpandedPattern {
            binds,
            self_aliases,
            head,
            class,
            spatial: WrittenSpatialFilter::Any,
            properties,
            edges,
        }))
    }
}

/// Parent shape after statically excluding a `not exists contains_self` target from `self`.
pub(super) struct SelfExcludedShape(pub(super) ExpandedPattern);

impl TryFrom<(&ExpandedPattern, &ExpandedPattern, &KindVocabulary, Count)> for SelfExcludedShape {
    type Error = PatternFault;

    fn try_from(
        (parent, target, vocabulary, node_count): (
            &ExpandedPattern,
            &ExpandedPattern,
            &KindVocabulary,
            Count,
        ),
    ) -> Result<Self, Self::Error> {
        let parent_set =
            ResolvedKindSet::try_from((&parent.head, parent.class, vocabulary, node_count))?;
        let target_set =
            ResolvedKindSet::try_from((&target.head, target.class, vocabulary, node_count))?;
        if ClassMerge::from((parent.class, target.class)) == ClassMerge::Incompatible {
            return Ok(Self(parent.clone()));
        }
        let overlaps = parent_set
            .kinds
            .iter()
            .any(|code| target_set.kinds.binary_search(code).is_ok());
        if !overlaps {
            return Ok(Self(parent.clone()));
        }
        if !target.properties.is_empty() || !target.edges.is_empty() || target.class != parent.class
        {
            return Err(PatternFault::Element);
        }
        let mut remaining = parent_set.kinds;
        remaining.retain(|code| target_set.kinds.binary_search(code).is_err());
        if remaining.is_empty() {
            return Err(PatternFault::Element);
        }
        let mut updated = parent.clone();
        updated.head = ExpandedHead::Resolved(remaining);
        Ok(Self(updated))
    }
}

/// Exclude one `not exists contains_self` target from `parent` and append the absent descendant edge.
pub(super) fn exclude_one_contains_self_target(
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

/// Construct one cloned `Quantifier::Absent` standard `ExpandedEdge`.
pub(super) fn clone_absent_standard_edge(
    axis: &ExpandedAxis,
    edge: &PatternEdge,
    target: &ExpandedPattern,
) -> ExpandedEdge {
    ExpandedEdge {
        axis: axis.clone(),
        through: edge.through.clone(),
        seal: Quantifier::Absent,
        key: edge.key.clone(),
        target: target.clone(),
    }
}
