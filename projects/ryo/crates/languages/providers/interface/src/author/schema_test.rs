//! Unit tests for author schema conversions (`ValidatedSource`, `InvalidSequences`, `SymbolText`).

use super::concepts::symbol_table::types::SymbolText;
use super::types::{ByteSlice, FixedWord, InvalidSequences, ValidatedSpan};
use crate::connection::interface::ConnectionServicePort;
use instrumentation::Off;
use ryo_relations::table::types::{ByteSpan, NameText, Offset};

#[test]
fn author_schema_conversions_validate_utf8_and_fixed_word_bytes() {
    assert_eq!(u32::from(FixedWord::from(7_u32.to_le_bytes())), 7_u32);
    let raw = b"ok\xff!";
    let connection = crate::factory::new(Off);
    let valid = connection.validate_source(ByteSlice::from(raw.as_slice()));
    assert_eq!(<&str>::from(&valid), "ok");
    let invalid: Vec<_> = InvalidSequences::from(&valid).collect();
    assert_eq!(invalid, vec![2..3]);
    let bang = ByteSpan {
        start: Offset::from(3_u32),
        end: Offset::from(4_u32),
    };
    assert_eq!(
        SymbolText::from(ValidatedSpan {
            source: &valid,
            span: bang,
        }),
        SymbolText::Text(NameText::from("!"))
    );
}
