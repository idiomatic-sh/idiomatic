//! Directional axes have one exact lowering. Deep traversal needs another execution path.
use crate::operands::types::Direction;
use crate::prepare::concepts::prefix::types::AxisPatternDir;

#[test]
fn every_directional_axis_preserves_the_selected_relation() {
    for (source, expected) in [
        (Direction::Parent, AxisPatternDir::Parent),
        (Direction::Child, AxisPatternDir::Child),
        (Direction::Ancestor, AxisPatternDir::Ancestor),
        (Direction::NearestAncestor, AxisPatternDir::NearestAncestor),
        (Direction::NextSibling, AxisPatternDir::NextSibling),
        (Direction::PreviousSibling, AxisPatternDir::PreviousSibling),
        (Direction::Descendant, AxisPatternDir::Descendant),
    ] {
        assert_eq!(Option::<AxisPatternDir>::from(source), Some(expected));
    }
}

#[test]
fn deep_traversal_cannot_be_lowered_to_a_directional_axis() {
    assert_eq!(Option::<AxisPatternDir>::from(Direction::Deep), None);
}
