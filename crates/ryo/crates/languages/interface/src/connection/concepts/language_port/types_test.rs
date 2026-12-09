//! Unit tests for `LanguageNumber` and `LanguageLinkedAdapter` storage helpers.

use super::types::{LanguageNumber, adapter_instruments, adapter_languages, make_adapter};
use crate::connection::concepts::languages::types::Languages;
use instrumentation::Off;

#[test]
fn language_number_and_adapter_storage_round_trip() {
    let decoded = LanguageNumber::from_le_bytes(7_u32.to_le_bytes());
    assert_eq!(u32::from(decoded), 7_u32, "from_le_bytes decodes index");
    assert_eq!(
        LanguageNumber::from(7_u32),
        decoded,
        "From<u32> matches from_le_bytes"
    );

    let adapter = make_adapter(Languages::default(), Off);
    assert!(
        adapter_languages(&adapter).0.is_empty(),
        "adapter borrows languages"
    );
    let _instruments: &Off = adapter_instruments(&adapter);
}
