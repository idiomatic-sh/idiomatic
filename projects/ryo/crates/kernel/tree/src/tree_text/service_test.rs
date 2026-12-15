//! Updating formatted properties is transactional.

use super::interface::TreeTextServicePort;
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::tree_read::schema::TextRecord;
use crate::tree_read::types::*;
use crate::tree_reports::interface::TreeReportsServicePort as _;
use crate::trees::interface::TreesServicePort as _;
use fmt::{Display, Error, Formatter, Result as FmtResult};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::fmt;
struct Failing;
impl Display for Failing {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("partial")?;
        Err(Error)
    }
}
#[test]
fn property_replaces_only_on_success() {
    let mut tree = crate::tree_write::service_test::trees(Off).empty();
    let writer_state = tree.writer(2.into());
    writer_state
        .node_property_fmt(1.into(), format_args!("{Failing}"))
        .expect("a property with no open node is ignored");
    writer_state.enter_node(1.into(), 0.into(), 0.into());
    writer_state.node_property(1.into(), "first".into());
    let fmt_err = writer_state
        .node_property_fmt(1.into(), format_args!("{Failing}"))
        .expect_err("failing Display must propagate fmt::Error");
    assert_eq!(fmt_err, Error);
    writer_state.leave_node(1.into());
    assert_eq!(
        writer_state.finished().property_of(0.into(), 1.into()),
        PropertyText::Recorded("first".into())
    );
}

#[test]
fn diagnostics_borrow_the_original_span_metadata_and_message() {
    let mut tree = crate::tree_write::service_test::trees(Off).empty();
    let sink = tree.writer(2.into());
    let metadata = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: "recovered".into(),
    };
    sink.diagnose_with_metadata(3.into(), 9.into(), "source span".into(), metadata);
    let read = sink.finished();
    let expected = Diagnostic {
        start: 3.into(),
        end: 9.into(),
        metadata,
        message: "source span".into(),
    };
    assert_eq!(read.diagnostics().collect::<Vec<_>>(), [expected]);
}

#[test]
fn only_populated_property_tables_need_a_search() {
    let recorder = Recorder::default();
    let mut tree = crate::tree_write::service_test::trees(recorder.clone()).empty();
    assert_eq!(
        tree.property_of(0.into(), 1.into()),
        PropertyText::Unrecorded
    );
    let sink = tree.writer(2.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    sink.node_property(1.into(), "recorded".into());
    let read = sink.finished();
    assert_eq!(
        read.property_of(0.into(), 1.into()),
        PropertyText::Recorded("recorded".into())
    );
    assert_eq!(
        read.property_of(0.into(), 2.into()),
        PropertyText::Unrecorded
    );
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["tree.text.property"].calls,
        2
    );
}

fn check(service: &impl TreeTextServicePort) {
    let mut columns = FileColumns::default();
    columns.texts.push_str("first-last");
    columns.properties.push(TextRecord {
        key: PropertyKey {
            element: 1.into(),
            property: 3.into(),
        },
        text: 6..10,
    });
    assert_eq!(
        service.property_of(&columns, 1.into(), 3.into()),
        PropertyText::Recorded("last".into())
    );
    assert_eq!(
        service.property_of(&columns, 2.into(), 3.into()),
        PropertyText::Unrecorded
    );
}
#[test]
fn properties_select_only_the_requested_element() {
    check(&super::factory::new(Off));
}
