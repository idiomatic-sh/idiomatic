//! Pure `TryFrom` expansion of pattern disjunctions and `contains_self` into concrete shapes.
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::PatternFault;
use ryo_relations::description::types::KindVocabulary;
use ryo_ryoql::pattern::types::{
    CaptureName, EdgeKeySpec, ElementClass, MatchRule, NodeProperty, PatternAxis, PatternEdge,
    PatternHead, PatternPath, Quantifier, WrittenPattern, WrittenSpatialFilter,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;
use std::collections::{BTreeMap, HashSet};

/// Compile-time cap on DNF clause expansion to prevent exponential blowup.
pub(in crate::pattern_plan) const MAX_EXPANDED_BRANCHES: usize = 256;

/// Concrete navigation axis with `contains_self` structurally eliminated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ExpandedAxis {
    /// Named direct child.
    Field(WordText),
    /// Any direct child.
    Has,
    /// Proper descendant.
    Contains,
    /// Nearest matching ancestor.
    Nearest,
    /// Immediate enclosing node.
    Parent,
    /// Any enclosing production.
    Ancestor,
    /// The current element follows a witness.
    After,
    /// The current element precedes a witness.
    Before,
    /// Immediately preceding sibling.
    Prev,
    /// Immediately preceding non-trivia sibling.
    Prior,
    /// Earlier trivia belonging to this significant sibling.
    Leading,
    /// Immediately following sibling.
    Next,
    /// Primary lexical declaration production bound to the current node.
    Declaration,
    /// Nearest enclosing-scope binding shadowed by the current node's lexical binding.
    Shadowed,
}

/// Concrete kind selector with `@pattern` references structurally eliminated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) enum ExpandedHead {
    /// Direct list of grammar alternatives (or wildcard `_`).
    Kinds(Vec<WordText>),
    /// All kinds of the selected class except these.
    Except(Vec<WordText>),
    /// Pre-intersected non-empty vocabulary kind codes.
    Resolved(Vec<KindBits>),
}

/// Concrete edge after expanding disjunctions and `contains_self`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct ExpandedEdge {
    /// Concrete navigation axis.
    pub(in crate::pattern_plan) axis: ExpandedAxis,
    /// Wrapper or stop-kind path.
    pub(in crate::pattern_plan) through: PatternPath,
    /// Edge quantifier.
    pub(in crate::pattern_plan) seal: Quantifier,
    /// Optional sibling key.
    pub(in crate::pattern_plan) key: EdgeKeySpec,
    /// Concrete target shape.
    pub(in crate::pattern_plan) target: ExpandedPattern,
}

/// Single non-disjunctive concrete pattern ready for vocabulary lowering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::pattern_plan) struct ExpandedPattern {
    /// Explicit capture names attached directly to this node (including `@pattern` binds).
    pub(in crate::pattern_plan) binds: Vec<WordText>,
    /// Capture names aliased to this node by a `contains_self` self-match.
    pub(in crate::pattern_plan) self_aliases: Vec<WordText>,
    /// Concrete head kind selector.
    pub(in crate::pattern_plan) head: ExpandedHead,
    /// Element class.
    pub(in crate::pattern_plan) class: ElementClass,
    /// Optional spatial containment filter on a `line` root.
    pub(in crate::pattern_plan) spatial: WrittenSpatialFilter,
    /// Node-local properties.
    pub(in crate::pattern_plan) properties: Vec<NodeProperty>,
    /// Nested concrete edges.
    pub(in crate::pattern_plan) edges: Vec<ExpandedEdge>,
}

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
            let mut out = Vec::new();
            for word in list {
                if word.as_ref() == words::WILDCARD {
                    out.extend(all_for_class()?);
                    continue;
                }
                let index = vocabulary
                    .kinds
                    .iter()
                    .position(|item| item.as_ref() == word.as_ref())
                    .ok_or_else(|| PatternFault::Kind(word.clone()))?;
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
                kinds.retain(|code| !excluded.contains(code));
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
enum SelfMergeOutcome {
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
            .filter(|code| target_set.kinds.contains(code))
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
        let (binds, mut self_aliases) = if parent.binds.is_empty() {
            let mut aliases = parent.self_aliases.clone();
            aliases.extend(target.self_aliases.iter().cloned());
            (target.binds.clone(), aliases)
        } else {
            let mut aliases = parent.self_aliases.clone();
            aliases.extend(target.binds.iter().cloned());
            aliases.extend(target.self_aliases.iter().cloned());
            (parent.binds.clone(), aliases)
        };
        self_aliases.shrink_to_fit();
        let mut properties = parent.properties.clone();
        properties.extend(target.properties.iter().cloned());
        let mut edges = parent.edges.clone();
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
struct SelfExcludedShape(ExpandedPattern);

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
            .any(|code| target_set.kinds.contains(code));
        if !overlaps {
            return Ok(Self(parent.clone()));
        }
        if !target.properties.is_empty()
            || !target.edges.is_empty()
            || target.class != parent.class
        {
            return Err(PatternFault::Element);
        }
        let mut remaining = parent_set.kinds;
        remaining.retain(|code| !target_set.kinds.contains(code));
        if remaining.is_empty() {
            return Err(PatternFault::Element);
        }
        let mut updated = parent.clone();
        updated.head = ExpandedHead::Resolved(remaining);
        Ok(Self(updated))
    }
}

