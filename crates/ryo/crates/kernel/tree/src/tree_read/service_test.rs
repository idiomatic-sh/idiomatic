//! Ordered postings, structural reads and index invalidation.
use super::service::{presence_of, with_indexes};
use crate::{
    tree_write::service::{finished, writer},
    tree_write::service_test::small,
    *,
};
use instrumentation::recording::Recorder;
use ryo_table::{ByteSpan, IndexBuilder, NO_SPAN};

#[test]
fn kinds_present_holds_each_written_kind_only() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let read = finished(&mut writer_state);
    for kind in [1, 2, 10, 11, 12] {
        assert_eq!(
            presence_of(read.kinds_present(), kind.into()),
            Presence::Present
        );
    }
    assert_eq!(
        presence_of(read.kinds_present(), 4.into()),
        Presence::Absent
    );
}

#[test]
fn parent_probe_includes_each_attached_root_and_concrete_child() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let root = writer_state.embed(
        1.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(3.into(), 0.into(), 0.into());
    writer_state.leave_node(1.into());
    let read = finished(&mut writer_state);
    assert_eq!(
        read.child_rows(1.into()).collect::<Vec<_>>(),
        [3.into(), root.0]
    );
}
#[test]
fn start_and_end_probes_answer_each_element_at_its_offset() {
    let recorder = Recorder::default();
    let mut tree = with_indexes(IndexBuilder::new(recorder.clone()));
    let mut writer_state = writer(&mut tree, 3.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.token(2.into(), 0.into(), 0.into(), 1.into());
    writer_state.leave_node(1.into());
    let read = finished(&mut writer_state);
    for _ in 0_u8..3 {
        assert_eq!(
            read.starting_at(0.into()).collect::<Vec<_>>(),
            [0.into(), 1.into()]
        );
        assert_eq!(
            read.ending_at(1.into()).collect::<Vec<_>>(),
            [0.into(), 1.into()]
        );
        assert_eq!(read.starting_at(7.into()).count(), 0);
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["table.row_lookup.build"].calls, 2);
    assert_eq!(points["table.row_lookup.build"].counts["rows_in"], 4);
}
#[test]
fn a_second_file_leaves_nothing_of_the_first() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let read = finished(&mut writer_state);
    assert_eq!(read.starting_at(0.into()).count(), 2);
    assert_eq!(read.ending_at(1.into()).count(), 1);
    assert_eq!(read.child_rows(0.into()).count(), 3);
    assert_eq!(read.attached_roots().len(), 0);
    let mut next_writer = writer(&mut tree, 2.into());
    next_writer.enter_node(1.into(), 0.into(), 7.into());
    next_writer.leave_node(8.into());
    let next_read = finished(&mut next_writer);
    assert_eq!(next_read.starting_at(0.into()).count(), 0);
    assert_eq!(next_read.ending_at(1.into()).count(), 0);
    assert_eq!(next_read.ids_of_kind(10.into()).len(), 0);
    assert_eq!(usize::from(next_read.element_count()), 1);
}
#[test]
fn forms_follow_segment_token_boundaries() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let _root = writer_state.embed(
        1.into(),
        EmbeddedText {
            text: "!".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.token(2.into(), 0.into(), 0.into(), 1.into());
    writer_state.leave_node(1.into());
    let read = finished(&mut writer_state);
    assert_eq!(
        [0, 1, 2, 3, 4, 5, 6].map(|i| read.form_of(i.into())),
        [
            ElementForm::Node,
            ElementForm::Node,
            ElementForm::Token,
            ElementForm::Token,
            ElementForm::Token,
            ElementForm::Node,
            ElementForm::Token
        ]
    );
}
#[test]
fn whole_host_keeps_logical_token_text() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let _root = writer_state.embed(
        0.into(),
        EmbeddedText {
            text: "zy".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.token(2.into(), 0.into(), 0.into(), 1.into());
    writer_state.decoded_token(2.into(), 0.into(), 1.into(), 2.into(), "decoded".into());
    writer_state.leave_node(2.into());
    let read = finished(&mut writer_state);
    assert_eq!(read.span_of(6.into()), read.span_of(0.into()));
    assert_eq!(read.decoded_of(6.into()), TokenText::Decoded("z".into()));
    assert_eq!(
        read.decoded_of(7.into()),
        TokenText::Decoded("decoded".into())
    );
}
#[test]
fn absent_ids_have_zero_span_and_exclusive_end() {
    let tree = FileTree::<instrumentation::Off>::default();
    assert_eq!(
        tree.span_of(4.into()),
        ByteSpan {
            start: 0.into(),
            end: 0.into()
        }
    );
    assert_eq!(tree.subtree_end_of(4.into()), 5.into());
    assert_eq!(tree.parent_of(4.into()), 4.into());
    assert_ne!(tree.span_of(4.into()), NO_SPAN);
}
#[test]
fn unused_probes_stay_empty() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    let read = finished(&mut writer_state);
    let columns = &read.as_ref().columns;
    assert!(
        columns.topology.by_start.get().is_none()
            && columns.topology.by_end.get().is_none()
            && columns.topology.attached.get().is_none()
            && columns.roots.get().is_none()
    );
    assert_eq!(read.starting_at(0.into()).count(), 2);
    assert!(columns.topology.by_start.get().is_some() && columns.topology.by_end.get().is_none());
}
#[test]
fn classifier_reads_do_not_publish_indexes() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = small(&mut tree);
    tree_write::service::classify_written_fields(&mut writer_state, |prefix_tree, _| {
        let _starts = prefix_tree.starting_at(0.into()).count();
        let _ends = prefix_tree.ending_at(1.into()).count();
        let _children = prefix_tree.child_rows(0.into()).count();
        let _roots = prefix_tree.attached_roots();
        7.into()
    });
    let classified = finished(&mut writer_state);
    assert!(
        classified
            .as_ref()
            .columns
            .topology
            .by_start
            .get()
            .is_none()
            && classified.as_ref().columns.roots.get().is_none()
    );
    assert_eq!(classified.ids_of_field(7.into()).len(), 5);
}

