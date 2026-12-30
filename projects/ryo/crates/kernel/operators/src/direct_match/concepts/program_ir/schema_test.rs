//! Unit proofs for `program_ir::schema` conversions and iterative `CompiledEdge::drop`.

use super::schema::{BorrowedTextFact, CompiledEdge, CompiledShape, FactBytes};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, EdgeId, KeyOrderGuard, LineExact, OpSpellingFilter,
};
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSelection};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgeKey, EdgePath, MatchElement, Navigation, Seal,
};

fn empty_shape(edges: Box<[CompiledEdge]>) -> CompiledShape {
    CompiledShape {
        element: MatchElement::Node,
        kinds: Box::new([]),
        kind_mask: TokenSelection::Only(KindMask::EMPTY),
        tags: Box::new([]),
        op_spellings: OpSpellingFilter::Any,
        exclude_op_spellings: Box::new([]),
        source_one_of: Box::new([]),
        exclude_source_one_of: Box::new([]),
        field_index_tests: Box::new([]),
        fact_tests: Box::new([]),
        fact_or_tests: Box::new([]),
        join_tests: Box::new([]),
        matches: Box::new([]),
        excludes: Box::new([]),
        required_needles: Box::new([]),
        line_head: Flag::Lowered,
        line_exact: LineExact::Any,
        capture: CaptureMode::Local,
        capture_pattern: CapturePattern::Whole,
        edges,
        has_captures: Flag::Lowered,
        uses_index: Flag::Lowered,
        requires_after: Flag::Lowered,
        requires_before: Flag::Lowered,
        needs_parent: Flag::Lowered,
    }
}

#[test]
fn fact_bytes_and_borrowed_text_fact_classify_properties() {
    assert_eq!(
        BorrowedTextFact::from(SyntaxProperty::StaticName).0,
        Flag::Raised
    );
    assert_eq!(
        BorrowedTextFact::from(SyntaxProperty::BindingState).0,
        Flag::Lowered
    );
    let val = SyntaxValue::Text("hello".into());
    assert!(matches!(FactBytes::from(&val), FactBytes::Bytes(b"hello")));
    assert!(matches!(
        FactBytes::from(&SyntaxValue::Absent),
        FactBytes::Absent
    ));
}

#[test]
fn deep_compiled_edge_chain_drops_iteratively_without_stack_overflow() {
    let mut shape = empty_shape(Box::new([]));
    for id in 0_u32..512_u32 {
        let edge = CompiledEdge {
            id: EdgeId(id),
            navigation: Navigation::Child,
            through: EdgePath::Direct,
            seal: Seal::Exists,
            key: EdgeKey::Unkeyed,
            order_guard: KeyOrderGuard::Any,
            skip_descend_mask: KindMask::EMPTY,
            row_independent: Flag::Raised,
            target: shape,
        };
        shape = empty_shape(Box::new([edge]));
    }
    drop(shape);
}
