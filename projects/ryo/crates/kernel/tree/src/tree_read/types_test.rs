//! Packed value and ownership contracts used by callers that decode a source record.
use super::{
    constants::{IMPLIED, KIND_LIMIT, TOKEN},
    service::{
        child_ordinal_from_le_bytes, field_code_from_le_bytes, kind_bits_from_le_bytes,
        property_id_from_le_bytes,
    },
    types::*,
};
use crate::FileTrees as _;
use ryo_table::table::types::Position;

#[test]
fn values_preserve_the_complete_wire_width() {
    assert_eq!(
        u32::from(child_ordinal_from_le_bytes(u32::MAX.to_le_bytes())),
        u32::MAX
    );
    assert_eq!(
        u16::from(field_code_from_le_bytes(u16::MAX.to_le_bytes())),
        u16::MAX
    );
    assert_eq!(
        u16::from(kind_bits_from_le_bytes(329_u16.to_le_bytes())),
        329
    );
    assert_eq!(
        u16::from(property_id_from_le_bytes(511_u16.to_le_bytes())),
        511
    );
    assert_eq!(
        (
            u16::from(TOKEN),
            u16::from(IMPLIED),
            usize::from(KIND_LIMIT)
        ),
        (1, 2, 1024)
    );
}

#[test]
fn embedded_and_expanded_positions_remain_distinct_from_their_host() {
    let host = Position::from(3);
    let segment = EmbeddedSource {
        host,
        root: 5.into(),
        end: 8.into(),
        mapping: EmbeddedMapping::Exact(19.into()),
    };
    let expanded = Expanded {
        element: segment.root,
        call_site: segment.host,
        expansion: 7.into(),
    };
    let origin = ElementOrigin::Expansion {
        call_site: expanded.call_site,
        expansion: expanded.expansion,
    };
    assert_ne!(origin, ElementOrigin::Embedded { host });
    assert_ne!(ElementOrigin::File, ElementOrigin::Implied);
    assert_eq!((expanded.element, segment.end), (5.into(), 8.into()));
    assert_ne!(NodeColumn::Ordinal, NodeColumn::Parent);
}

use super::service::kinds;
use crate::{
    TreeRead as _, TreeText as _, TreeWrite as _,
    cases::{Expect, Word, run},
    tree_write::service_test::small,
};
use ryo_table::table::types::ByteSpan;

