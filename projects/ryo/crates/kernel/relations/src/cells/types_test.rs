//! Representation boundaries used by the scalar cell types.

use super::types::{Flag, Integer};

#[test]
fn integer_and_flag_preserve_full_width_and_display() {
    assert_eq!(i64::from(Integer::from(i64::MIN)), i64::MIN);
    assert_eq!(i64::from(Integer::from(i64::MAX)), i64::MAX);
    assert_eq!(Integer::from(-42_i64).to_string(), "-42");
    assert_eq!(Flag::Raised.to_string(), "true");
    assert_eq!(Flag::Lowered.to_string(), "false");
}
