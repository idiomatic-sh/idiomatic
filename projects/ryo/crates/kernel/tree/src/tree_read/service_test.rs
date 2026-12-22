//! Ordered postings, structural reads and index invalidation.
use super::interface::TreeReadServicePort;
use crate::numbering::interface::NumberingServicePort as _;
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_lookup::interface::TreeLookupServicePort as _;
use crate::tree_read::types::*;
use crate::tree_reports::interface::TreeReportsServicePort as _;
use crate::tree_write::service_test;
use crate::trees::interface::TreesServicePort;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::types::{ByteSpan, Count, Position};
use std::panic::AssertUnwindSafe;

#[test]
fn kinds_present_holds_each_written_kind_only() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let read = writer_state.finished();
    for kind in [1, 2, 10, 11, 12] {
        assert_eq!(read.presence_of(kind.into()), Presence::Present);
    }
    assert_eq!(read.presence_of(4.into()), Presence::Absent);
}

#[test]
fn parent_probe_includes_each_attached_root_and_concrete_child() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let root = writer_state.embed(
        1.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(3.into(), 0.into(), 0.into());
    writer_state.leave_node(1.into());
    let read = writer_state.finished();
    assert_eq!(
        read.child_rows(1.into()).collect::<Vec<_>>(),
        [3.into(), root.0]
    );
}
#[test]
fn start_and_end_probes_answer_each_element_at_its_offset() {
    let recorder = Recorder::default();
    let mut tree = service_test::trees(recorder.clone()).empty();
    let writer_state = tree.writer(3.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.token(2.into(), 0.into(), 0.into(), 1.into());
    writer_state.leave_node(1.into());
    let read = writer_state.finished();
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
    assert_eq!(points["tree.read.offset_index"].calls, 2);
    assert_eq!(points["table.row_lookup.build"].calls, 2);
    assert_eq!(points["table.row_lookup.build"].counts["rows_in"], 4);
}
#[test]
fn a_second_file_leaves_nothing_of_the_first() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(read.starting_at(0.into()).count(), 2);
    assert_eq!(read.ending_at(1.into()).count(), 1);
    assert_eq!(read.child_rows(0.into()).count(), 3);
    assert_eq!(read.attached_roots().len(), 0);
    let next_writer = tree.writer(2.into());
    next_writer.enter_node(1.into(), 0.into(), 7.into());
    next_writer.leave_node(8.into());
    let next_read = next_writer.finished();
    assert_eq!(next_read.starting_at(0.into()).count(), 0);
    assert_eq!(next_read.ending_at(1.into()).count(), 0);
    assert_eq!(next_read.ids_of_kind(10.into()).len(), 0);
    assert_eq!(usize::from(next_read.element_count()), 1);
}
#[test]
fn forms_follow_segment_token_boundaries() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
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
    let read = writer_state.finished();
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
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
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
    let read = writer_state.finished();
    assert_eq!(read.span_of(6.into()), read.span_of(0.into()));
    assert_eq!(read.decoded_of(6.into()), TokenText::Decoded("z".into()));
    assert_eq!(
        read.decoded_of(7.into()),
        TokenText::Decoded("decoded".into())
    );
}
#[test]
fn absent_ids_have_zero_span_and_exclusive_end() {
    let tree = service_test::trees(Off).empty();
    assert_eq!(
        tree.span_of(4.into()),
        ByteSpan {
            start: 0.into(),
            end: 0.into()
        }
    );
    assert_eq!(tree.subtree_end_of(4.into()), 5.into());
    assert_eq!(tree.parent_of(4.into()), 4.into());
    assert_ne!(tree.span_of(4.into()), ByteSpan::NO_SPAN);
}
#[test]
fn unused_probes_stay_empty() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let read = writer_state.finished();
    let columns = &read.as_ref();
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
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let mut fields = writer_state.take_fields();
    for (index, field) in fields.0.iter_mut().enumerate() {
        let prefix_tree = &*writer_state;
        assert!(index < usize::from(prefix_tree.element_count()));
        *field = {
            let _starts = prefix_tree.starting_at(0.into()).count();
            let _ends = prefix_tree.ending_at(1.into()).count();
            let _children = prefix_tree.child_rows(0.into()).count();
            let _roots = prefix_tree.attached_roots();
            7.into()
        };
    }
    writer_state.publish_fields(fields);
    let classified = writer_state.finished();
    assert!(
        classified.as_ref().topology.by_start.get().is_none()
            && classified.as_ref().roots.get().is_none()
    );
    assert_eq!(classified.ids_of_field(7.into()).len(), 5);
}

