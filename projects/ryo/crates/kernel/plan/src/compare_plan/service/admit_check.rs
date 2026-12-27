//! Provider capability and physical dispatch admissibility checks shared by logical planning and `validate_query`.

use super::super::errors::ComparePlanError;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, MatchClause, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, Seal, Series, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{PropertySupport, ProviderCapabilities, SyntaxProperty};
use std::collections::BTreeMap;

/// Closed binary verdict for discriminator detection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DiscriminatorStatus {
    /// No indexable discriminator found.
    Absent,
    /// At least one indexable physical discriminator is present.
    Present,
}

/// Verify that `property` is supported by `capabilities` for `element`.
fn check_property_support(
    property: SyntaxProperty,
    element: MatchElement,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    if capabilities.supported_properties.support(property) == PropertySupport::Unsupported {
        return Err(ComparePlanError::UnsupportedProperty(property));
    }
    if element == MatchElement::Token
        && capabilities.token_properties.support(property) == PropertySupport::Unsupported
    {
        return Err(ComparePlanError::UnsupportedProperty(property));
    }
    Ok(())
}

/// Validate inline `StructuralTest::Fact` capabilities across a slice of tests.
fn check_tests_capabilities(
    tests: &[StructuralTest],
    element: MatchElement,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    for test in tests {
        if let StructuralTest::Fact { property, .. } = test
            && (capabilities.supported_properties.support(*property)
                == PropertySupport::Unsupported
                || (element == MatchElement::Token
                    && capabilities.token_properties.support(*property)
                        == PropertySupport::Unsupported))
        {
            return Err(ComparePlanError::UnsupportedProperty(*property));
        }
    }
    Ok(())
}

/// Validate inline `StructuralTest::Fact` capabilities across all wrapper branches of `through`.
fn check_through_capabilities(
    through: &EdgePath,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    if let EdgePath::ThroughAny(branches) = through {
        for test in branches.iter().flat_map(|branch| &branch.tests) {
            if let StructuralTest::Fact { property, .. } = test
                && capabilities.supported_properties.support(*property)
                    == PropertySupport::Unsupported
            {
                return Err(ComparePlanError::UnsupportedProperty(*property));
            }
        }
    }
    Ok(())
}

/// Worklist item for iterative `StructuralMatch` capability checking.
enum ShapeCapWork<'a> {
    /// Inspect one structural match node and enqueue its edges.
    Shape(&'a StructuralMatch),
    /// Inspect wrapper-branch tests attached to an edge.
    Through(&'a EdgePath),
}

/// Iteratively collect bound slot element categories and validate inline `StructuralTest::Fact` capabilities.
fn check_shape_capabilities(
    shape: &StructuralMatch,
    capabilities: ProviderCapabilities,
) -> Result<BTreeMap<usize, MatchElement>, ComparePlanError> {
    let mut slot_elements = BTreeMap::new();
    let mut stack = vec![ShapeCapWork::Shape(shape)];
    while let Some(item) = stack.pop() {
        match item {
            ShapeCapWork::Through(through) => {
                check_through_capabilities(through, capabilities)?;
            }
            ShapeCapWork::Shape(cur) => {
                match cur.capture {
                    CaptureMode::Project => {
                        slot_elements.extend([(0_usize, cur.element)]);
                    }
                    CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                        slot_elements.extend([(usize::from(slot), cur.element)]);
                    }
                    CaptureMode::Local => {}
                }
                check_tests_capabilities(&cur.tests, cur.element, capabilities)?;
                stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                    [
                        ShapeCapWork::Shape(&edge.target),
                        ShapeCapWork::Through(&edge.through),
                    ]
                }));
            }
        }
    }
    Ok(slot_elements)
}

