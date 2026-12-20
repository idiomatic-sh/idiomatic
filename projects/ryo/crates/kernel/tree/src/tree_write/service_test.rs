//! Writer form, completion and event-order controls.

use super::interface::TreeWriteServicePort;
use crate::tree_events::interface::TreeEventsServicePort;
use crate::tree_read::interface::TreeReadServicePort;
use crate::tree_read::types::*;
use crate::tree_reports::interface::TreeReportsServicePort as _;
use crate::trees::interface::TreesServicePort;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::types::{NameText, Offset, Position};
use std::fmt::{Arguments, Result as FmtResult};
#[test]
fn form_of_answers_as_is_token_did() {
    let mut tree = trees(Off).empty();
    let writer_state = small(&mut tree);
    let read = writer_state.finished();
    assert_eq!(read.form_of(1.into()), ElementForm::Node);
    assert_eq!(read.form_of(2.into()), ElementForm::Token);
}
#[test]
fn an_unlocated_node_spans_no_span() {
    let mut tree = trees(Off).empty();
    let writer_state = tree.writer(2.into());
    writer_state.enter_unlocated_node(1.into(), 0.into());
    writer_state.leave_node(7.into());
    assert_eq!(
        writer_state.finished().span_of(0.into()),
        ryo_table::table::types::ByteSpan::NO_SPAN
    );
}
#[test]
fn finished_answers_the_tree_it_wrote() {
    let mut tree = trees(Off).empty();
    let writer_state = tree.writer(2.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.token(0.into(), 0.into(), 0.into(), 2.into());
    let read = writer_state.finished();
    assert_eq!(usize::from(read.element_count()), 2);
    assert_eq!(read.span_of(0.into()).end, 2.into());
    assert_eq!(writer_state.finished().children_of(0.into()), [1.into()]);
}

/// Build the historical five-element mixed tree from the original parser suite.
pub(crate) fn small<T>(tree: &mut T) -> &mut T
where
    T: TreeReadServicePort,
{
    let w = tree.writer(16.into());
    w.enter_node(1.into(), 0.into(), 0.into());
    w.token(10.into(), 0.into(), 0.into(), 1.into());
    w.enter_node(2.into(), 3.into(), 2.into());
    w.decoded_token(11.into(), 0.into(), 2.into(), 3.into(), "bee".into());
    w.leave_node(3.into());
    w.token(12.into(), 0.into(), 4.into(), 5.into());
    w.leave_node(5.into());
    w
}

/// Records generic traversal calls in this probe so ordering can be asserted.
#[derive(Default)]
struct CallLog(Vec<&'static str>);

impl TreeEventsServicePort for CallLog {
    fn diagnose(&mut self, _: Offset, _: Offset, _: NameText<'_>) {
        self.0.push("diagnose");
    }

    fn enter_node(&mut self, _: KindBits, _: FieldCode, _: Offset) {
        self.0.push("enter_node");
    }

    fn enter_implied_node(&mut self, _: KindBits, _: FieldCode) {
        self.0.push("enter_implied_node");
    }

    fn leave_node(&mut self, _: Offset) {
        self.0.push("leave_node");
    }

    fn node_property(&mut self, _: PropertyId, _: NameText<'_>) {
        self.0.push("node_property");
    }

    fn token(&mut self, _: KindBits, _: FieldCode, _: Offset, _: Offset) {
        self.0.push("token");
    }

    fn decoded_token(&mut self, _: KindBits, _: FieldCode, _: Offset, _: Offset, _: NameText<'_>) {
        self.0.push("decoded_token");
    }

    fn diagnose_with_metadata(
        &mut self,
        _: Offset,
        _: Offset,
        _: NameText<'_>,
        _: DiagnosticMetadata,
    ) {
        self.0.push("diagnose_with_metadata");
    }

    fn embed(&mut self, host: Position, _: EmbeddedText<'_>) -> EmbeddedRoot {
        self.0.push("embed");
        EmbeddedRoot(host)
    }

    fn enter_unlocated_node(&mut self, _: KindBits, _: FieldCode) {
        self.0.push("enter_unlocated_node");
    }

    fn node_property_fmt(&mut self, _: PropertyId, _: Arguments<'_>) -> FmtResult {
        self.0.push("node_property_fmt");
        Ok(())
    }

    fn set_syntax_acceptance(&mut self, _: SyntaxAcceptance) {
        self.0.push("set_syntax_acceptance");
    }
}

#[test]
fn a_recorded_walk_replays_its_calls() {
    fn walk(writer: &mut impl TreeEventsServicePort) {
        writer.enter_node(1.into(), 0.into(), 0.into());
        writer.token(2.into(), 0.into(), 0.into(), 1.into());
        writer.leave_node(1.into());
    }
    let mut recorded = CallLog::default();
    walk(&mut recorded);
    assert_eq!(recorded.0, ["enter_node", "token", "leave_node"]);
    let mut tree = trees(Off).empty();
    let sink = tree.writer(3.into());
    walk(sink);
    let read = sink.finished();
    assert_eq!(read.children_of(0.into()), [1.into()]);
    assert_eq!(read.kind_of(1.into()), 2.into());
}

#[test]
fn tokens_without_an_open_node_leave_the_tree_empty() {
    let mut tree = trees(Off).empty();
    let out = tree.writer(2.into());
    out.token(1.into(), 0.into(), 0.into(), 1.into());
    out.decoded_token(1.into(), 0.into(), 0.into(), 1.into(), "orphan".into());
    assert_eq!(usize::from(out.finished().element_count()), 0);
}

#[test]
fn abandoned_tokens_do_not_publish_decoded_text() {
    let mut tree = trees(Off).empty();
    {
        let out = tree.writer(3.into());
        out.enter_node(1.into(), 0.into(), 0.into());
        out.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "first".into());
    }
    assert_eq!(tree.decoded_of(0.into()), TokenText::AsWritten);
    let out = tree.writer(3.into());
    out.enter_node(1.into(), 0.into(), 0.into());
    out.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "second".into());
    out.leave_node(1.into());
    assert_eq!(
        out.finished().decoded_of(1.into()),
        TokenText::Decoded("second".into())
    );
}

