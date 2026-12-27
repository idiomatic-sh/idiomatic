//! Live token projection, writer reuse, and field-classification tests for `tree_read`.

use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_lookup::interface::TreeLookupServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::tree_read::types::{
    ElementForm, EmbeddedMapping, EmbeddedText, FileColumns, KindBits, Presence, SpanValidity,
    TokenDemand, TokenProjection, TokenState, TokenText,
};
use crate::tree_reports::interface::TreeReportsServicePort as _;
use crate::tree_write::service_test;
use crate::trees::interface::TreesServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::{ByteSpan, Count};
use std::panic::AssertUnwindSafe;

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
    writer.enter_node(
        1.into(),
        crate::tree_read::types::FieldCode::NO_FIELD,
        0.into(),
    );
    writer.leave_node(1.into());
    let read = writer.finished();
    assert_eq!(read.presence_of(1.into()), Presence::Present);
    let empty = FileColumns::empty();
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
    let writer = tree.nodes_only_writer(8.into(), 3.into());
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
    let writer = tree.tokens_writer(8.into(), 1.into());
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
        let sink = tree.nodes_only_writer(3.into(), 1.into());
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
    let writer = tree.tokens_writer(3.into(), 1.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let _read = writer.finished();
}

#[test]
#[should_panic(expected = "materialize requested tokens before finishing or embedding")]
fn embedding_cannot_replace_a_requested_suffix() {
    let mut tree = service_test::trees(Off).empty();
    let writer = tree.tokens_writer(3.into(), 1.into());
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
    let writer = tree.tokens_writer(4.into(), 1.into());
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
    let writer = tree.tokens_writer(4.into(), 1.into());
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
