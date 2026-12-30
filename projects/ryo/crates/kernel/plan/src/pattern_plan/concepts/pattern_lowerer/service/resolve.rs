//! Vocabulary, wrapper, spatial-filter, and slot-allocation resolution helpers.

use super::super::types::{PropertyEnv, Resolution, VisibleInsert, WildcardPresence, WordKey};
use super::conditions_leaf;
use super::properties;
use crate::pattern_plan::concepts::expanded_shape::schema::{ExpandedHead, ExpandedPattern};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, EdgePath, LineSpatialFilter, MatchElement, MatchExtent, PatternFault, SpanBound,
    StructuralMatch, StructuralTest, Wrapper, WrapperBranch, WrapperField as PlanWrapperField,
};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{FieldCode, KindBits, KindVocabulary};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{
    CaptureName, ElementClass, NodeProperty, WrittenExtent, WrittenSpatialFilter,
    WrittenWrapperField,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Resolve one vocabulary kind code by word.
fn lookup_kind(vocabulary: &KindVocabulary, word: &WordText) -> Result<KindBits, PatternFault> {
    let index = vocabulary
        .kinds
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Kind(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(KindBits::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve one grammar-node vocabulary kind code (`index < node_count`).
fn lookup_node_kind(
    vocabulary: &KindVocabulary,
    node_count: Count,
    word: &WordText,
) -> Result<KindBits, PatternFault> {
    let kind = lookup_kind(vocabulary, word)?;
    if usize::from(u16::from(kind)) >= usize::from(node_count) {
        return Err(PatternFault::Element);
    }
    Ok(kind)
}

/// Resolve one edge-role field code by word.
pub(super) fn lookup_field(
    vocabulary: &KindVocabulary,
    word: &WordText,
) -> Result<FieldCode, PatternFault> {
    let index = vocabulary
        .fields
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Field(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(FieldCode::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Insert a capture name into the visible join-target set, returning whether it was newly added.
pub(super) fn insert_visible(visible: &mut FxHashSet<WordText>, name: &WordText) -> VisibleInsert {
    if visible.contains(name) {
        VisibleInsert::AlreadyPresent
    } else {
        visible.extend([name.clone()]);
        VisibleInsert::Inserted
    }
}

/// Lower a written clause extent bound to indexed capture slots.
pub(super) fn resolve_extent(
    extent: &WrittenExtent,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) -> MatchExtent {
    let mut slot = |other: &WordText| conditions_leaf::assign_slot(names, aliases, other);
    let (s0, e0) = (SpanBound::Start(Count(0)), SpanBound::End(Count(0)));
    match extent {
        WrittenExtent::ThroughLine(other) => {
            MatchExtent::Bounds(s0, SpanBound::NextLine(slot(other)))
        }
        WrittenExtent::Until(other) => MatchExtent::Bounds(s0, SpanBound::Start(slot(other))),
        WrittenExtent::Since(other) => MatchExtent::Bounds(e0, SpanBound::End(slot(other))),
        WrittenExtent::LineUntil(other) => MatchExtent::Bounds(
            SpanBound::LineStart(Count(0)),
            SpanBound::Start(slot(other)),
        ),
        WrittenExtent::Gap(other) => MatchExtent::Bounds(e0, SpanBound::Start(slot(other))),
        WrittenExtent::First => MatchExtent::First,
        WrittenExtent::Exclude(CaptureName::Anonymous) => MatchExtent::Exclude(0_usize.into()),
        WrittenExtent::Exclude(CaptureName::Named(key)) => MatchExtent::Exclude(slot(key)),
        WrittenExtent::ExcludeSpan(other) => MatchExtent::ExcludeSpan(slot(other)),
        WrittenExtent::Single => MatchExtent::Single,
        WrittenExtent::Line => MatchExtent::Line,
        WrittenExtent::Span(other) => MatchExtent::Span(slot(other)),
        WrittenExtent::Keyed(other) => MatchExtent::Keyed(slot(other)),
    }
}

/// Pre-allocate dense capture slots for all inline joins across `tree`.
pub(super) fn collect_join_slots(
    tree: &ExpandedPattern,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) {
    let mut stack = vec![tree];
    while let Some(node) = stack.pop() {
        node.properties.iter().for_each(|prop| {
            if let NodeProperty::Join { other, .. } = prop {
                conditions_leaf::record_slot(names, aliases, other);
            }
        });
        stack.extend(node.edges.iter().rev().map(|edge| &edge.target));
    }
}

/// Parse a non-negative `Count` from an `Integer` quantifier bound.
pub(super) fn parse_count(value: Integer) -> Result<Count, PatternFault> {
    match usize::try_from(i64::from(value)) {
        Ok(parsed) => Ok(Count::from(parsed)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve a reusable wrapper step into `EdgePath::Through` or `EdgePath::ThroughAny`.
pub(super) fn resolve_wrapper(
    scope: &Resolution<'_>,
    name: &WordText,
) -> Result<EdgePath, PatternFault> {
    let step = scope
        .defs
        .steps
        .iter()
        .find(|def| def.name == *name)
        .ok_or_else(|| PatternFault::Definition(name.clone()))?;
    if step.alternatives.is_empty()
        && step.first_branch.properties.is_empty()
        && let WrittenWrapperField::Named(field) = &step.first_branch.field
    {
        return Ok(EdgePath::Through(Wrapper {
            kind: lookup_node_kind(scope.vocabulary, scope.node_count, &step.first_branch.kind)?,
            field: lookup_field(scope.vocabulary, field)?,
        }));
    }
    let empty_aliases = BTreeMap::new();
    let empty_visible = FxHashSet::with_hasher(FxBuildHasher);
    let prop_env = PropertyEnv {
        vocabulary: scope.vocabulary,
        node_count: scope.node_count,
        consts: scope.defs.consts,
        names: &[],
        aliases: &empty_aliases,
        visible: &empty_visible,
    };
    let mut branches = Vec::with_capacity(1 + step.alternatives.len());
    let mut guard_shape = StructuralMatch {
        element: MatchElement::Node,
        kinds: Vec::with_capacity(1),
        line_spatial: LineSpatialFilter::Any,
        tests: Vec::new(),
        edges: Vec::new(),
        capture: CaptureMode::Local,
    };
    if step.alternatives.is_empty() {
        let branch = &step.first_branch;
        let Some(kind_idx) = scope
            .vocabulary
            .kinds
            .iter()
            .position(|item| item.as_ref() == branch.kind.as_ref())
        else {
            return Err(PatternFault::Kind(branch.kind.clone()));
        };
        if kind_idx >= usize::from(scope.node_count) {
            return Err(PatternFault::Element);
        }
        let Ok(kind_raw) = u16::try_from(kind_idx) else {
            return Err(PatternFault::Range);
        };
        let kind = KindBits::from(kind_raw);
        let field = match &branch.field {
            WrittenWrapperField::Named(word) => {
                let Some(field_idx) = scope
                    .vocabulary
                    .fields
                    .iter()
                    .position(|item| item.as_ref() == word.as_ref())
                else {
                    return Err(PatternFault::Field(word.clone()));
                };
                let Ok(field_raw) = u16::try_from(field_idx) else {
                    return Err(PatternFault::Range);
                };
                PlanWrapperField::Field(FieldCode::from(field_raw))
            }
            WrittenWrapperField::Any => PlanWrapperField::Any,
        };
        guard_shape.kinds.push(kind);
        properties::apply_properties(&prop_env, branch.properties.as_slice(), &mut guard_shape)?;
        branches.push(WrapperBranch {
            kind,
            field,
            tests: std::mem::take(&mut guard_shape.tests),
        });
        return Ok(EdgePath::ThroughAny(branches));
    }
    let mut kind_map: FxHashMap<WordKey<'_>, Count> =
        FxHashMap::with_capacity_and_hasher(scope.vocabulary.kinds.len(), FxBuildHasher);
    kind_map.extend(
        scope
            .vocabulary
            .kinds
            .iter()
            .enumerate()
            .rev()
            .map(|(index, item)| (WordKey(item.as_ref()), Count(index))),
    );
    let mut field_map: FxHashMap<WordKey<'_>, Count> =
        FxHashMap::with_capacity_and_hasher(scope.vocabulary.fields.len(), FxBuildHasher);
    field_map.extend(
        scope
            .vocabulary
            .fields
            .iter()
            .enumerate()
            .rev()
            .map(|(index, item)| (WordKey(item.as_ref()), Count(index))),
    );
    let mut unknown_kind = ControlFlow::Continue(());
    let mut unknown_field = ControlFlow::Continue(());
    for branch in std::iter::once(&step.first_branch).chain(&step.alternatives) {
        let Some(&kind_idx) = kind_map.get(&WordKey(branch.kind.as_ref())) else {
            unknown_kind = ControlFlow::Break(&branch.kind);
            break;
        };
        if kind_idx.0 >= usize::from(scope.node_count) {
            return Err(PatternFault::Element);
        }
        let Ok(kind_raw) = u16::try_from(kind_idx.0) else {
            return Err(PatternFault::Range);
        };
        let kind = KindBits::from(kind_raw);
        let field = match &branch.field {
            WrittenWrapperField::Named(word) => {
                let Some(&field_idx) = field_map.get(&WordKey(word.as_ref())) else {
                    unknown_field = ControlFlow::Break(word);
                    break;
                };
                let Ok(field_raw) = u16::try_from(field_idx.0) else {
                    return Err(PatternFault::Range);
                };
                PlanWrapperField::Field(FieldCode::from(field_raw))
            }
            WrittenWrapperField::Any => PlanWrapperField::Any,
        };
        guard_shape.kinds.clear();
        guard_shape.kinds.shrink_to(1_usize);
        guard_shape.kinds.push(kind);
        properties::apply_properties(&prop_env, branch.properties.as_slice(), &mut guard_shape)?;
        branches.push(WrapperBranch {
            kind,
            field,
            tests: std::mem::take(&mut guard_shape.tests),
        });
    }
    if let ControlFlow::Break(word) = unknown_kind {
        return Err(PatternFault::Kind(word.clone()));
    }
    if let ControlFlow::Break(word) = unknown_field {
        return Err(PatternFault::Field(word.clone()));
    }
    Ok(EdgePath::ThroughAny(branches))
}

/// Find the first escaping user capture slot inside a `StructuralMatch` subtree.
pub(super) fn first_capture(shape: &StructuralMatch) -> ControlFlow<Count> {
    match shape.capture {
        CaptureMode::Project => return ControlFlow::Break(Count(0)),
        CaptureMode::Operand(index) => return ControlFlow::Break(index),
        CaptureMode::Local | CaptureMode::KeyOnly(_) => {}
    }
    if shape.edges.is_empty() {
        return ControlFlow::Continue(());
    }
    let mut stack: Vec<&StructuralMatch> =
        shape.edges.iter().rev().map(|edge| &edge.target).collect();
    while let Some(current) = stack.pop() {
        match current.capture {
            CaptureMode::Project => return ControlFlow::Break(Count(0)),
            CaptureMode::Operand(index) => return ControlFlow::Break(index),
            CaptureMode::Local | CaptureMode::KeyOnly(_) => {
                stack.extend(current.edges.iter().rev().map(|edge| &edge.target));
            }
        }
    }
    ControlFlow::Continue(())
}

/// Resolve sorted, deduplicated vocabulary kind codes for an element class and word list.
pub(super) fn resolve_kinds(
    vocabulary: &KindVocabulary,
    node_count: Count,
    class: ElementClass,
    word_list: &[WordText],
) -> Result<Vec<KindBits>, PatternFault> {
    if let [single] = word_list
        && single.as_ref() != words::WILDCARD
    {
        let Some(index) = vocabulary
            .kinds
            .iter()
            .position(|item| item.as_ref() == single.as_ref())
        else {
            return Err(PatternFault::Kind(single.clone()));
        };
        let Ok(code) = u16::try_from(index) else {
            return Err(PatternFault::Range);
        };
        if class != ElementClass::Element
            && (index < usize::from(node_count)) != (class == ElementClass::Node)
        {
            return Err(PatternFault::Element);
        }
        return Ok(vec![KindBits::from(code)]);
    }
    let mut kinds = Vec::with_capacity(word_list.len());
    let mut wildcard = WildcardPresence::Absent;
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
    let mut unknown = ControlFlow::Continue(());
    for word in word_list {
        if word.as_ref() == words::WILDCARD {
            if matches!(class, ElementClass::File | ElementClass::Line) {
                return Err(PatternFault::Element);
            }
            wildcard = WildcardPresence::Present;
            continue;
        }
        let Some(&index) = kind_map.get(&WordKey(word.as_ref())) else {
            unknown = ControlFlow::Break(word);
            break;
        };
        let Ok(code) = u16::try_from(index.0) else {
            return Err(PatternFault::Range);
        };
        if class != ElementClass::Element
            && (index.0 < usize::from(node_count)) != (class == ElementClass::Node)
        {
            return Err(PatternFault::Element);
        }
        kinds.push(KindBits::from(code));
    }
    if let ControlFlow::Break(word) = unknown {
        return Err(PatternFault::Kind(word.clone()));
    }
    if wildcard == WildcardPresence::Present {
        let boundary = usize::from(node_count);
        let range = match class {
            ElementClass::Element => 0..vocabulary.kinds.len(),
            ElementClass::Node => 0..boundary,
            ElementClass::Token => boundary..vocabulary.kinds.len(),
            ElementClass::File | ElementClass::Line => return Err(PatternFault::Element),
        };
        kinds.reserve(range.len());
        for index in range {
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            kinds.push(KindBits::from(code));
        }
    }
    kinds.sort_unstable();
    kinds.dedup();
    Ok(kinds)
}

/// Intersect or insert an operator tag constraint in `tests`.
pub(super) fn refine_tag(tests: &mut Vec<StructuralTest>, wanted: &[KindBits]) {
    if let Some(StructuralTest::Tag(tags)) = tests
        .iter_mut()
        .find(|constraint| matches!(constraint, StructuralTest::Tag(_)))
    {
        let mut sorted = wanted.to_vec();
        sorted.sort_unstable();
        tags.retain(|kind| sorted.binary_search(kind).is_ok());
    } else {
        tests.push(StructuralTest::Tag(wanted.to_vec()));
    }
}

/// Resolve an optional spatial containment filter on a `line` shape.
pub(super) fn resolve_line_spatial(
    vocabulary: &KindVocabulary,
    node_count: Count,
    class: ElementClass,
    spatial: &WrittenSpatialFilter,
) -> Result<LineSpatialFilter, PatternFault> {
    match spatial {
        WrittenSpatialFilter::Any => Ok(LineSpatialFilter::Any),
        WrittenSpatialFilter::Outside(word_list) | WrittenSpatialFilter::Inside(word_list) => {
            if class != ElementClass::Line || word_list.is_empty() {
                return Err(PatternFault::Element);
            }
            let mut resolved = Vec::with_capacity(word_list.len());
            if let [single] = word_list.as_slice() {
                let Some(index) = vocabulary
                    .kinds
                    .iter()
                    .position(|item| item.as_ref() == single.as_ref())
                else {
                    return Err(PatternFault::Kind(single.clone()));
                };
                if index >= usize::from(node_count) {
                    return Err(PatternFault::Element);
                }
                let Ok(code) = u16::try_from(index) else {
                    return Err(PatternFault::Range);
                };
                resolved.push(KindBits::from(code));
            } else {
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
                let mut unknown = ControlFlow::Continue(());
                for word in word_list {
                    let Some(&index) = kind_map.get(&WordKey(word.as_ref())) else {
                        unknown = ControlFlow::Break(word);
                        break;
                    };
                    if index.0 >= usize::from(node_count) {
                        return Err(PatternFault::Element);
                    }
                    let Ok(code) = u16::try_from(index.0) else {
                        return Err(PatternFault::Range);
                    };
                    resolved.push(KindBits::from(code));
                }
                if let ControlFlow::Break(word) = unknown {
                    return Err(PatternFault::Kind(word.clone()));
                }
            }
            resolved.sort_unstable();
            resolved.dedup();
            Ok(if matches!(spatial, WrittenSpatialFilter::Outside(_)) {
                LineSpatialFilter::Outside(resolved)
            } else {
                LineSpatialFilter::Inside(resolved)
            })
        }
    }
}

/// Resolve sorted vocabulary kind codes for an `ExpandedHead` (empty for wildcard).
pub(super) fn resolve_expanded_kinds(
    vocabulary: &KindVocabulary,
    node_count: Count,
    class: ElementClass,
    head: &ExpandedHead,
) -> Result<Vec<KindBits>, PatternFault> {
    match head {
        ExpandedHead::Resolved(codes) => Ok(codes.clone()),
        ExpandedHead::Kinds(word_list) => {
            let resolved = resolve_kinds(vocabulary, node_count, class, word_list.as_slice())?;
            if word_list
                .iter()
                .any(|word| word.as_ref() == words::WILDCARD)
            {
                return Ok(Vec::new());
            }
            Ok(resolved)
        }
        ExpandedHead::Except(word_list) => {
            let excluded = resolve_kinds(vocabulary, node_count, class, word_list.as_slice())?;
            let wildcard = [WordText::from(words::WILDCARD.to_owned())];
            let mut all = resolve_kinds(vocabulary, node_count, class, &wildcard[..])?;
            all.retain(|kind| excluded.binary_search(kind).is_err());
            Ok(all)
        }
    }
}