/// Worklist item for iterative `MatchValue`/`Series` capability checking.
enum CapWork<'a> {
    /// Inspect a scalar or aggregate `MatchValue`.
    Value(&'a MatchValue),
    /// Inspect a `Series` expression inside an aggregate.
    Series(&'a Series),
}

/// Validate every `SyntaxProperty` read inside `value` against `capabilities`.
pub(in crate::compare_plan) fn check_value_capabilities(
    value: &MatchValue,
    slot_elements: &BTreeMap<usize, MatchElement>,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    let mut stack = vec![CapWork::Value(value)];
    while let Some(item) = stack.pop() {
        match item {
            CapWork::Value(cur) => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(prop)) => {
                    let elem = match slot_elements.get(&usize::from(*slot)) {
                        Some(&found) => found,
                        None => MatchElement::Node,
                    };
                    check_property_support(*prop, elem, capabilities)?;
                }
                MatchValue::Tuple(items) => {
                    stack.extend(items.iter().rev().map(CapWork::Value));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::CountMatches(inner, _)
                | MatchValue::DistinctMatches(inner, _)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => stack.push(CapWork::Value(inner)),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(CapWork::Value(rhs));
                    stack.push(CapWork::Value(lhs));
                }
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    stack.push(CapWork::Series(series));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Number(_)
                | MatchValue::Read(..)
                | MatchValue::Between(..)
                | MatchValue::LeadingGap(_)
                | MatchValue::TrailingGap(_)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..) => {}
            },
            CapWork::Series(series) => match series {
                Series::Start(_) => {}
                Series::Column(slot, prop) => {
                    let elem = match slot_elements.get(&usize::from(*slot)) {
                        Some(&found) => found,
                        None => MatchElement::Node,
                    };
                    check_property_support(*prop, elem, capabilities)?;
                }
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    stack.push(CapWork::Series(rhs));
                    stack.push(CapWork::Series(lhs));
                }
                Series::Value(inner) => stack.push(CapWork::Value(inner)),
            },
        }
    }
    Ok(())
}

