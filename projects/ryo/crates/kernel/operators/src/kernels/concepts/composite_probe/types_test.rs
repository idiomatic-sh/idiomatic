//! Projection copies preserve their cursor loans.
use super::types::CompositeProbeReader;
#[test]
fn copying_the_projection_never_copies_its_columns() {
    struct NonCopy;
    let keys = [NonCopy];
    let policy = NonCopy;
    let reader = CompositeProbeReader::from((&policy, keys.as_slice(), keys.as_slice()));
    let copy = reader;
    let (_, left, right) = reader.0;
    let (_, copied_left, copied_right) = copy.0;
    assert!(std::ptr::eq(left, copied_left));
    assert!(std::ptr::eq(right, copied_right));
}
