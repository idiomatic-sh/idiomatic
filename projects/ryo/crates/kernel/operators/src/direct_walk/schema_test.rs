//! Schema tests for `direct_walk`.

use super::schema::{AncestorFrame, FileSelection, PreorderId, WalkAction};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::{ByteSpan, FieldCode, KindBits, TokenDemand};

#[test]
fn direct_walk_schema_types_preserve_closed_variants() {
    let frame = AncestorFrame {
        node: 3_usize,
        facts: NodeFacts {
            kind: KindBits(1),
            field: FieldCode(2),
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: 0_u32.into(),
                end: 5_u32.into(),
            },
        },
    };
    assert_eq!(frame.node, 3);
    assert_eq!(PreorderId(0), PreorderId::default());
    assert_ne!(WalkAction::Descend, WalkAction::SkipSubtree);
    assert_ne!(
        FileSelection::Skip,
        FileSelection::Parse(
            TokenDemand::NodesOnly,
            ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
        )
    );
}