#[test]
fn classification_can_look_ahead_at_later_siblings() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut sink = writer(&mut tree, 4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.enter_node(2.into(), 0.into(), 0.into());
    sink.leave_node(1.into());
    sink.enter_node(3.into(), 0.into(), 1.into());
    sink.leave_node(2.into());
    sink.leave_node(2.into());
    tree_write::service::classify_written_fields(&mut sink, |read, at| {
        assert_eq!(usize::from(read.element_count()), 3);
        assert_eq!(read.ids_of_kind(3.into()), [2.into()]);
        assert!(read.starting_at(1.into()).eq([2.into()]));
        if at == 1.into() && read.kind_of(2.into()) == 3.into() {
            1.into()
        } else {
            0.into()
        }
    });
    let read = finished(&mut sink);
    assert_eq!(read.ids_of_field(1.into()), [1.into()]);
    assert_eq!(read.ids_of_field(0.into()), [0.into(), 2.into()]);
}

#[test]
fn an_inferred_position_never_owns_a_source_finding() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    for inferred in [&[1, 6, 9][..], &[4][..], &[][..]] {
        let mut parser = writer(&mut tree, 2.into());
        parser.enter_node(1.into(), 0.into(), 0.into());
        for id in 1..12 {
            if inferred.contains(&id) {
                parser.enter_unlocated_node(1.into(), 0.into());
            } else {
                parser.enter_node(1.into(), 0.into(), id.into());
            }
            parser.leave_node(id.into());
        }
        parser.leave_node(12.into());
        let read = finished(&mut parser);
        let located: Vec<_> = (0..=12)
            .filter(|&id| {
                id < u32::from(read.own_end()) && read.implied_of(id.into()) == Implied::No
            })
            .collect();
        let expected: Vec<_> = (0..12).filter(|id| !inferred.contains(id)).collect();
        assert_eq!(located, expected);
        assert_eq!(read.implied_of(u32::MAX.into()), Implied::No);
    }
}