/// Check whether `tests` supply a physical dispatch discriminator (exact text, regex, affix, or exact line).
fn shape_has_discriminator(shape: &StructuralMatch) -> DiscriminatorStatus {
    for test in &shape.tests {
        match test {
            StructuralTest::Source(_)
            | StructuralTest::Matches(_)
            | StructuralTest::Capture(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::Line(_) => return DiscriminatorStatus::Present,
            StructuralTest::SourceOneOf(words) if !words.is_empty() => {
                return DiscriminatorStatus::Present;
            }
            StructuralTest::SourceOneOf(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Tag(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::LineHead
            | StructuralTest::Fact { .. }
            | StructuralTest::Join { .. } => {}
        }
    }
    DiscriminatorStatus::Absent
}

/// Check whether a root condition provides a positive minimum-length, exact-line, or lexical discriminator on `root_slot`.
fn condition_discriminates_slot(cond: &MatchCondition, root_slot: usize) -> DiscriminatorStatus {
    match (&cond.left, cond.comparison, &cond.right) {
        (
            MatchValue::Read(slot, MatchProperty::Text),
            Comparison::Equal
            | Comparison::In
            | Comparison::Matches
            | Comparison::StartsWith
            | Comparison::EndsWith
            | Comparison::NotStartsWith,
            MatchValue::Bytes(_) | MatchValue::ByteSet(_),
        ) if usize::from(*slot) == root_slot => DiscriminatorStatus::Present,
        (
            MatchValue::Read(slot, MatchProperty::Line),
            Comparison::Equal,
            MatchValue::Number(num),
        ) if usize::from(*slot) == root_slot && i64::from(*num) >= 1_i64 => {
            DiscriminatorStatus::Present
        }
        (
            MatchValue::CharLen(inner),
            Comparison::Greater | Comparison::AtLeast | Comparison::Equal,
            MatchValue::Number(num),
        ) if matches!(inner.as_ref(), MatchValue::Read(slot, MatchProperty::Text) if usize::from(*slot) == root_slot) =>
        {
            let min_val = i64::from(*num);
            let positive = (cond.comparison == Comparison::Greater && min_val >= 0_i64)
                || (cond.comparison != Comparison::Greater && min_val >= 1_i64);
            if positive {
                DiscriminatorStatus::Present
            } else {
                DiscriminatorStatus::Absent
            }
        }
        (
            MatchValue::Subtract(lhs, rhs),
            Comparison::Greater | Comparison::AtLeast | Comparison::Equal,
            MatchValue::Number(num),
        ) if matches!(lhs.as_ref(), MatchValue::Read(slot, MatchProperty::End) if usize::from(*slot) == root_slot)
            && matches!(rhs.as_ref(), MatchValue::Read(slot, MatchProperty::Start) if usize::from(*slot) == root_slot) =>
        {
            let min_val = i64::from(*num);
            let positive = (cond.comparison == Comparison::Greater && min_val >= 0_i64)
                || (cond.comparison != Comparison::Greater && min_val >= 1_i64);
            if positive {
                DiscriminatorStatus::Present
            } else {
                DiscriminatorStatus::Absent
            }
        }
        _ => DiscriminatorStatus::Absent,
    }
}

/// Closed capture slot lookup for root dispatch-condition inspection.
#[derive(Clone, Copy)]
enum RootSlot {
    /// Root is not captured into a slot.
    Absent,
    /// Root is captured into this slot index.
    Slot(usize),
}

/// Resolve the capture slot bound by `root`, if any.
const fn root_capture_slot(root: &StructuralMatch) -> RootSlot {
    match root.capture {
        CaptureMode::Project => RootSlot::Slot(0_usize),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => RootSlot::Slot(slot.0),
        CaptureMode::Local => RootSlot::Absent,
    }
}

/// Enforce physical dispatch admissibility matching `DirectMatch` compiler rules (R2-P1-10).
fn check_dispatch_admissibility(clause: &MatchClause) -> Result<(), ComparePlanError> {
    match clause.root.element {
        MatchElement::Node | MatchElement::Element => {
            if clause.root.kinds.is_empty() {
                return Err(ComparePlanError::UnindexableClause);
            }
            Ok(())
        }
        MatchElement::File => Ok(()),
        MatchElement::Token if !clause.root.kinds.is_empty() => Ok(()),
        MatchElement::Token => {
            if shape_has_discriminator(&clause.root) == DiscriminatorStatus::Present {
                return Ok(());
            }
            if let RootSlot::Slot(slot) = root_capture_slot(&clause.root)
                && clause.conditions.iter().any(|cond| {
                    condition_discriminates_slot(cond, slot) == DiscriminatorStatus::Present
                })
            {
                return Ok(());
            }
            Err(ComparePlanError::UnindexableClause)
        }
        MatchElement::Line => {
            if shape_has_discriminator(&clause.root) == DiscriminatorStatus::Present {
                return Ok(());
            }
            if let RootSlot::Slot(slot) = root_capture_slot(&clause.root)
                && clause.conditions.iter().any(|cond| {
                    condition_discriminates_slot(cond, slot) == DiscriminatorStatus::Present
                })
            {
                return Ok(());
            }
            let has_neighbor_disc = clause.root.edges.iter().any(|edge| {
                matches!(edge.navigation, Navigation::Prev | Navigation::Next)
                    && edge.seal == Seal::Exists
                    && shape_has_discriminator(&edge.target) == DiscriminatorStatus::Present
            });
            if has_neighbor_disc {
                return Ok(());
            }
            Err(ComparePlanError::UnindexableClause)
        }
    }
}

/// Validate provider capabilities and physical dispatch admissibility for one lowered `MatchClause`.
///
/// Returns the map of captured slot indices to their `MatchElement` for downstream extract-column checks.
pub(in crate::compare_plan) fn validate_match_clause_admissibility(
    clause: &MatchClause,
    capabilities: ProviderCapabilities,
) -> Result<BTreeMap<usize, MatchElement>, ComparePlanError> {
    let slot_elements = check_shape_capabilities(&clause.root, capabilities)?;
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| &group.0)
            .flat_map(|branch| branch.iter()),
    ) {
        check_value_capabilities(&cond.left, &slot_elements, capabilities)?;
        check_value_capabilities(&cond.right, &slot_elements, capabilities)?;
    }
    check_dispatch_admissibility(clause)?;
    Ok(slot_elements)
}
