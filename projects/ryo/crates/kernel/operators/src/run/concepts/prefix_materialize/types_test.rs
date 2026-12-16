//! Prefix result and column layout conversions shared by direct and union output.
use super::types::{HitLayout, PrefixResolution, VisiblePostings};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixMatcher, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::run::types::NativeExtent;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::Presence;

#[test]
fn direct_resolution_preserves_zero_and_distinguishes_fallback() {
    assert_eq!(Option::from(PrefixResolution::Ready(0_u32)), Some(0));
    assert_eq!(Option::<u32>::from(PrefixResolution::Fallback), None);
}

#[test]
fn own_postings_end_before_the_first_embedded_position() {
    let positions = [1_u32, 3, 5].map(Position::from);
    let own = VisiblePostings::from((
        positions.as_slice(),
        NativeExtent::Own,
        3.into(),
        Presence::Present,
    ));
    let whole = VisiblePostings::from((
        positions.as_slice(),
        NativeExtent::Whole,
        3.into(),
        Presence::Present,
    ));
    assert_eq!(own.0, &positions[..1]);
    assert_eq!(whole.0, positions);
}

#[test]
fn omitted_text_reads_still_require_validation() {
    let matcher = PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::new([]),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Present,
            needs_text: Presence::Present,
            needs_span: Presence::Present,
        },
    };
    let id = [PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)];
    let text = [PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Text)];
    let omitted = HitLayout::from((&matcher, id.as_slice()));
    let projected = HitLayout::from((&matcher, text.as_slice()));
    assert_eq!(omitted.validate_base_text, Presence::Present);
    assert_eq!(projected.validate_base_text, Presence::Absent);
    assert_eq!(omitted.stride, 1.into());
    assert_eq!(omitted.child_counts, []);
}
