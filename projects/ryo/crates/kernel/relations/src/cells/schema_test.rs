//! Display formatting proof for scalar cell values.

use super::types::{Flag, Integer};

#[test]
fn formats_flag_and_integer_cells() {
    assert_eq!(Integer::from(-42_i64).to_string(), "-42");
    assert_eq!(Flag::Raised.to_string(), "true");
    assert_eq!(Flag::Lowered.to_string(), "false");
}