#[test]
fn embedded_roots_under_one_host_follow_its_original_children() {
    let mut tree = trees(Off).empty();
    let out = tree.writer(3.into());
    out.enter_node(1.into(), 0.into(), 0.into());
    out.token(2.into(), 0.into(), 0.into(), 1.into());
    out.leave_node(1.into());
    for expected in [2, 4] {
        let root = out.embed(
            0.into(),
            EmbeddedText {
                text: "X".into(),
                mapping: EmbeddedMapping::WholeHost,
            },
        );
        assert_eq!(root.0, expected.into());
        out.enter_node(1.into(), 0.into(), 0.into());
        out.token(2.into(), 0.into(), 0.into(), 1.into());
        out.leave_node(1.into());
    }
    let read = out.finished();
    assert_eq!(
        read.child_rows(0.into()).collect::<Vec<_>>(),
        [1.into(), 2.into(), 4.into()]
    );
    assert_eq!(u32::from(read.ordinal_of(2.into())), 1);
    assert_eq!(u32::from(read.ordinal_of(4.into())), 2);
    assert_eq!(read.decoded_of(3.into()), TokenText::Decoded("X".into()));
    assert_eq!(read.decoded_of(5.into()), TokenText::Decoded("X".into()));
}

#[test]
fn embedded_text_distinguishes_split_characters_from_missing_bytes() {
    for mapping in [EmbeddedMapping::Exact(0.into()), EmbeddedMapping::WholeHost] {
        let mut tree = trees(Off).empty();
        let out = tree.writer(3.into());
        out.enter_node(1.into(), 0.into(), 0.into());
        out.leave_node(3.into());
        let _root = out.embed(
            0.into(),
            EmbeddedText {
                mapping,
                text: "éx".into(),
            },
        );
        out.enter_node(1.into(), 0.into(), 0.into());
        for (from, to) in [(0, 1), (1, 2), (1, 1), (0, 2), (2, 4), (2, 1)] {
            out.token(2.into(), 0.into(), from.into(), to.into());
        }
        out.decoded_token(2.into(), 0.into(), 0.into(), 1.into(), "explicit".into());
        out.leave_node(3.into());
        let read = out.finished();
        for id in [2, 3, 4] {
            assert_eq!(read.decoded_of(id.into()), TokenText::Decoded("".into()));
        }
        assert_eq!(read.decoded_of(5.into()), TokenText::Decoded("é".into()));
        for id in [6, 7] {
            assert_eq!(read.decoded_of(id.into()), TokenText::AsWritten);
        }
        assert_eq!(
            read.decoded_of(8.into()),
            TokenText::Decoded("explicit".into())
        );
    }
}