#[test]
fn classification_can_look_ahead_at_later_siblings() {
    let mut tree = service_test::trees(Off).empty();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.enter_node(2.into(), 0.into(), 0.into());
    sink.leave_node(1.into());
    sink.enter_node(3.into(), 0.into(), 1.into());
    sink.leave_node(2.into());
    sink.leave_node(2.into());
    let mut fields = sink.take_fields();
    for (index, field) in fields.0.iter_mut().enumerate() {
        let read = &*sink;
        let at = Position::from(u32::try_from(index).unwrap());
        *field = {
            assert_eq!(usize::from(read.element_count()), 3);
            assert_eq!(read.ids_of_kind(3.into()), [2.into()]);
            assert!(read.starting_at(1.into()).eq([2.into()]));
            if at == 1.into() && read.kind_of(2.into()) == 3.into() {
                1.into()
            } else {
                0.into()
            }
        };
    }
    sink.publish_fields(fields);
    let read = sink.finished();
    assert_eq!(read.ids_of_field(1.into()), [1.into()]);
    assert_eq!(read.ids_of_field(0.into()), [0.into(), 2.into()]);
}

#[test]
fn an_inferred_position_never_owns_a_source_finding() {
    let mut tree = service_test::trees(Off).empty();
    for inferred in [&[1, 6, 9][..], &[4][..], &[][..]] {
        let parser = tree.writer(2.into());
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
        let read = parser.finished();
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

#[test]
fn kind_csr_handles_empty_and_single_element_boundary_kinds() {
    let default_tree = service_test::trees(Off).empty();
    for probe in [0_u16, 7_u16, u16::MAX] {
        assert_eq!(default_tree.ids_of_kind(probe.into()), &[]);
    }
    assert_eq!(
        default_tree.as_ref().topology.by_kind.offsets.len(),
        0_usize
    );
    assert_eq!(
        default_tree.as_ref().topology.by_kind.positions.len(),
        0_usize
    );

    let mut tree = service_test::trees(Off).empty();
    let empty_writer = tree.writer(16.into());
    let empty_read = empty_writer.finished();
    for probe in [0_u16, 7_u16, u16::MAX] {
        assert_eq!(empty_read.ids_of_kind(probe.into()), &[]);
    }
    assert_eq!(empty_read.as_ref().topology.by_kind.offsets.len(), 0_usize);
    assert_eq!(
        empty_read.as_ref().topology.by_kind.positions.len(),
        0_usize
    );

    for kind in [0_u16, 42_u16, u16::MAX] {
        let sink = tree.writer(8.into());
        sink.enter_node(kind.into(), 0.into(), 0.into());
        sink.leave_node(1.into());
        let read = sink.finished();
        assert_eq!(read.ids_of_kind(kind.into()), &[0.into()]);
        assert_eq!(
            read.as_ref().topology.by_kind.offsets.len(),
            usize::from(kind) + 2_usize
        );
        assert_eq!(read.as_ref().topology.by_kind.positions.len(), 1_usize);
        for probe in [
            0_u16,
            kind.saturating_sub(1_u16),
            kind.saturating_add(1_u16),
            u16::MAX,
        ] {
            if probe != kind {
                assert_eq!(read.ids_of_kind(probe.into()), &[]);
            }
        }
    }
}

#[test]
fn kind_csr_matches_linear_scan_and_preserves_preorder_across_segments() {
    let mut tree = service_test::trees(Off).empty();
    let sink = tree.writer(32.into());
    sink.enter_node(3.into(), 0.into(), 0.into());
    sink.token(15.into(), 1.into(), 0.into(), 1.into());
    sink.enter_node(0.into(), 2.into(), 1.into());
    sink.token(7.into(), 0.into(), 1.into(), 2.into());
    sink.enter_implied_node(3.into(), 0.into());
    sink.leave_node(2.into());
    sink.enter_unlocated_node(199.into(), 0.into());
    sink.leave_node(2.into());
    sink.leave_node(3.into());
    sink.token(15.into(), 0.into(), 3.into(), 4.into());
    sink.leave_node(4.into());

    let _first_embed = sink.embed(
        1.into(),
        EmbeddedText {
            text: "ab".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    sink.enter_node(3.into(), 0.into(), 0.into());
    sink.token(7.into(), 0.into(), 0.into(), 1.into());
    sink.token(0.into(), 0.into(), 1.into(), 2.into());
    sink.leave_node(2.into());

    let _second_embed = sink.embed(
        0.into(),
        EmbeddedText {
            text: "c".into(),
            mapping: EmbeddedMapping::Exact(4.into()),
        },
    );
    sink.enter_node(15.into(), 0.into(), 0.into());
    sink.token(199.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());

    let read = sink.finished();
    let total = u32::try_from(usize::from(read.element_count())).expect("small test tree");
    assert_eq!(
        read.as_ref().topology.by_kind.positions.len(),
        usize::from(read.element_count())
    );
    assert_eq!(read.as_ref().topology.by_kind.offsets.len(), 201_usize);

    for kind in (0_u16..=205_u16).chain([u16::MAX]) {
        let expected: Vec<Position> = (0_u32..total)
            .map(Position::from)
            .filter(|&pos| read.kind_of(pos) == kind.into())
            .collect();
        let actual = read.ids_of_kind(kind.into());
        assert_eq!(actual, expected.as_slice());
        assert!(
            actual
                .windows(2_usize)
                .all(|pair| matches!(pair, [left, right] if left < right))
        );
    }
}

#[test]
fn kind_csr_rebuilds_when_embedded_segment_follows_finished_or_classification() {
    let mut tree = service_test::trees(Off).empty();
    let sink = tree.writer(8.into());
    sink.enter_node(2.into(), 0.into(), 0.into());
    sink.token(5.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());

    let mut fields = sink.take_fields();
    for (index, field) in fields.0.iter_mut().enumerate() {
        let read = &*sink;
        assert!(index < usize::from(read.element_count()));
        *field = {
            assert_eq!(read.ids_of_kind(2.into()), &[0.into()]);
            assert_eq!(read.ids_of_kind(5.into()), &[1.into()]);
            0.into()
        };
    }
    sink.publish_fields(fields);
    let initial = sink.finished();
    assert_eq!(initial.ids_of_kind(2.into()), &[0.into()]);
    assert_eq!(initial.ids_of_kind(5.into()), &[1.into()]);
    assert_eq!(initial.ids_of_kind(9.into()), &[]);

    let _root = sink.embed(
        0.into(),
        EmbeddedText {
            text: "z".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    sink.enter_node(9.into(), 0.into(), 0.into());
    sink.token(5.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());

    let updated = sink.finished();
    assert_eq!(updated.ids_of_kind(2.into()), &[0.into()]);
    assert_eq!(updated.ids_of_kind(5.into()), &[1.into(), 3.into()]);
    assert_eq!(updated.ids_of_kind(9.into()), &[2.into()]);
    assert_eq!(updated.presence_of(9.into()), Presence::Present);
}

#[test]
fn has_embedded_segments_distinguishes_plain_and_embedded_trees() {
    let mut tree = service_test::trees(Off).empty();
    let writer_state = service_test::small(&mut tree);
    let plain = writer_state.finished();
    assert_eq!(plain.has_embedded_segments(), Presence::Absent);

    let _root = writer_state.embed(
        1.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(3.into(), 0.into(), 0.into());
    writer_state.leave_node(1.into());
    let with_embed = writer_state.finished();
    assert_eq!(with_embed.has_embedded_segments(), Presence::Present);
}

#[test]
fn missing_child_ranges_are_empty_even_when_other_nodes_have_children() {
    let mut tree = service_test::trees(Off).empty();
    let sink = tree.writer(2.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(0.into(), 0.into(), 0.into(), 1.into());
    let read = sink.finished();
    assert_eq!(read.children_of(0.into()), &[1.into()]);
    assert_eq!(read.children_of(u32::MAX.into()), &[]);
}

#[test]
fn kind_iteration_keeps_the_highest_bit_and_never_wraps_an_out_of_range_word() {
    let mut masks = vec![MaskWord::default(); 1023];
    masks.extend([MaskWord::from(1_u64 << 63_u32), MaskWord::from(1_u64)]);
    let set = KindsPresent(masks);
    assert_eq!(
        super::super::numbering::factory::new(Off)
            .kinds(&set)
            .collect::<Vec<_>>(),
        [KindBits::from(u16::MAX)]
    );
}

#[test]
fn cloned_factories_keep_tree_state_separate_and_report_to_the_same_worker() {
    fn file<F>(factory: &F, start: u32) -> F::File
    where
        F: TreesServicePort,
    {
        let mut tree = factory.empty();
        let sink = tree.writer(2.into());
        sink.enter_node(1.into(), 0.into(), start.into());
        sink.leave_node((start + 1).into());
        let _read = sink.finished();
        tree
    }

    let recorder = Recorder::default();
    let factory = service_test::trees(recorder.clone());
    let worker = factory.clone();
    let first = file(&factory, 2);
    let second = file(&worker, 7);
    for (tree, present, absent) in [(&first, 2, 7), (&second, 7, 2)] {
        assert!(tree.starting_at(present.into()).eq([0.into()]));
        assert!(tree.starting_at(absent.into()).next().is_none());
    }
    let snapshot = recorder.snapshot().expect("closed tree and index spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    for point in [
        "tree.trees.empty",
        "tree.numbering.postings",
        "tree.write.present",
        "tree.read.offset_index",
        "table.row_lookup.build",
    ] {
        assert_eq!(points[point].calls, 2, "{point}");
    }
    assert_eq!(points["table.row_lookup.build"].counts["rows_in"], 2);
}

#[test]
fn lazy_indexes_keep_their_own_measurements_across_file_reuse() {
    let recorder = Recorder::default();
    let lookup = ryo_table::row_lookup::factory::new(recorder.clone(), IndexSpare::default());
    let queries = crate::tree_lookup::factory::new(
        Off,
        lookup,
        crate::numbering::factory::new(Off),
        crate::tree_text::factory::new(Off),
    );
    let mut tree = super::factory::new(
        Off,
        crate::numbering::factory::new(Off),
        queries,
        crate::tree_write::factory::new(Off),
    );
    let worker = std::thread::current().id();
    for start in [0_u32, 4] {
        let sink = tree.writer(2.into());
        sink.enter_node(1.into(), 0.into(), start.into());
        sink.leave_node((start + 1).into());
        let read = sink.finished();
        if start == 0 {
            assert!(
                recorder
                    .snapshot()
                    .expect("no open probes")
                    .threads
                    .is_empty()
            );
        }
        assert_eq!(read.starting_at(start.into()).next(), Some(0.into()));
        assert_eq!(read.ending_at((start + 1).into()).next(), Some(0.into()));
        assert_eq!(read.starting_at((start + 1).into()).next(), None);
    }
    let snapshot = recorder.snapshot().expect("closed probes");
    let points = &snapshot.threads[&worker].points;
    assert_eq!(points.len(), 1);
    assert_eq!(points["table.row_lookup.build"].calls, 4);
    assert_eq!(points["table.row_lookup.build"].counts["rows_in"], 4);
}

mod events;
mod reports;
/// Interrupt a structured writer before its first closing event.
fn interrupt(service: &mut impl TreeReadServicePort) {
    service.enter_node(3.into(), 1.into(), 0.into());
    service.decoded_token(2.into(), 2.into(), 0.into(), 1.into(), "unfinished".into());
    assert_eq!(service.element_count(), 1.into());
}
fn check(service: &mut impl TreeReadServicePort) {
    let columns = FileColumns {
        present: [KindBits::from(2)].into_iter().collect(),
        ..FileColumns::default()
    };
    assert_eq!(
        service.lookup().presence_of(&columns, 2.into()),
        Presence::Present
    );

    assert_eq!(
        service
            .structured_writer(4.into(), &[KindSet::default()])
            .element_count(),
        0.into()
    );
    interrupt(service);
    assert_eq!(service.writer(4.into()).element_count(), 0.into());
    service.enter_node(1.into(), FieldCode::NO_FIELD, 0.into());
    service.token(2.into(), 3.into(), 0.into(), 1.into());
    service.leave_node(1.into());
    assert_eq!(
        service.take_fields().0.as_slice(),
        [0, 3].map(FieldCode::from)
    );
    let token = 1.into();
    let assigned = FieldCode::from(1);
    let classified = FieldColumn(vec![FieldCode::NO_FIELD, assigned]);
    assert_ne!(service.field_of(token), assigned);
    service.publish_fields(classified);
    assert_eq!(service.field_of(token), assigned);
    assert_eq!(service.finished().element_count(), 2.into());
    let root = Position::from(0);
    assert_eq!(
        (service.kind_of(root), service.implied_of(root)),
        (1.into(), Implied::No)
    );
    assert_eq!(service.kind_codes(), [1, 2].map(KindBits::from));
    assert_eq!(
        (service.node_count(), service.own_end()),
        (1.into(), 2.into())
    );
    assert_eq!(
        (service.subtree_end_of(root), service.form_of(token)),
        (1.into(), ElementForm::Token)
    );
    assert_eq!(
        (service.parent_of(token), service.ordinal_of(token)),
        (0.into(), 0.into())
    );
    assert_eq!(
        service.span_of(1.into()),
        ByteSpan {
            start: 0.into(),
            end: 1.into()
        }
    );
    let roots: &[AttachedRoot] = &[];
    let leaves: &[_] = &[token];
    let nodes: &[_] = &[root];
    assert_eq!(
        (
            service.ids_of_field(1.into()),
            service.ids_of_kind(1.into())
        ),
        (leaves, nodes)
    );
    assert_eq!(service.children_of(root), leaves);
    assert_eq!(service.child_rows(0.into()).collect::<Vec<_>>(), [1.into()]);

    assert_eq!(
        service.starting_at(0.into()).collect::<Vec<_>>(),
        [0.into(), 1.into()]
    );
    assert_eq!(
        service.ending_at(1.into()).collect::<Vec<_>>(),
        [0.into(), 1.into()]
    );
    assert_eq!(
        service.kinds().collect::<Vec<_>>(),
        [1, 2].map(KindBits::from)
    );
    let expected: KindsPresent = [1, 2].map(KindBits::from).into_iter().collect();
    assert_eq!(service.kinds_present(), &expected);
    assert_eq!(
        (service.presence_of(3.into()), service.intersects(&expected)),
        (Presence::Absent, Presence::Present)
    );
    assert_eq!(
        (service.has_embedded_segments(), service.attached_roots()),
        (Presence::Absent, roots)
    );
    let empty = Count::from(0);
    assert_ne!(service.element_count(), empty);
    service.clear();
    assert_eq!(service.element_count(), empty);
}
#[test]
fn new_writer_reclaims_interrupted_staging_and_rebuilds_only_current_rows() {
    check(&mut super::factory::new(
        Off,
        crate::numbering::factory::new(Off),
        crate::tree_lookup::factory::new(
            Off,
            ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
            crate::numbering::factory::new(Off),
            crate::tree_text::factory::new(Off),
        ),
        crate::tree_write::factory::new(Off),
    ));
}

#[test]
fn abandoned_field_classification_cannot_finish_and_does_not_poison_reuse() {
    let mut tree = service_test::trees(Off).empty();
    let sink = service_test::small(&mut tree);
    let fields = sink.take_fields();
    let finish = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _stale = sink.finished();
    }))
    .expect_err("unpaired field operation");
    assert_eq!(
        finish.downcast_ref::<&str>(),
        Some(&"return classified fields before finishing")
    );
    let take = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let _second = sink.take_fields();
    }))
    .expect_err("unpaired field operation");
    assert_eq!(
        take.downcast_ref::<&str>(),
        Some(&"field column already taken")
    );
    drop(fields);
    let fresh = tree.writer(2.into());
    fresh.enter_node(1.into(), 3.into(), 0.into());
    fresh.leave_node(1.into());
    let read = fresh.finished();
    assert_eq!(read.ids_of_field(3.into()), [0.into()]);
    assert_eq!(read.element_count(), 1.into());
}

#[test]
fn publishing_an_unpaired_column_cannot_duplicate_postings() {
    let mut tree = service_test::trees(Off).empty();
    let sink = service_test::small(&mut tree);
    let mut fields = sink.take_fields();
    fields.0.fill(3.into());
    sink.publish_fields(fields.clone());
    let publish = std::panic::catch_unwind(AssertUnwindSafe(|| {
        sink.publish_fields(fields);
    }))
    .expect_err("unpaired field operation");
    assert_eq!(
        publish.downcast_ref::<&str>(),
        Some(&"take fields before publishing")
    );
    assert_eq!(
        sink.finished().ids_of_field(3.into()),
        [0, 1, 2, 3, 4].map(Into::into)
    );
}

#[test]
fn lookup_uses_supplied_columns_when_the_worker_holds_a_different_file() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.writer(2.into());
    writer.enter_node(1.into(), FieldCode::NO_FIELD, 0.into());
    writer.leave_node(1.into());
    let read = writer.finished();
    assert_eq!(read.presence_of(1.into()), Presence::Present);
    let empty = FileColumns::default();
    assert_eq!(
        read.lookup().presence_of(&empty, 1.into()),
        Presence::Absent
    );
    assert_eq!(
        read.lookup().presence_of(&empty, 0.into()),
        Presence::Absent
    );
}

#[test]
fn a_reused_writer_cannot_see_any_cached_positions_from_the_previous_file() {
    let mut tree = service_test::trees(Off).empty();
    let first = tree.writer(4.into());
    first.enter_node(1.into(), 0.into(), 0.into());
    first.leave_node(1.into());
    first.enter_node(2.into(), 0.into(), 1.into());
    first.leave_node(2.into());
    let root = first.embed(
        0.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    first.enter_node(3.into(), 0.into(), 0.into());
    first.leave_node(1.into());
    let read = first.finished();
    assert!(read.child_rows(0.into()).any(|id| id == root.0));
    assert!(
        read.attached_roots()
            .iter()
            .any(|item| item.root == 1.into())
    );
    assert!(read.starting_at(0.into()).next().is_some());
    assert!(read.ending_at(1.into()).next().is_some());
    let original = read.as_ref();
    assert!(original.topology.attached.get().is_some());
    assert!(original.roots.get().is_some());
    assert!(original.topology.by_start.get().is_some());
    assert!(original.topology.by_end.get().is_some());

    let next = tree.writer(2.into());
    next.enter_node(1.into(), 0.into(), 5.into());
    next.leave_node(6.into());
    let second = next.finished();
    let columns = second.as_ref();
    assert!(columns.topology.attached.get().is_none());
    assert!(columns.roots.get().is_none());
    assert!(columns.topology.by_start.get().is_none());
    assert!(columns.topology.by_end.get().is_none());
    assert!(second.starting_at(0.into()).next().is_none());
    assert!(second.ending_at(1.into()).next().is_none());
    assert!(second.child_rows(0.into()).next().is_none());
    assert_eq!(second.attached_roots(), &[]);
}

#[test]
fn live_suffix_preserves_node_ids_and_restores_source_order_and_indexes() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.projected_writer(8.into(), TokenDemand::NodesOnly, 3.into());
    assert_eq!(writer.token_demand(), TokenDemand::NodesOnly);
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.token(3.into(), 0.into(), 0.into(), 1.into());
    writer.enter_node(2.into(), 0.into(), 1.into());
    writer.leave_node(2.into());
    writer.leave_node(3.into());
    let before = writer.finished();
    assert_eq!(before.token_state(), TokenState::Deferred);
    assert_eq!(before.kind_codes(), &[1.into(), 2.into()]);
    assert_eq!(before.children_of(0.into()), &[1.into()]);
    assert_eq!(before.ids_of_kind(3.into()), []);
    assert!(before.starting_at(0.into()).eq([0.into()]));
    let ids = before.ids_of_kind(2.into()).to_vec();
    let token = TokenProjection {
        parent: 0.into(),
        ordinal: 0.into(),
        kind: 3.into(),
        field: 4.into(),
        span: ByteSpan {
            start: 0.into(),
            end: 1.into(),
        },
        text: TokenText::AsWritten,
    };
    let _mixed = writer.materialize_tokens([
        token,
        TokenProjection {
            ordinal: 2.into(),
            span: ByteSpan {
                start: 2.into(),
                end: 3.into(),
            },
            text: TokenText::Decoded("end".into()),
            ..token
        },
    ]);
    let after = writer.finished();
    assert_eq!(after.token_state(), TokenState::Materialized);
    assert_eq!(after.ids_of_kind(2.into()), ids);
    assert_eq!(after.ids_of_kind(3.into()), &[2.into(), 3.into()]);
    assert_eq!(after.ids_of_field(4.into()), &[2.into(), 3.into()]);
    assert_eq!(after.children_of(0.into()), &[2.into(), 1.into(), 3.into()]);
    assert_eq!(after.ordinal_of(1.into()), 1.into());
    assert_eq!(after.decoded_of(3.into()), TokenText::Decoded("end".into()));
    assert!(after.starting_at(0.into()).eq([0.into(), 2.into()]));
    let capacity = after.as_ref().kind.capacity();
    assert_eq!(writer.materialize_tokens([token]).element_count(), 4.into());
    tree.clear();
    assert_eq!(tree.as_ref().kind.capacity(), capacity);
    assert_eq!(
        tree.writer(8.into()).token_demand(),
        TokenDemand::WithTokens
    );
}

#[test]
fn embedded_live_suffix_keeps_host_identity_and_separates_text_from_places() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.projected_writer(8.into(), TokenDemand::WithTokens, 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let outer = writer.materialize_tokens([TokenProjection {
        parent: 0.into(),
        ordinal: 0.into(),
        kind: 2.into(),
        field: 0.into(),
        span: ByteSpan {
            start: 0.into(),
            end: 1.into(),
        },
        text: TokenText::AsWritten,
    }]);
    assert_eq!(outer.kind_of(1.into()), 2.into());
    assert_eq!(outer.as_ref().topology.by_kind.positions, []);
    let root = writer.embed(
        1.into(),
        EmbeddedText {
            text: "λ".into(),
            mapping: EmbeddedMapping::Exact(5.into()),
        },
    );
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(2.into());
    assert_eq!(root.0, 2.into());
    assert_eq!(writer.parent_of(root.0), 1.into());
    let _mixed = writer.materialize_tokens([TokenProjection {
        parent: root.0,
        ordinal: 0.into(),
        kind: 2.into(),
        field: 0.into(),
        span: ByteSpan {
            start: 0.into(),
            end: 2.into(),
        },
        text: TokenText::AsWritten,
    }]);
    assert_eq!(writer.as_ref().topology.by_kind.positions, []);
    let after = writer.finished();
    assert_eq!(after.own_end(), root.0);
    assert_eq!(after.parent_of(root.0), 1.into());
    assert_eq!(after.parent_of(3.into()), root.0);
    assert_eq!(after.form_of(3.into()), ElementForm::Token);
    assert_eq!(after.ids_of_kind(2.into()), &[1.into(), 3.into()]);
    assert_eq!(
        after.span_of(3.into()),
        ByteSpan {
            start: 5.into(),
            end: 7.into()
        }
    );
    assert_eq!(after.decoded_of(3.into()), TokenText::Decoded("λ".into()));
    let validity = |length: usize, own| {
        SpanValidity::from((after.as_ref(), KindBits::from(2), Count::from(length), own))
    };
    assert_eq!(validity(1, Presence::Absent).invalid_text, Presence::Absent);
    assert_eq!(
        validity(1, Presence::Present).invalid_places,
        Presence::Absent
    );
    assert_eq!(
        validity(1, Presence::Absent).invalid_places,
        Presence::Present
    );
    assert_eq!(
        validity(0, Presence::Present).invalid_text,
        Presence::Present
    );
    assert_eq!(
        validity(0, Presence::Absent).invalid_text,
        Presence::Present
    );
}

#[test]
fn failed_live_projection_cannot_leak_pending_text_into_next_file() {
    let mut tree = service_test::trees(Off).empty();
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        let sink = tree.projected_writer(3.into(), TokenDemand::NodesOnly, 1.into());
        sink.enter_node(1.into(), 0.into(), 0.into());
        sink.leave_node(1.into());
        let _read = sink.materialize_tokens([TokenProjection {
            parent: 0.into(),
            ordinal: 3.into(),
            kind: 2.into(),
            field: 0.into(),
            span: ByteSpan {
                start: 0.into(),
                end: 1.into(),
            },
            text: TokenText::Decoded("old".into()),
        }]);
    }));
    let panic = outcome.expect_err("invalid ordinal must be refused");
    assert_eq!(
        panic.downcast_ref::<&str>().copied(),
        Some("invalid segment parent or token ordinal")
    );
    let sink = tree.writer(3.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(2.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());
    let read = sink.finished();
    assert_eq!(read.decoded_of(1.into()), TokenText::AsWritten);
    assert_eq!(read.ids_of_kind(2.into()), &[1.into()]);
}

