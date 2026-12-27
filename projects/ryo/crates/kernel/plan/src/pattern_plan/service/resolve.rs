//! Vocabulary, wrapper, spatial-filter, and slot-allocation resolution helpers for `pattern_plan`.

use super::Resolution;
use crate::pattern_plan::concepts::conditions::schema::AssignedSlot;
use crate::pattern_plan::concepts::expand::schema::{ExpandedHead, ExpandedPattern};
use crate::pattern_plan::concepts::properties::schema::{AppliedProperties, PropertyEnv};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{
    CaptureMode, EdgePath, LineSpatialFilter, MatchElement, MatchExtent, PatternFault, SpanBound,
    StructuralMatch, StructuralTest, Wrapper, WrapperBranch, WrapperField as PlanWrapperField,
};
use rustc_hash::FxHashSet;
use ryo_relations::cells::types::Integer;
use ryo_ryoql::pattern::types::{
    CaptureName, ElementClass, NodeProperty, WrittenExtent, WrittenSpatialFilter,
    WrittenWrapperField,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::{FieldCode, KindBits};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::ControlFlow;

/// Lower a written clause extent into indexed capture slots.
pub(super) fn resolve_extent(
    extent: &WrittenExtent,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) -> MatchExtent {
    let mut slot = |other: &WordText| AssignedSlot::from((&mut *names, aliases, other)).0;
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

/// Pre-allocate dense capture slots for inline joins on one node.
fn collect_node_join_slots(
    node: &ExpandedPattern,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) {
    for prop in &node.properties {
        if let NodeProperty::Join { other, .. } = prop {
            let AssignedSlot(_) = AssignedSlot::from((&mut *names, aliases, other));
        }
    }
}

/// Pre-allocate dense capture slots for outer/sibling bindings referenced by inline joins.
pub(super) fn collect_join_slots(
    tree: &ExpandedPattern,
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
) {
    collect_node_join_slots(tree, names, aliases);
    if tree.edges.is_empty() {
        return;
    }
    let mut stack: Vec<&ExpandedPattern> =
        tree.edges.iter().rev().map(|edge| &edge.target).collect();
    while let Some(node) = stack.pop() {
        collect_node_join_slots(node, names, aliases);
        stack.extend(node.edges.iter().rev().map(|edge| &edge.target));
    }
}

/// Reject negative values and architecture-dependent overflow.
pub(super) fn count(value: Integer) -> Result<Count, PatternFault> {
    match usize::try_from(i64::from(value)) {
        Ok(parsed) => Ok(Count::from(parsed)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve exact spelling without interning.
fn resolve_kind(scope: &Resolution<'_>, word: &WordText) -> Result<KindBits, PatternFault> {
    let index = scope
        .vocabulary
        .kinds
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Kind(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(KindBits::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve a kind that must belong to the grammar `Node` partition.
fn resolve_node_kind(scope: &Resolution<'_>, word: &WordText) -> Result<KindBits, PatternFault> {
    let kind = resolve_kind(scope, word)?;
    if usize::from(u16::from(kind)) >= usize::from(scope.node_count) {
        return Err(PatternFault::Element);
    }
    Ok(kind)
}

/// Resolve only edge-role spellings.
pub(super) fn resolve_field(
    scope: &Resolution<'_>,
    word: &WordText,
) -> Result<FieldCode, PatternFault> {
    let index = scope
        .vocabulary
        .fields
        .iter()
        .position(|item| item.as_ref() == word.as_ref())
        .ok_or_else(|| PatternFault::Field(word.clone()))?;
    match u16::try_from(index) {
        Ok(code) => Ok(FieldCode::from(code)),
        Err(..) => Err(PatternFault::Range),
    }
}

/// Resolve an independently reusable wrapper step (single, multi-branch, unfielded, or predicated).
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
            kind: resolve_node_kind(scope, &step.first_branch.kind)?,
            field: resolve_field(scope, field)?,
        }));
    }
    let empty_aliases = BTreeMap::new();
    let empty_visible = FxHashSet::default();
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
    for branch in std::iter::once(&step.first_branch).chain(&step.alternatives) {
        let kind = resolve_node_kind(scope, &branch.kind)?;
        let field = match &branch.field {
            WrittenWrapperField::Named(word) => {
                PlanWrapperField::Field(resolve_field(scope, word)?)
            }
            WrittenWrapperField::Any => PlanWrapperField::Any,
        };
        guard_shape.kinds.clear();
        guard_shape.kinds.push(kind);
        guard_shape.tests.clear();
        let AppliedProperties = AppliedProperties::try_from((
            &prop_env,
            branch.properties.as_slice(),
            &mut guard_shape,
        ))?;
        branches.push(WrapperBranch {
            kind,
            field,
            tests: std::mem::take(&mut guard_shape.tests),
        });
    }
    Ok(EdgePath::ThroughAny(branches))
}

/// Allocate an internal key-only slot when an anonymous node participates in an explicit `by <prop>` key.
pub(super) fn ensure_key_slot(scope: &mut Resolution<'_>, shape: &mut StructuralMatch) -> Count {
    match shape.capture {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
        CaptureMode::Local => {
            let index = Count::from(scope.names.len());
            let mut label = String::with_capacity(24);
            label.push_str("__key_slot_");
            if write!(label, "{}", usize::from(index)).is_err() {
                // Writing to an in-memory String is infallible.
            }
            let synthetic = WordText::from(label);
            scope.names.push(synthetic);
            shape.capture = CaptureMode::KeyOnly(index);
            index
        }
    }
}

/// Identify the first escaping user capture inside a reduction.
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

/// Whether a wildcard spelling (`_`) appeared while resolving kind words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WildcardPresence {
    /// No wildcard encountered.
    Absent,
    /// Wildcard encountered; expand full class range after word validation.
    Present,
}

/// Expand wildcard alternatives only inside their declared element class.
pub(super) fn resolve_kinds(
    scope: &Resolution<'_>,
    class: ElementClass,
    words: &[WordText],
) -> Result<Vec<KindBits>, PatternFault> {
    let mut kinds = Vec::new();
    let mut wildcard = WildcardPresence::Absent;
    for word in words {
        if word.as_ref() == words::WILDCARD {
            if matches!(class, ElementClass::File | ElementClass::Line) {
                return Err(PatternFault::Element);
            }
            wildcard = WildcardPresence::Present;
            continue;
        }
        let kind = resolve_kind(scope, word)?;
        if class != ElementClass::Element
            && (usize::from(u16::from(kind)) < usize::from(scope.node_count))
                != (class == ElementClass::Node)
        {
            return Err(PatternFault::Element);
        }
        kinds.push(kind);
    }
    if wildcard == WildcardPresence::Present {
        let boundary = usize::from(scope.node_count);
        let range = match class {
            ElementClass::Element => 0..scope.vocabulary.kinds.len(),
            ElementClass::Node => 0..boundary,
            ElementClass::Token => boundary..scope.vocabulary.kinds.len(),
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

/// Repeated constraints on a single operator intersect in one dispatch tag.
pub(super) fn refine_tag(tests: &mut Vec<StructuralTest>, wanted: &[KindBits]) {
    if let Some(StructuralTest::Tag(tags)) = tests
        .iter_mut()
        .find(|constraint| matches!(constraint, StructuralTest::Tag(_)))
    {
        tags.retain(|kind| wanted.contains(kind));
    } else {
        tests.push(StructuralTest::Tag(wanted.to_vec()));
    }
}

/// Resolve optional spatial `outside(...)` / `inside(...)` containment filter on a `line` shape.
pub(super) fn resolve_line_spatial(
    scope: &Resolution<'_>,
    class: ElementClass,
    spatial: &WrittenSpatialFilter,
) -> Result<LineSpatialFilter, PatternFault> {
    match spatial {
        WrittenSpatialFilter::Any => Ok(LineSpatialFilter::Any),
        WrittenSpatialFilter::Outside(words) | WrittenSpatialFilter::Inside(words) => {
            if class != ElementClass::Line || words.is_empty() {
                return Err(PatternFault::Element);
            }
            let mut resolved = words
                .iter()
                .map(|word| resolve_node_kind(scope, word))
                .collect::<Result<Vec<_>, _>>()?;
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

/// Resolve an `ExpandedHead` into sorted vocabulary kind codes (empty for wildcard).
pub(super) fn resolve_expanded_kinds(
    scope: &Resolution<'_>,
    class: ElementClass,
    head: &ExpandedHead,
) -> Result<Vec<KindBits>, PatternFault> {
    match head {
        ExpandedHead::Resolved(codes) => Ok(codes.clone()),
        ExpandedHead::Kinds(words) => {
            let mut resolved = resolve_kinds(scope, class, words)?;
            if words.iter().any(|word| word.as_ref() == words::WILDCARD) {
                resolved.clear();
            }
            Ok(resolved)
        }
        ExpandedHead::Except(words) => {
            let excluded = resolve_kinds(scope, class, words)?;
            let mut all =
                resolve_kinds(scope, class, &[WordText::from(words::WILDCARD.to_owned())])?;
            all.retain(|kind| excluded.binary_search(kind).is_err());
            Ok(all)
        }
    }
}
