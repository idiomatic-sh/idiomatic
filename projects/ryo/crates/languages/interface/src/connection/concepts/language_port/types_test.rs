//! Unit tests for `LanguageNumber`.

use super::types::LanguageNumber;

#[test]
fn language_number_round_trips() {
    let decoded = LanguageNumber::from_le_bytes(7_u32.to_le_bytes());
    assert_eq!(u32::from(decoded), 7_u32, "from_le_bytes decodes index");
    assert_eq!(
        LanguageNumber::from(7_u32),
        decoded,
        "From<u32> matches from_le_bytes"
    );
}
