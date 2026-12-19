//! A join can share a relation only when the two identified sources agree.
use super::schema::{MergedRel, RelationPair, SwappedOperands};
use crate::compare::types::Comparator;
use crate::prepare::concepts::prefix_patterns::schema::SwappedComparator;
use crate::steps::types::RelationInput;

#[test]
fn merging_preserves_absence_and_rejects_conflicting_relations() {
    let one = Some(RelationInput::from(1));
    let two = Some(RelationInput::from(2));
    for (left, right, expected) in [
        (None, None, None),
        (one, None, one),
        (None, two, two),
        (one, one, one),
    ] {
        let merged = Option::<MergedRel>::from(RelationPair(left, right)).expect("compatible pair");
        assert_eq!(Option::<RelationInput>::from(merged), expected);
    }
    assert!(Option::<MergedRel>::from(RelationPair(one, two)).is_none());
    assert!(Option::<MergedRel>::from(RelationPair(two, one)).is_none());
}

#[test]
fn swapping_operands_reverses_order_and_preserves_equality() {
    for (left, right) in [
        (Comparator::Less, Comparator::Greater),
        (Comparator::LessOrEqual, Comparator::GreaterOrEqual),
        (Comparator::Equal, Comparator::Equal),
        (Comparator::NotEqual, Comparator::NotEqual),
    ] {
        assert_eq!(SwappedComparator::from(SwappedOperands(left)).0, right);
        assert_eq!(SwappedComparator::from(SwappedOperands(right)).0, left);
    }
}
