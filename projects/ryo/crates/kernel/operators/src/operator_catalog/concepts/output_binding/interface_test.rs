//! Bind the same loans for tests that receive an opaque worker.
use super::interface::OutputBindingServicePort;
use instrumentation::recording::Recorder;

/// Open a measured loan from an opaque worker in kernel tests.
pub(crate) fn open<Worker, Io>(worker: &Worker, io: Io) -> Worker::Output<'_, Io>
where
    Worker: OutputBindingServicePort,
{
    Worker::Output::from((worker.output_policy(), io))
}

#[test]
fn outputs_retain_the_selected_worker_and_destination() {
    let first = Recorder::default();
    let second = Recorder::default();
    let mut left = Vec::new();
    let mut right = Vec::new();
    let one = open(&first, &mut left);
    let two = open(&second, &mut right);
    assert!(std::ptr::eq(one.0, &raw const first));
    assert!(std::ptr::eq(two.0, &raw const second));
    two.1.push(21_u32);
    one.1.push(13_u32);
    assert_eq!(left, [13_u32]);
    assert_eq!(right, [21_u32]);
}
