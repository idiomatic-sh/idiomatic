//! Delivery uses the selected recorder and retains file and row specificity.
use super::interface::ReportDelivery as _;
use super::service::RowWriterService;
use super::types::{Missing, ReportScope, ReportText};
use crate::catalog::types::SyntaxTreeRow;
use crate::cells::types::FileId;
use crate::row_writer::interface::Rows;
use instrumentation::recording::Recorder;

#[derive(Default)]
struct Reports(Vec<(ReportScope, String, Missing)>);

impl Rows<SyntaxTreeRow> for Reports {
    fn write(&mut self, _: SyntaxTreeRow) {
        panic!("a partial report must never produce a row");
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        self.0.push((
            ReportScope::Project,
            String::from(<&str>::from(report)),
            missing,
        ));
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.0.push((
            ReportScope::File(file),
            String::from(<&str>::from(report)),
            missing,
        ));
    }
}

#[test]
fn delivery_preserves_the_affected_rows_and_location() {
    let kit = Recorder::default();
    let writer = RowWriterService::new(kit.clone());
    let mut sink = Reports::default();
    let scope = ReportScope::File(FileId::from(13));
    writer.deliver(
        &mut sink,
        scope,
        ReportText::UNLOCATED,
        Missing::Kind("token".into()),
    );
    writer.deliver(
        &mut sink,
        ReportScope::Project,
        "partial".into(),
        Missing::Any,
    );
    assert_eq!(
        sink.0,
        [
            (
                scope,
                String::from("unlocated"),
                Missing::Kind("token".into())
            ),
            (ReportScope::Project, String::from("partial"), Missing::Any)
        ]
    );
    let snapshot = kit.snapshot().expect("partials delivered");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.row_writer.partial"].calls, 2);
}

#[test]
fn parser_reports_use_the_documented_messages() {
    assert_eq!(
        <&str>::from(ReportText::SYNTAX_ERRORS),
        "the file has syntax errors"
    );
    assert_eq!(
        <&str>::from(ReportText::UNPARSED),
        "the file could not be parsed"
    );
}
