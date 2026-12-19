//! Delivery uses the selected recorder and retains file and row specificity.
use super::interface::RowWriterServicePort;
use super::types::{Missing, PartialReport, ReportScope, ReportText};
use crate::catalog::schema::SyntaxTreeRow;
use crate::cells::types::FileId;
use crate::rows::interface::RowsServicePort;
use instrumentation::recording::Recorder;

#[derive(Default)]
struct Reports(Vec<(ReportScope, String, Missing)>);

impl RowsServicePort<SyntaxTreeRow> for Reports {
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
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("partials delivered");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.row_writer.partial"].calls, 2);
}
fn check(service: &impl RowWriterServicePort) {
    assert_eq!(
        service.deliver(
            ReportScope::File(FileId::from(13)),
            ReportText::UNLOCATED,
            Missing::Kind("token".into())
        ),
        PartialReport::File(
            FileId::from(13),
            "unlocated".into(),
            Missing::Kind("token".into())
        )
    );
    assert_eq!(
        service.deliver(ReportScope::Project, "partial".into(), Missing::Any),
        PartialReport::Project("partial".into(), Missing::Any)
    );
}

#[test]
fn typed_writer_dispatches_to_the_selected_sink() {
    let kit = Recorder::default();
    bind(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("writer finished");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["relations.row_writer.partial"].calls,
        2
    );
}

fn bind(service: &impl RowWriterServicePort) {
    let mut sink = Reports::default();
    let scope = ReportScope::File(FileId::from(13));
    for report in [
        service.deliver(scope, ReportText::UNLOCATED, Missing::Kind("token".into())),
        service.deliver(ReportScope::Project, "partial".into(), Missing::Any),
    ] {
        match report {
            PartialReport::Project(text, rows) => sink.partial(text, rows),
            PartialReport::File(file, text, rows) => sink.partial_at(file, text, rows),
        }
    }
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
