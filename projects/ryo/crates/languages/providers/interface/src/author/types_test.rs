//! Unit tests for shared author value types (`ByteSlice`, `ValidatedSource`, `SourcePath`, `FixedWord`).

use super::concepts::symbol_table::types::SymbolText;
use super::types::{
    ByteSlice, FixedNames, FixedWord, InvalidSequences, InvalidWidth, SourcePath, SourceRun,
    SourceRuns, ValidatedSource, ValidatedSpan,
};
use ryo_relations::table::types::{ByteSpan, NameText, Offset};
use std::borrow::Cow;

#[test]
fn fixed_word_and_source_path_round_trip() {
    assert_eq!(
        u32::from(FixedWord::from(11_u32.to_le_bytes())),
        11_u32,
        "FixedWord little-endian round-trip"
    );
    assert_eq!(
        u32::from(FixedWord::from(42_u32.to_le_bytes())),
        42_u32,
        "FixedWord 42 little-endian round-trip"
    );
    let path = SourcePath::from("src/lib.rs");
    assert_eq!(path.as_ref(), "src/lib.rs");
    assert_eq!(<&str>::from(path), "src/lib.rs");
    let empty = ByteSlice::from(b"".as_slice());
    assert_eq!(<&[u8]>::from(empty), b"".as_slice());
    assert_eq!(empty, ByteSlice::from(b"".as_slice()));
    assert_eq!(FixedNames(Vec::new()).0.len(), 0_usize);
}

#[test]
fn validated_source_slices_valid_utf8_and_reports_invalid_sequences() {
    let raw = b"a\xc3\xa9\xffz";
    let valid = ValidatedSource {
        bytes: raw.as_slice(),
        prefix: "aé",
        recovery: SourceRuns::Owned(vec![SourceRun {
            start: 4_usize,
            text: "z",
        }]),
        widths: Cow::Owned(Vec::new()),
    };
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
            SymbolText::from(ValidatedSpan {
                source: &valid,
                span,
            }),
            expected,
            "span {from}..{to}"
        );
    }

    let borrowed = ByteSlice::from(&valid);
    assert_eq!(<&[u8]>::from(borrowed), raw.as_slice());
    assert_eq!(valid.as_ref().len(), 1_usize);
}

#[test]
fn validated_source_handles_multi_byte_invalid_runs_and_slice_lookups() {
    // 2-byte truncated UTF-8 (\xe2\x82), valid "ok", 3-byte truncated UTF-8 (\xf0\x90\x80), valid "!".
    let raw = b"\xe2\x82ok\xf0\x90\x80!";
    let valid = ValidatedSource {
        bytes: raw.as_slice(),
        prefix: "",
        recovery: SourceRuns::Owned(vec![
            SourceRun {
                start: 2_usize,
                text: "ok",
            },
            SourceRun {
                start: 7_usize,
                text: "!",
            },
        ]),
        widths: Cow::Owned(vec![InvalidWidth(2), InvalidWidth(3)]),
    };
    assert_eq!(<&str>::from(&valid), "");
    let invalid: Vec<_> = InvalidSequences::from(&valid).collect();
    assert_eq!(invalid, vec![0..2, 4..7]);

    let ok_span = ByteSpan {
        start: Offset::from(2_u32),
        end: Offset::from(4_u32),
    };
    assert_eq!(
        SymbolText::from(ValidatedSpan {
            source: &valid,
            span: ok_span,
        }),
        SymbolText::Text(NameText::from("ok"))
    );
    let bang_span = ByteSpan {
        start: Offset::from(7_u32),
        end: Offset::from(8_u32),
    };
    assert_eq!(
        SymbolText::from(ValidatedSpan {
            source: &valid,
            span: bang_span,
        }),
        SymbolText::Text(NameText::from("!"))
    );
}
