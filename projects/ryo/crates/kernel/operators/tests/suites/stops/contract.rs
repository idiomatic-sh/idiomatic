//! A file mismatch can only prove emptiness while the file is open.
use ryo_operators::stops::types::StopAnswer;

#[test]
fn a_closed_stream_bypasses_the_cached_file_mismatch() {
    let mut mismatch = crate::stops::file_equals("other.py");
    let mut matching = crate::stops::file_equals("django/input.py");
    assert_eq!(matching(false), StopAnswer::Proceed);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(true), StopAnswer::Proceed);
}
