//! Schema tests for `direct_walk`.

use super::schema::{AncestorFrame, FileSelection, PreorderId, WalkAction};
use ryo_language::KindBits;

#[test]
fn direct_walk_schema_types_preserve_closed_variants() {
    let frame = AncestorFrame {
        node: 3_usize,
        kind: KindBits(1),
    };
    assert_eq!(frame.node, 3);
    assert_eq!(frame.kind, KindBits(1));
    assert_eq!(PreorderId(0).0, 0);
    assert_ne!(WalkAction::Descend, WalkAction::SkipSubtree);
    assert_ne!(FileSelection::Skip, FileSelection::Parse);
}