#[test]
#[should_panic(expected = "materialize requested tokens before finishing or embedding")]
fn finishing_cannot_discard_a_requested_suffix() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.projected_writer(3.into(), TokenDemand::WithTokens, 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _read = writer.finished();
}

#[test]
#[should_panic(expected = "materialize requested tokens before finishing or embedding")]
fn embedding_cannot_replace_a_requested_suffix() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.projected_writer(3.into(), TokenDemand::WithTokens, 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _root = writer.embed(
        0.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
}

#[test]
fn classifier_can_assign_fields_after_live_projection() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.projected_writer(4.into(), TokenDemand::WithTokens, 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.enter_node(2.into(), 0.into(), 0.into());
    writer.leave_node(0.into());
    writer.leave_node(1.into());
    let _mixed = writer.materialize_tokens([TokenProjection {
        parent: 0.into(),
        ordinal: 1.into(),
        kind: 3.into(),
        field: 0.into(),
        span: ByteSpan {
            start: 0.into(),
            end: 1.into(),
        },
        text: TokenText::AsWritten,
    }]);
    let mut fields = writer.take_fields();
    assert_eq!(fields.0.len(), 3);
    assert_eq!(writer.children_of(0.into()), &[1.into(), 2.into()]);
    assert_eq!(writer.kind_of(2.into()), 3.into());
    fields.0[1] = 7.into();
    writer.publish_fields(fields);
    let read = writer.finished();
    assert_eq!(read.ids_of_field(7.into()), &[1.into()]);
    assert_eq!(read.ids_of_kind(3.into()), &[2.into()]);
}

#[test]
fn many_live_segments_publish_kind_postings_once() {
    let recorder = Recorder::default();
    let mut tree = service_test::trees(recorder.clone()).empty();
    let writer = tree.projected_writer(4.into(), TokenDemand::WithTokens, 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _outer = writer.materialize_tokens([]);
    for ordinal in 0_u32..64 {
        let root = writer.embed(
            0.into(),
            EmbeddedText {
                text: "x".into(),
                mapping: EmbeddedMapping::WholeHost,
            },
        );
        writer.defer_tokens();
        writer.enter_node(2.into(), 0.into(), 0.into());
        writer.leave_node(1.into());
        let mixed = writer.materialize_tokens([TokenProjection {
            parent: root.0,
            ordinal: 0.into(),
            kind: 3.into(),
            field: 0.into(),
            span: ByteSpan {
                start: 0.into(),
                end: 1.into(),
            },
            text: TokenText::AsWritten,
        }]);
        assert_eq!(mixed.ordinal_of(root.0), ordinal.into());
    }
    let read = writer.finished();
    assert_eq!(read.ids_of_kind(3.into()).len(), 64);
    let snapshot = recorder.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["tree.numbering.postings"].calls, 1);
    assert_eq!(points["tree.write.present"].calls, 1);
}
