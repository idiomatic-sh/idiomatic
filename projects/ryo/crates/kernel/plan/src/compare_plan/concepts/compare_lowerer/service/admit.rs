//! Provider capability and physical dispatch admissibility checks for Stage-1 match clauses.

use super::super::super::super::errors::ComparePlanError;
use super::super::types::{CapWork, DiscriminatorStatus, RootSlot, ShapeCapWork};
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, MatchClause, MatchCondition, MatchElement, MatchProperty,
    MatchValue, Navigation, Seal, Series, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{PropertySupport, ProviderCapabilities, SyntaxProperty};
use ryo_relations::table::types::Count;
use std::collections::BTreeMap;

/// Extract the capture slot of a clause root if captured.
fn root_slot(root: &StructuralMatch) -> RootSlot {
    match root.capture {
        CaptureMode::Project => RootSlot::Slot(Count::ZERO),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => RootSlot::Slot(slot),
        CaptureMode::Local => RootSlot::Absent,
    }
}

/// Verify that `property` is supported by `capabilities` for `element`.
fn check_property_support(
    property: SyntaxProperty,
    element: MatchElement,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    if capabilities.supported_properties[property] == PropertySupport::Unsupported {
        return Err(ComparePlanError::UnsupportedProperty(property));
    }
    if element == MatchElement::Token
        && capabilities.token_properties[property] == PropertySupport::Unsupported
    {
        return Err(ComparePlanError::UnsupportedProperty(property));
    }
    Ok(())
}

/// Verify that all inline `StructuralTest::Fact` checks in `tests` are supported.
fn check_tests_capabilities(
    tests: &[StructuralTest],
    element: MatchElement,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    for test in tests {
        if let StructuralTest::Fact { property, .. } = test {
            check_property_support(*property, element, capabilities)?;
        }
    }
    Ok(())
}

/// Verify that all inline `StructuralTest::Fact` checks across wrapper branches of `through` are supported.
fn check_through_capabilities(
    through: &EdgePath,
    capabilities: ProviderCapabilities,
) -> Result<(), ComparePlanError> {
    if let EdgePath::ThroughAny(branches) = through {
        for test in branches.iter().flat_map(|branch| &branch.tests) {
            if let StructuralTest::Fact { property, .. } = test
                && capabilities.supported_properties[*property] == PropertySupport::Unsupported
            {
                return Err(ComparePlanError::UnsupportedProperty(*property));
            }
        }
    }
    Ok(())
}