/// Exact conversion of the small captured test lengths.
fn width(length: usize) -> u32 {
    u32::try_from(length).unwrap()
}
#[test]
fn nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(
        (0..5)
            .map(|i| u16::from(read.kind_of(i.into())))
            .collect::<Vec<_>>(),
        [1, 2, 10, 11, 12]
    );
    assert_eq!(usize::from(read.node_count()), 2);
    let observed = {
        let kinds = read.kind_codes();
        assert_eq!(kinds.len(), 5);
        [
            u32::from(u16::from(kinds[0])),
            u32::from(u16::from(kinds[1])),
            u32::from(u16::from(kinds[2])),
            u32::from(u16::from(kinds[3])),
            u32::from(u16::from(kinds[4])),
            width(usize::from(read.node_count())),
        ]
    };
    observation(
        "nodes_take_the_first_ids_in_pre_order_then_tokens_in_source_order",
        [1, 2, 10, 11, 12, 2],
        observed,
    );
}
#[test]
fn a_node_subtree_ends_after_its_last_descendant_node() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(
        (0..5)
            .map(|i| u32::from(read.subtree_end_of(i.into())))
            .collect::<Vec<_>>(),
        [2, 2, 3, 4, 5]
    );
    let observed = {
        let mut values = [0; 6];
        for (slot, position) in values.iter_mut().zip(0..5) {
            *slot = u32::from(read.subtree_end_of(position.into()));
        }
        values
    };
    observation(
        "a_node_subtree_ends_after_its_last_descendant_node",
        [2, 2, 3, 4, 5, 0],
        observed,
    );
}
#[test]
fn children_merge_nodes_and_tokens_in_source_order() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(read.children_of(0.into()), [2, 1, 4].map(Position::from));
    assert_eq!(read.children_of(1.into()), [3].map(Position::from));
    let observed = {
        let children = read.children_of(0.into());
        assert_eq!(children.len(), 3);
        [
            u32::from(children[0]),
            u32::from(children[1]),
            u32::from(children[2]),
            0,
            0,
            0,
        ]
    };
    observation(
        "children_merge_nodes_and_tokens_in_source_order",
        [2, 1, 4, 0, 0, 0],
        observed,
    );
}
#[test]
fn a_decoded_text_stays_with_its_token_once_tokens_are_numbered() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(read.decoded_of(3.into()), TokenText::Decoded("bee".into()));
    assert_eq!(read.decoded_of(2.into()), TokenText::AsWritten);
    let observed = {
        let TokenText::Decoded(text) = read.decoded_of(3.into()) else {
            panic!("the parser decoded this token")
        };
        [30 + width(<&str>::from(text).len()), 0, 0, 0, 0, 0]
    };
    observation(
        "a_decoded_text_stays_with_its_token_once_tokens_are_numbered",
        [33, 0, 0, 0, 0, 0],
        observed,
    );
}
#[test]
fn kinds_past_the_fourth_word_are_present() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = tree.writer(330.into());
    writer_state.enter_node(329.into(), 0.into(), 0.into());
    writer_state.token(3.into(), 0.into(), 0.into(), 1.into());
    writer_state.leave_node(1.into());
    let set = writer_state.finished().kinds_present();
    assert_eq!(kinds(set).map(u16::from).collect::<Vec<_>>(), [3, 329]);
    assert_eq!(set.0.len(), 6);
    let observed = {
        let codes = kinds(set)
            .map(|kind| u32::from(u16::from(kind)))
            .collect::<Vec<_>>();
        [codes[0], codes[1], width(set.0.len()), 0, 0, 0]
    };
    observation(
        "kinds_past_the_fourth_word_are_present",
        [3, 329, 6, 0, 0, 0],
        observed,
    );
}
#[test]
fn a_table_with_no_embedded_segment_ends_its_own_tree_at_its_last_element() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(read.own_end(), 5.into());
    assert_eq!(usize::from(read.element_count()), 5);
    assert_eq!(read.embedded_segments().count(), 0);
    let observed = {
        [
            u32::from(read.own_end()),
            width(usize::from(read.element_count())),
            width(read.embedded_segments().count()),
            0,
            0,
            0,
        ]
    };
    observation(
        "a_table_with_no_embedded_segment_ends_its_own_tree_at_its_last_element",
        [5, 5, 0, 0, 0, 0],
        observed,
    );
}
#[test]
fn an_embedded_segment_follows_the_tokens_under_its_host() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    let root = writer_state.embed(
        1.into(),
        EmbeddedText {
            text: "xy".into(),
            mapping: EmbeddedMapping::Exact(4.into()),
        },
    );
    writer_state.enter_node(2.into(), 0.into(), 0.into());
    writer_state.token(10.into(), 0.into(), 0.into(), 2.into());
    writer_state.leave_node(2.into());
    let read = writer_state.finished();
    assert_eq!(root.0, 5.into());
    assert_eq!(read.parent_of(root.0), 1.into());
    assert_eq!(
        read.span_of(6.into()),
        ByteSpan {
            start: 4.into(),
            end: 6.into()
        }
    );
    assert_eq!(read.decoded_of(6.into()), TokenText::Decoded("xy".into()));
    let observed = {
        let TokenText::Decoded(text) = read.decoded_of(6.into()) else {
            panic!("embedded logical spelling")
        };
        [
            u32::from(root.0),
            u32::from(read.parent_of(root.0)),
            u32::from(read.span_of(6.into()).start),
            width(<&str>::from(text).len()),
            width(read.children_of(1.into()).len()),
            0,
        ]
    };
    observation(
        "an_embedded_segment_follows_the_tokens_under_its_host",
        [5, 1, 4, 2, 1, 0],
        observed,
    );
}
#[test]
fn the_own_tree_ends_where_the_first_embedded_segment_starts() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = small(&mut tree);
    for host in [1, 0] {
        let _root = writer_state.embed(
            host.into(),
            EmbeddedText {
                text: "x".into(),
                mapping: EmbeddedMapping::WholeHost,
            },
        );
        writer_state.enter_node(2.into(), 0.into(), 0.into());
        writer_state.token(10.into(), 0.into(), 0.into(), 1.into());
        writer_state.leave_node(1.into());
    }
    let read = writer_state.finished();
    assert_eq!(
        (read.own_end(), usize::from(read.element_count())),
        (5.into(), 9)
    );
    let segments = read.embedded_segments().collect::<Vec<_>>();
    assert_eq!(segments.len(), 2);
    assert_eq!(
        (segments[1].host, segments[1].root, segments[1].end),
        (0.into(), 7.into(), 9.into())
    );
    let observed = {
        let second = segments[1];
        [
            u32::from(read.own_end()),
            width(usize::from(read.element_count())),
            u32::from(second.host),
            u32::from(second.root),
            u32::from(second.end),
            width(segments.len()),
        ]
    };
    observation(
        "the_own_tree_ends_where_the_first_embedded_segment_starts",
        [5, 9, 0, 7, 9, 2],
        observed,
    );
}
#[test]
fn the_readers_answer_ordinal_kind_ids_property_acceptance_and_errors() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut writer_state = tree.writer(16.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.node_property(7.into(), "abc".into());
    writer_state.token(10.into(), 0.into(), 0.into(), 1.into());
    writer_state.enter_node(2.into(), 3.into(), 2.into());
    writer_state.diagnose(2.into(), 3.into(), "odd".into());
    writer_state.leave_node(3.into());
    writer_state.leave_node(5.into());
    writer_state.set_syntax_acceptance(SyntaxAcceptance::Rejected);
    let read = writer_state.finished();
    assert_eq!(read.ordinal_of(1.into()), 1.into());
    assert_eq!(read.ids_of_kind(10.into()), [2.into()]);
    assert_eq!(
        read.property_of(0.into(), 7.into()),
        PropertyText::Recorded("abc".into())
    );
    assert_eq!(read.acceptance_of(), SyntaxAcceptance::Rejected);
    assert_eq!(usize::from(read.syntax_error_count()), 1);
    let observed = {
        let PropertyText::Recorded(text) = read.property_of(0.into(), 7.into()) else {
            panic!("written property missing")
        };
        [
            u32::from(read.ordinal_of(1.into())),
            width(read.ids_of_kind(10.into()).len()),
            width(<&str>::from(text).len()),
            u32::from(read.acceptance_of() == SyntaxAcceptance::Rejected),
            width(usize::from(read.syntax_error_count())),
            0,
        ]
    };
    observation(
        "the_readers_answer_ordinal_kind_ids_property_acceptance_and_errors",
        [1, 1, 3, 1, 1, 0],
        observed,
    );
}
#[test]
fn an_implied_node_says_so_and_no_other_id_does() {
    let mut tree = crate::tree_write::service_test::trees(instrumentation::Off).empty();
    let mut earlier = tree.writer(16.into());
    earlier.enter_implied_node(2.into(), 0.into());
    earlier.leave_node(0.into());
    assert_eq!(earlier.finished().implied_of(0.into()), Implied::Yes);
    let mut sink = tree.writer(16.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.enter_implied_node(3.into(), 0.into());
    sink.enter_node(4.into(), 0.into(), 0.into());
    sink.leave_node(1.into());
    sink.leave_node(1.into());
    sink.token(10.into(), 0.into(), 1.into(), 2.into());
    sink.enter_implied_node(5.into(), 0.into());
    sink.leave_node(2.into());
    sink.leave_node(2.into());
    let read = sink.finished();
    let observed =
        { [0, 1, 2, 3, 4, 5].map(|i| u32::from(read.implied_of(i.into()) == Implied::Yes)) };
    observation(
        "an_implied_node_says_so_and_no_other_id_does",
        [0, 1, 0, 1, 0, 0],
        observed,
    );
}

/// Verify one build-139 row through the crate's ordinary case runner.
fn observation(name: &'static str, expected: [u32; 6], actual: [u32; 6]) {
    run(name, Word::Succeeds, Expect::Value(expected), &actual);
}

#[test]
fn file_tree_and_writer_are_send_and_sync() {
    fn shared<T>()
    where
        T: Send + Sync,
    {
    }
    fn check<F>(_: &F)
    where
        F: crate::FileTrees,
    {
        shared::<FileTree<F::Instruments, F::Lookup>>();
        shared::<crate::FileTreeWriter<'static, F::Instruments, F::Lookup>>();
    }
    check(&crate::tree_write::service_test::trees(
        instrumentation::Off,
    ));
    let recorder = instrumentation::recording::Recorder::default();
    check(&crate::tree_write::service_test::trees(recorder.clone()));
}

use crate::tree_write::interface::{TreePublication as _, TreeWriteServicePort as _};
