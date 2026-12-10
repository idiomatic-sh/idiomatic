//! Updating formatted properties is transactional.
use crate::{
    tree_write::service::{finished, writer},
    *,
};
use std::fmt;
struct Failing;
impl fmt::Display for Failing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("partial")?;
        Err(fmt::Error)
    }
}
#[test]
fn property_replaces_only_on_success() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut writer_state = writer(&mut tree, 2.into());
    writer_state
        .node_property_fmt(1.into(), format_args!("{Failing}"))
        .expect("a property with no open node is ignored");
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.node_property(1.into(), "first".into());
    let fmt_err = writer_state
        .node_property_fmt(1.into(), format_args!("{Failing}"))
        .expect_err("failing Display must propagate fmt::Error");
    assert_eq!(fmt_err, core::fmt::Error);
    writer_state.leave_node(1.into());
    assert_eq!(
        finished(&mut writer_state).property_of(0.into(), 1.into()),
        PropertyText::Recorded("first".into())
    );
}

#[test]
fn diagnostics_borrow_the_original_span_metadata_and_message() {
    let mut tree = FileTree::<instrumentation::Off>::default();
    let mut sink = writer(&mut tree, 2.into());
    let metadata = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: "recovered".into(),
    };
    sink.diagnose_with_metadata(3.into(), 9.into(), "source span".into(), metadata);
    let read = finished(&mut sink);
    let expected = Diagnostic {
        start: 3.into(),
        end: 9.into(),
        metadata,
        message: "source span".into(),
    };
    assert_eq!(read.diagnostics().collect::<Vec<_>>(), [expected]);
}
