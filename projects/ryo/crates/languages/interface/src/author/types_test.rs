//! Unit tests for shared author value types (`ByteSlice`, `ValidatedSource`, `SourcePath`, `FixedWord`).

use super::concepts::symbol_table::types::SymbolText;
use super::types::{ByteSlice, FixedWord, InvalidSequences, SourcePath, ValidatedSource};
use ryo_table::table::types::{ByteSpan, NameText, Offset};

#[test]
fn fixed_word_and_source_path_round_trip() {
    assert_eq!(
        u32::from(FixedWord::from_le_bytes(11_u32.to_le_bytes())),
        11_u32,
        "FixedWord little-endian round-trip"
    );
    let path = SourcePath::from("src/lib.rs");
    assert_eq!(path.as_ref(), "src/lib.rs");
    assert_eq!(<&str>::from(path), "src/lib.rs");
    assert_eq!(<&[u8]>::from(ByteSlice::EMPTY), &[][..]);
}

#[test]
fn validated_source_slices_valid_utf8_and_reports_invalid_sequences() {
    let raw = b"a\xc3\xa9\xffz";
    let valid = ValidatedSource::from(ByteSlice::from(raw.as_slice()));
    assert_eq!(<&str>::from(&valid), "aé");
    let invalid: Vec<_> = InvalidSequences::from(&valid).collect();
    assert_eq!(invalid, vec![3..4]);

    for (from, to, expected) in [
        (0_u32, 3_u32, SymbolText::Text(NameText::from("aé"))),
        (1, 3, SymbolText::Text(NameText::from("é"))),
        (0, 2, SymbolText::NotUtf8),
        (0, 4, SymbolText::NotUtf8),
        (4, 5, SymbolText::Text(NameText::from("z"))),
        (4, 4, SymbolText::Text(NameText::from(""))),
        (3, 1, SymbolText::NoBytes),
        (4, 6, SymbolText::NoBytes),
    ] {
        let span = ByteSpan {
            start: Offset::from(from),
            end: Offset::from(to),
        };
        assert_eq!(
            SymbolText::from((&valid, span)),
            expected,
            "span {from}..{to}"
        );
    }

    let borrowed = ByteSlice::from(&valid);
    let reused = ValidatedSource::from(borrowed);
    assert_eq!(<&str>::from(&reused), <&str>::from(&valid));
    assert_eq!(reused.as_ref(), valid.as_ref());
    assert_eq!(InvalidSequences::from(&reused).collect::<Vec<_>>(), invalid);
}