/// Map of `contains_self` self-match aliases (`alias -> canonical`) collected from one concrete tree.
pub(in crate::pattern_plan) struct SelfAliasMap(
    pub(in crate::pattern_plan) BTreeMap<WordText, WordText>,
);

impl From<&ExpandedPattern> for SelfAliasMap {
    fn from(root: &ExpandedPattern) -> Self {
        let mut map = BTreeMap::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if let Some(canonical) = node.binds.first() {
                for alias in &node.self_aliases {
                    drop(map.insert(alias.clone(), canonical.clone()));
                }
            }
            for edge in &node.edges {
                if edge.seal != Quantifier::Absent {
                    stack.push(&edge.target);
                }
            }
        }
        Self(map)
    }
}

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

/// Apply a field-rooted `field: contains_self` edge across parent branches.
struct AppliedFieldContainsSelf(Vec<ExpandedPattern>);

impl TryFrom<(Vec<ExpandedPattern>, &WordText, &PatternEdge, Vec<ExpandedPattern>)>
    for AppliedFieldContainsSelf
{
    type Error = PatternFault;

    fn try_from(
        (parents, field, edge, targets): (
            Vec<ExpandedPattern>,
            &WordText,
            &PatternEdge,
            Vec<ExpandedPattern>,
        ),
    ) -> Result<Self, Self::Error> {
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
            let mut out = parents;
            for parent in &mut out {
                for target in &targets {
                    parent.edges.push(ExpandedEdge {
                        axis: ExpandedAxis::Field(field.clone()),
                        through: PatternPath::Direct,
                        seal: Quantifier::Absent,
                        key: EdgeKeySpec::Unkeyed,
                        target: target.clone(),
                    });
                    parent.edges.push(ExpandedEdge {
                        axis: ExpandedAxis::Field(field.clone()),
                        through: PatternPath::Direct,
                        seal: Quantifier::Absent,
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
                                through: edge.through.clone(),
                                seal: Quantifier::Exists,
                                key: EdgeKeySpec::Unkeyed,
                                target: target.clone(),
                            }],
                        },
                    });
                }
            }
            return Ok(Self(out));
        }
        let mut out = Vec::new();
        for parent in &parents {
            for target in &targets {
                if out.len() + 2 > MAX_EXPANDED_BRANCHES {
                    return Err(PatternFault::Range);
                }
                let mut direct = parent.clone();
                direct.edges.push(ExpandedEdge {
                    axis: ExpandedAxis::Field(field.clone()),
                    through: PatternPath::Direct,
                    seal: Quantifier::Exists,
                    key: EdgeKeySpec::Unkeyed,
                    target: target.clone(),
                });
                out.push(direct);
                let mut desc = parent.clone();
                desc.edges.push(ExpandedEdge {
                    axis: ExpandedAxis::Field(field.clone()),
                    through: PatternPath::Direct,
                    seal: Quantifier::Exists,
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
                            through: edge.through.clone(),
                            seal: Quantifier::Exists,
                            key: EdgeKeySpec::Unkeyed,
                            target: target.clone(),
                        }],
                    },
                });
                out.push(desc);
            }
        }
        Ok(Self(out))
    }
}