/// Verify that every `SyntaxProperty` read inside `value` is supported by `capabilities`.
pub(super) fn check_value_capabilities<'a>(
    value: &'a MatchValue,
    slot_elements: &BTreeMap<Count, MatchElement>,
    capabilities: ProviderCapabilities,
    stack: &mut Vec<CapWork<'a>>,
) -> Result<(), ComparePlanError> {
    stack.clear();
    stack.push(CapWork::Value(value));
    while let Some(item) = stack.pop() {
        match item {
            CapWork::Value(cur) => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(prop)) => {
                    let elem = match slot_elements.get(slot) {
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
                    let elem = match slot_elements.get(slot) {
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

/// Check whether one `StructuralMatch`'s inline tests contain a physical discriminator.
fn shape_discriminator(shape: &StructuralMatch) -> DiscriminatorStatus {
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
            | StructuralTest::Op(_)
            | StructuralTest::ExcludeOp(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::ExcludeSource(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::LineHead
            | StructuralTest::Fact { .. }
            | StructuralTest::Join { .. } => {}
        }
    }
    DiscriminatorStatus::Absent
}

/// Check whether one root `MatchCondition` on `root_slot` supplies a physical discriminator.
fn condition_discriminator(cond: &MatchCondition, slot_id: Count) -> DiscriminatorStatus {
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
        ) if *slot == slot_id => DiscriminatorStatus::Present,
        (
            MatchValue::Read(slot, MatchProperty::Line),
            Comparison::Equal,
            MatchValue::Number(num),
        ) if *slot == slot_id && i64::from(*num) >= 1_i64 => DiscriminatorStatus::Present,
        (
            MatchValue::CharLen(inner),
            Comparison::Greater | Comparison::AtLeast | Comparison::Equal,
            MatchValue::Number(num),
        ) if matches!(inner.as_ref(), MatchValue::Read(slot, MatchProperty::Text) if *slot == slot_id) =>
        {
            let min_val = i64::from(*num);
            if (cond.comparison == Comparison::Greater && min_val >= 0_i64)
                || (cond.comparison != Comparison::Greater && min_val >= 1_i64)
            {
                DiscriminatorStatus::Present
            } else {
                DiscriminatorStatus::Absent
            }
        }
        (
            MatchValue::Subtract(lhs, rhs),
            Comparison::Greater | Comparison::AtLeast | Comparison::Equal,
            MatchValue::Number(num),
        ) if matches!(lhs.as_ref(), MatchValue::Read(slot, MatchProperty::End) if *slot == slot_id)
            && matches!(rhs.as_ref(), MatchValue::Read(slot, MatchProperty::Start) if *slot == slot_id) =>
        {
            let min_val = i64::from(*num);
            if (cond.comparison == Comparison::Greater && min_val >= 0_i64)
                || (cond.comparison != Comparison::Greater && min_val >= 1_i64)
            {
                DiscriminatorStatus::Present
            } else {
                DiscriminatorStatus::Absent
            }
        }
        _ => DiscriminatorStatus::Absent,
    }
}

/// Check physical dispatch admissibility of a `MatchClause`'s root element.
fn check_root_dispatch(clause: &MatchClause) -> Result<(), ComparePlanError> {
    match clause.root.element {
        MatchElement::Node | MatchElement::Element => {
            if clause.root.kinds.is_empty() {
                return Err(ComparePlanError::UnindexableClause);
            }
        }
        MatchElement::File => {}
        MatchElement::Token if !clause.root.kinds.is_empty() => {}
        MatchElement::Token => {
            let root_disc = shape_discriminator(&clause.root);
            let cond_disc = match root_slot(&clause.root) {
                RootSlot::Slot(slot) => clause.conditions.iter().any(|cond| {
                    condition_discriminator(cond, slot) == DiscriminatorStatus::Present
                }),
                RootSlot::Absent => false,
            };
            if root_disc != DiscriminatorStatus::Present && !cond_disc {
                return Err(ComparePlanError::UnindexableClause);
            }
        }
        MatchElement::Line => {
            let root_disc = shape_discriminator(&clause.root);
            let cond_disc = match root_slot(&clause.root) {
                RootSlot::Slot(slot) => clause.conditions.iter().any(|cond| {
                    condition_discriminator(cond, slot) == DiscriminatorStatus::Present
                }),
                RootSlot::Absent => false,
            };
            let neighbor_disc = clause.root.edges.iter().any(|edge| {
                matches!(edge.navigation, Navigation::Prev | Navigation::Next)
                    && edge.seal == Seal::Exists
                    && shape_discriminator(&edge.target) == DiscriminatorStatus::Present
            });
            if root_disc != DiscriminatorStatus::Present && !cond_disc && !neighbor_disc {
                return Err(ComparePlanError::UnindexableClause);
            }
        }
    }
    Ok(())
}

/// Enforce provider capabilities and physical dispatch admissibility on one `MatchClause`,
/// returning its validated capture-slot element table.
pub(super) fn admit_match_clause(
    clause: &MatchClause,
    capabilities: ProviderCapabilities,
) -> Result<BTreeMap<Count, MatchElement>, ComparePlanError> {
    let mut slot_elements = BTreeMap::new();
    let mut stack = vec![ShapeCapWork::Shape(&clause.root)];
    while let Some(item) = stack.pop() {
        match item {
            ShapeCapWork::Through(through) => {
                check_through_capabilities(through, capabilities)?;
            }
            ShapeCapWork::Shape(cur) => {
                match cur.capture {
                    CaptureMode::Project => {
                        slot_elements.extend([(Count::ZERO, cur.element)]);
                    }
                    CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                        slot_elements.extend([(slot, cur.element)]);
                    }
                    CaptureMode::Local => {}
                }
                check_tests_capabilities(cur.tests.as_slice(), cur.element, capabilities)?;
                stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                    [
                        ShapeCapWork::Shape(&edge.target),
                        ShapeCapWork::Through(&edge.through),
                    ]
                }));
            }
        }
    }
    let mut val_stack: Vec<CapWork<'_>> = Vec::with_capacity(8);
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| &group.0)
            .flat_map(|branch| branch.iter()),
    ) {
        check_value_capabilities(&cond.left, &slot_elements, capabilities, &mut val_stack)?;
        check_value_capabilities(&cond.right, &slot_elements, capabilities, &mut val_stack)?;
    }
    check_root_dispatch(clause)?;
    Ok(slot_elements)
}
