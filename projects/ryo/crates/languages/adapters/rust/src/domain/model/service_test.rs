//! Unit tests for the `model` domain service.

use super::interface::ModelServicePort;
use super::types::ReadIndexes;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// A UTF-8 source with all three newline spellings.
type Input = &'static [u8];
/// The first read, number of retained offsets after reset, and first offset of an empty file.
type Value = ([u32; 4], usize, u32);
/// An unexpected line count.
type Failure = usize;

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("mixed_breaks_and_utf8_are_indexed_in_bytes_then_cleared_for_the_next_file"),
    word: Word::Succeeds,
    input: || "é\r\nx\ry\n".as_bytes(),
    expect: Expect::Value(([0, 4, 6, 8], 0, 0)),
}];

/// Read the index, clear it, and reuse its storage for an empty file.
fn subject(source: Input) -> Result<Value, Failure> {
    let mut indexes = ReadIndexes::default();
    let reader = super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::ShapesService,
    );
    let starts = reader.line_starts(ryo_language::ByteSlice::from(source), &mut indexes);
    let &[initial, after_pair, after_cr, after_lf] = starts else {
        return Err(starts.len());
    };
    let offsets = [initial, after_pair, after_cr, after_lf].map(u32::from);
    reader.clear(&mut indexes);
    let remaining = indexes.line_starts.len();
    let empty = reader.line_starts(ryo_language::ByteSlice::from(&b""[..]), &mut indexes);
    let &[first] = empty else {
        return Err(empty.len());
    };
    Ok((offsets, remaining, u32::from(first)))
}

/// One CRLF sequence represents a single break even across a reset.
fn check(service: &impl ModelServicePort) {
    let mut indexes = ReadIndexes::default();
    let offsets = [
        ryo_language::Offset::from(0_u32),
        ryo_language::Offset::from(4_u32),
    ];
    let bytes = ryo_language::ByteSlice::from(b"ab\r\nc".as_slice());
    assert_eq!(service.line_starts(bytes, &mut indexes), offsets.as_slice());
    let expected = Vec::<ryo_language::Offset>::new();
    assert_ne!(indexes.line_starts, expected);
    service.clear(&mut indexes);
    assert_eq!(indexes.line_starts, expected);
}
#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        ryo_language::ShapesService,
    ));

    run(CASES, Word::Succeeds, subject);
}