/// Apply a standalone `contains_self` edge across parent branches.
struct AppliedContainsSelf(Vec<ExpandedPattern>);

impl
    TryFrom<(
        Vec<ExpandedPattern>,
        &PatternEdge,
        Vec<ExpandedPattern>,
        &KindVocabulary,
        Count,
    )> for AppliedContainsSelf
{
    type Error = PatternFault;

    fn try_from(
        (parents, edge, targets, vocabulary, node_count): (
            Vec<ExpandedPattern>,
            &PatternEdge,
            Vec<ExpandedPattern>,
            &KindVocabulary,
            Count,
        ),
    ) -> Result<Self, Self::Error> {
        if matches!(edge.through, PatternPath::Through(_))
            || !matches!(edge.seal, Quantifier::Exists | Quantifier::Absent)
        {
            return Err(PatternFault::Element);
        }
        if edge.seal == Quantifier::Absent {
            let mut out = Vec::with_capacity(parents.len());
            for parent in &parents {
                let mut updated = parent.clone();
                for target in &targets {
                    updated =
                        SelfExcludedShape::try_from((&updated, target, vocabulary, node_count))?.0;
                    updated.edges.push(ExpandedEdge {
                        axis: ExpandedAxis::Contains,
                        through: edge.through.clone(),
                        seal: Quantifier::Absent,
                        key: EdgeKeySpec::Unkeyed,
                        target: target.clone(),
                    });
                }
                out.push(updated);
            }
            return Ok(Self(out));
        }
        let mut out = Vec::new();
        for parent in &parents {
            for target in &targets {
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
                    through: edge.through.clone(),
                    seal: Quantifier::Exists,
                    key: EdgeKeySpec::Unkeyed,
                    target: target.clone(),
                });
                out.push(desc);
            }
        }
        Ok(Self(out))
    }
}

/// Apply one standard (non-`contains_self`) edge across parent branches.
struct AppliedStandardEdge(Vec<ExpandedPattern>);

impl TryFrom<(Vec<ExpandedPattern>, ExpandedAxis, &PatternEdge, Vec<ExpandedPattern>)>
    for AppliedStandardEdge
{
    type Error = PatternFault;

    fn try_from(
        (parents, axis, edge, targets): (
            Vec<ExpandedPattern>,
            ExpandedAxis,
            &PatternEdge,
            Vec<ExpandedPattern>,
        ),
    ) -> Result<Self, Self::Error> {
        match edge.seal {
            Quantifier::Absent => {
                let mut out = parents;
                for parent in &mut out {
                    for target in &targets {
                        parent.edges.push(ExpandedEdge {
                            axis: axis.clone(),
                            through: edge.through.clone(),
                            seal: Quantifier::Absent,
                            key: edge.key.clone(),
                            target: target.clone(),
                        });
                    }
                }
                Ok(Self(out))
            }
            Quantifier::Exists => {
                let mut out = Vec::new();
                for parent in &parents {
                    for target in &targets {
                        if out.len() + 1 > MAX_EXPANDED_BRANCHES {
                            return Err(PatternFault::Range);
                        }
                        let mut next = parent.clone();
                        next.edges.push(ExpandedEdge {
                            axis: axis.clone(),
                            through: edge.through.clone(),
                            seal: Quantifier::Exists,
                            key: edge.key.clone(),
                            target: target.clone(),
                        });
                        out.push(next);
                    }
                }
                Ok(Self(out))
            }
            Quantifier::First
            | Quantifier::Last
            | Quantifier::Count(_)
            | Quantifier::MoreThan(_) => {
                let [single] = targets.as_slice() else {
                    return Err(PatternFault::Element);
                };
                let mut out = parents;
                for parent in &mut out {
                    parent.edges.push(ExpandedEdge {
                        axis: axis.clone(),
                        through: edge.through.clone(),
                        seal: edge.seal,
                        key: edge.key.clone(),
                        target: single.clone(),
                    });
                }
                Ok(Self(out))
            }
        }
    }
}