#[test]
fn only_decoded_tokens_receive_text_records_after_numbering() {
    let mut tree = trees(Off).empty();
    let sink = tree.writer(4.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(2.into(), 0.into(), 0.into(), 1.into());
    sink.decoded_token(3.into(), 0.into(), 1.into(), 2.into(), "two".into());
    sink.enter_node(1.into(), 0.into(), 2.into());
    sink.leave_node(2.into());
    sink.leave_node(2.into());
    let read = sink.finished();
    assert_eq!(read.as_ref().decoded.ready.len(), 1);
    assert_eq!(read.decoded_of(2.into()), TokenText::AsWritten);
    assert_eq!(read.decoded_of(3.into()), TokenText::Decoded("two".into()));
}

#[test]
fn clear_shrinks_oversized_tree_and_preserves_subsequent_file_correctness() {
    let mut tree = trees(Off).empty();
    {
        let sink = tree.writer(8.into());
        sink.enter_node(1.into(), 0.into(), 0.into());
        let big_text = "x".repeat(128 * 1024);
        sink.decoded_token(
            2.into(),
            0.into(),
            0.into(),
            1.into(),
            big_text.as_str().into(),
        );
        for idx in 1_u32..20_000_u32 {
            sink.token(3.into(), 0.into(), idx.into(), (idx + 1_u32).into());
        }
        sink.leave_node(20_001_u32.into());
        let _done = sink.finished();
    }
    assert!(
        tree.as_ref().kind.capacity() > crate::tree_read::constants::SOFT_CAP_ELEMENTS,
        "large file must exceed element soft cap before clear"
    );
    assert!(
        tree.as_ref().texts.capacity() > crate::tree_read::constants::SOFT_CAP_TEXT_BYTES,
        "large decoded text must exceed text soft cap before clear"
    );
    tree.clear();
    assert!(
        tree.as_ref().kind.capacity() <= crate::tree_read::constants::SOFT_CAP_ELEMENTS,
        "element columns must shrink to soft cap"
    );
    assert!(
        tree.as_ref().topology.by_kind.positions.capacity()
            <= crate::tree_read::constants::SOFT_CAP_ELEMENTS,
        "CSR positions must shrink to soft cap"
    );
    assert!(
        tree.as_ref().texts.capacity() <= crate::tree_read::constants::SOFT_CAP_TEXT_BYTES,
        "text arena must shrink to soft cap"
    );

    let sink = tree.writer(8.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.decoded_token(2.into(), 0.into(), 0.into(), 2.into(), "ok".into());
    sink.leave_node(2.into());
    let read = sink.finished();
    assert_eq!(usize::from(read.element_count()), 2_usize);
    assert_eq!(read.decoded_of(1.into()), TokenText::Decoded("ok".into()));
}

#[test]
fn classification_and_repeated_completion_build_indexes_once_per_file() {
    let recorder = Recorder::default();
    let mut tree = trees(recorder.clone()).empty();
    for kind in [64_u16, 63] {
        let sink = tree.writer(65.into());
        sink.enter_node(kind.into(), 0.into(), 0.into());
        sink.token(kind.into(), 0.into(), 0.into(), 1.into());
        sink.leave_node(1.into());
        let mut fields = sink.take_fields();
        fields.0.fill(0.into());
        sink.publish_fields(fields);
        for _ in 0_u8..2 {
            let read = sink.finished();
            assert_eq!(read.ids_of_kind(kind.into()), &[0.into(), 1.into()]);
            assert_eq!(read.kinds().collect::<Vec<_>>(), [KindBits::from(kind)]);
        }
    }
    let snapshot = recorder.snapshot().expect("closed spans");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["tree.numbering.postings"].calls, 2);
    assert_eq!(points["tree.write.present"].calls, 2);
}

/// Bind the tree and both lazy offset indexes to one test worker.
pub(crate) fn trees<I>(kit: I) -> impl TreesServicePort
where
    I: Instruments,
{
    let indexes = ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default());
    let lookup = crate::tree_lookup::factory::new(
        kit.clone(),
        indexes,
        crate::numbering::factory::new(kit.clone()),
        crate::tree_text::factory::new(kit.clone()),
    );
    let cursor = kit.clone();
    crate::factory::new(
        kit.clone(),
        lookup.clone(),
        move || {
            crate::tree_read::factory::new(
                kit.clone(),
                crate::numbering::factory::new(kit.clone()),
                lookup.clone(),
                crate::tree_write::factory::new(kit.clone()),
            )
        },
        move || crate::locate::factory::new(cursor.clone()),
    )
}

#[test]
fn the_structured_pass_indexes_its_real_child_kinds() {
    let mut tree = trees(Off).empty();
    let set = KindSet([
        MaskWord::from(2),
        MaskWord::default(),
        MaskWord::default(),
        MaskWord::default(),
    ]);
    let sink = tree.structured_writer(4.into(), &[set]);
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.token(3.into(), 0.into(), 0.into(), 1.into());
    sink.leave_node(1.into());
    let read = sink.finished();
    assert_eq!(read.kind_codes(), [1.into(), 3.into()]);
    assert_eq!(read.as_ref().sets[0].child_kinds.0[0], MaskWord::from(8));
    assert_eq!(read.as_ref().topology.enclosing[0][1], 0.into());
    let matches = [3.into()].into_iter().collect();
    let absent = [2.into()].into_iter().collect();
    assert_eq!(read.intersects(&matches), Presence::Present);
    assert_eq!(read.intersects(&absent), Presence::Absent);
}

fn check(service: &impl TreeWriteServicePort) {
    let mut columns = FileColumns::default();
    service.begin(&mut columns, TokenDemand::NodesOnly, 11.into());
    assert_eq!(columns.tokens, TokenState::Deferred);
    assert_eq!(columns.source_length, 11.into());
    columns.topology.by_kind.offsets = vec![0, 1, 1, 3];
    let expected = KindsPresent(vec![MaskWord::from(5), MaskWord::from(0)]);
    assert_ne!(columns.present, expected);
    service.present(&mut columns, 65.into());
    assert_eq!(columns.present, expected);
}
#[test]
fn vocabulary_width_includes_absent_high_kinds() {
    check(&super::factory::new(Off));
}
