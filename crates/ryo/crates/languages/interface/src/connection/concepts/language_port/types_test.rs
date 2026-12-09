//! Unit tests for `LanguageNumber` and `LanguageLinkedAdapter` storage.

use super::types::{LanguageLinkedAdapter, LanguageNumber};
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

    let adapter = LanguageLinkedAdapter {
        languages: Languages::default(),
        instruments: Off,
    };
    assert!(
        adapter.languages.0.is_empty(),
        "adapter stores linked languages"
    );
    assert_eq!(format!("{:?}", adapter.instruments), "Off");
}
