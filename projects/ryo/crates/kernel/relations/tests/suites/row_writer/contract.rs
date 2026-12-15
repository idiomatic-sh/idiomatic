//! Check the public row writer operation and its recorder.
use instrumentation::recording::Recorder;

#[test]
fn deliver_partial() {
    let kit = Recorder::default();
    crate::project::deliver_partial(kit.clone());
    let snapshot = kit.snapshot().expect("completed project operation");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1, "measure only the participating operations");
    assert_eq!(
        points["relations.row_writer.partial"].calls, 1,
        "unexpected call count for relations.row_writer.partial"
    );
}