/// Apply one `PatternEdge` across a current disjunction of parent shapes.
struct AppliedEdge(Vec<ExpandedPattern>);

impl
    TryFrom<(
        Vec<ExpandedPattern>,
        &PatternEdge,
        &MatchRule,
        &KindVocabulary,
        Count,
        &mut HashSet<WordText>,
    )> for AppliedEdge
{
    type Error = PatternFault;

    fn try_from(
        (parents, edge, rule, vocabulary, node_count, active): (
            Vec<ExpandedPattern>,
            &PatternEdge,
            &MatchRule,
            &KindVocabulary,
            Count,
            &mut HashSet<WordText>,
        ),
    ) -> Result<Self, Self::Error> {
        let ExpandedShapes(targets) =
            ExpandedShapes::try_from((&edge.target, rule, vocabulary, node_count, &mut *active))?;
        match &edge.axis {
            PatternAxis::FieldContainsSelf(field) => {
                Ok(Self(AppliedFieldContainsSelf::try_from((parents, field, edge, targets))?.0))
            }
            PatternAxis::ContainsSelf => Ok(Self(
                AppliedContainsSelf::try_from((parents, edge, targets, vocabulary, node_count))?.0,
            )),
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
                Ok(Self(AppliedStandardEdge::try_from((parents, axis, edge, targets))?.0))
            }
        }
    }
}

/// DNF expansion of a `WrittenPattern` into one or more concrete `ExpandedPattern`s.
pub(in crate::pattern_plan) struct ExpandedShapes(
    pub(in crate::pattern_plan) Vec<ExpandedPattern>,
);

impl TryFrom<(&WrittenPattern, &MatchRule, &KindVocabulary, Count, &mut HashSet<WordText>)>
    for ExpandedShapes
{
    type Error = PatternFault;

    fn try_from(
        (tree, rule, vocabulary, node_count, active): (
            &WrittenPattern,
            &MatchRule,
            &KindVocabulary,
            Count,
            &mut HashSet<WordText>,
        ),
    ) -> Result<Self, Self::Error> {
        let mut bases = match &tree.head {
            PatternHead::Reference(name) => {
                if !active.insert(name.clone()) {
                    return Err(PatternFault::Definition(name.clone()));
                }
                let definition = rule
                    .patterns
                    .iter()
                    .find(|def| def.name == *name)
                    .ok_or_else(|| PatternFault::Definition(name.clone()))?;
                let mut collected = Vec::new();
                for branch in std::iter::once(&definition.body).chain(&definition.alternatives) {
                    let expanded =
                        Self::try_from((branch, rule, vocabulary, node_count, &mut *active))?.0;
                    if collected.len() + expanded.len() > MAX_EXPANDED_BRANCHES {
                        return Err(PatternFault::Range);
                    }
                    collected.extend(expanded);
                }
                active.retain(|entry| entry != name);
                collected
            }
            PatternHead::Kinds(words) => vec![ExpandedPattern {
                binds: Vec::new(),
                self_aliases: Vec::new(),
                head: ExpandedHead::Kinds(words.clone()),
                class: tree.class,
                spatial: tree.spatial.clone(),
                properties: Vec::new(),
                edges: Vec::new(),
            }],
            PatternHead::Except(words) => vec![ExpandedPattern {
                binds: Vec::new(),
                self_aliases: Vec::new(),
                head: ExpandedHead::Except(words.clone()),
                class: tree.class,
                spatial: tree.spatial.clone(),
                properties: Vec::new(),
                edges: Vec::new(),
            }],
        };
        for base in &mut bases {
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
        }
        let mut out = Vec::new();
        for group in std::iter::once(&tree.edges).chain(&tree.edge_alternatives) {
            let mut acc = bases.clone();
            for edge in group {
                acc = AppliedEdge::try_from((
                    acc,
                    edge,
                    rule,
                    vocabulary,
                    node_count,
                    &mut *active,
                ))?
                .0;
            }
            if out.len() + acc.len() > MAX_EXPANDED_BRANCHES {
                return Err(PatternFault::Range);
            }
            out.extend(acc);
        }
        Ok(Self(out))
    }
}
