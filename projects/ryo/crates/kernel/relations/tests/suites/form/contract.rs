//! Check the public form operation and its recorder.
use instrumentation::recording::Recorder;

#[test]
fn project_dependency() {
    let kit = Recorder::default();
    crate::project::project_dependency(kit.clone());
    let snapshot = kit.snapshot().expect("completed project operation");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 3, "measure only the participating operations");
    assert_eq!(
        points["relations.form.project"].calls, 2,
        "unexpected call count for relations.form.project"
    );
    assert_eq!(
        points["relations.cells.encode-row"].calls, 1,
        "unexpected call count for relations.cells.encode-row"
    );
    assert_eq!(
        points["relations.row_writer.partial"].calls, 1,
        "unexpected call count for relations.row_writer.partial"
    );
}
