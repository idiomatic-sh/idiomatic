//! Check the public cells operation and its recorder.
use instrumentation::recording::Recorder;

#[test]
fn encode_dependency() {
    let kit = Recorder::default();
    crate::project::encode_dependency(kit.clone());
    let snapshot = kit.snapshot().expect("completed project operation");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1, "measure only the participating operations");
    assert_eq!(
        points["relations.cells.encode-row"].calls, 1,
        "unexpected call count for relations.cells.encode-row"
    );
}
