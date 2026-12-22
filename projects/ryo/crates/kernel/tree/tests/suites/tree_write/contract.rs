//! Public caller exercises each writer operation on a complete file.

use instrumentation::Off;
use ryo_table::table::types::ByteSpan;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::*;
use ryo_tree::tree_reports::interface::TreeReportsServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
#[test]
fn tree_write_conforms() {
    let mut tree = crate::trees(Off).empty();
    let writer_state = tree.writer(5.into());
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.node_property(7.into(), "old".into());
    writer_state
        .node_property_fmt(7.into(), format_args!("new-{}", 7_u16))
        .unwrap();
    writer_state.enter_implied_node(2.into(), 3.into());
    writer_state.leave_node(0.into());
    writer_state.enter_unlocated_node(3.into(), 4.into());
    writer_state.leave_node(0.into());
    writer_state.token(3.into(), 0.into(), 0.into(), 1.into());
    writer_state.decoded_token(4.into(), 0.into(), 1.into(), 2.into(), "x".into());
    writer_state.diagnose(0.into(), 1.into(), "first".into());
    let meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: "syntax".into(),
    };
    writer_state.diagnose_with_metadata(1.into(), 2.into(), "second".into(), meta);
    writer_state.set_syntax_acceptance(SyntaxAcceptance::Rejected);
    writer_state.leave_node(2.into());
    let _root = writer_state.embed(
        0.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.leave_node(1.into());
    let read = writer_state.finished();
    assert_eq!(
        read.property_of(0.into(), 7.into()),
        PropertyText::Recorded("new-7".into())
    );
    assert_eq!(read.implied_of(1.into()), Implied::Yes);
    assert_eq!(read.span_of(2.into()), ByteSpan::NO_SPAN);
    assert_eq!(read.field_of(1.into()), 3.into());
    assert_eq!(read.field_of(2.into()), 4.into());
    assert_eq!(read.acceptance_of(), SyntaxAcceptance::Rejected);
    assert_eq!(read.decoded_of(4.into()), TokenText::Decoded("x".into()));
    let ds = read.diagnostics().collect::<Vec<_>>();
    assert_eq!(ds.len(), 2);
    assert_eq!(ds[0].message, "first".into());
    assert_eq!(ds[1].metadata, meta);
    assert_eq!(ds[1].message, "second".into());
    assert_eq!(read.embedded_segments().next().unwrap().host, 0.into());
}

#[test]
fn deferred_tokens_merge_across_independent_outer_roots() {
    let mut tree = crate::trees(Off).empty();
    let writer = tree.projected_writer(4.into(), TokenDemand::WithTokens, 2.into());
    writer.defer_tokens();
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    writer.enter_node(1.into(), 0.into(), 1.into());
    writer.enter_node(2.into(), 0.into(), 1.into());
    writer.leave_node(2.into());
    writer.leave_node(2.into());
    let _mixed = writer.materialize_tokens([0_u32, 1].map(|parent| TokenProjection {
        parent: parent.into(),
        ordinal: 0.into(),
        kind: 3.into(),
        field: 0.into(),
        span: ByteSpan {
            start: parent.into(),
            end: (parent + 1).into(),
        },
        text: TokenText::AsWritten,
    }));
    let read = writer.finished();
    assert_eq!(read.parent_of(1.into()), 1.into());
    assert_eq!(read.children_of(0.into()), &[3.into()]);
    assert_eq!(read.children_of(1.into()), &[4.into(), 2.into()]);
    assert_eq!(read.ordinal_of(2.into()), 1.into());
    assert_eq!(read.ids_of_kind(3.into()), &[3.into(), 4.into()]);
}
