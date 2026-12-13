//! Unit tests for the `model` domain service.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::ReadIndexes;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::inbound::use_cases::walk::use_case::ResetTables as _;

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
    let reader = ModelService::new(crate::fixtures::contract::QuietKit);
    let starts = reader.line_starts(ryo_language::ByteSlice::from(source), &mut indexes);
    let &[initial, after_pair, after_cr, after_lf] = starts else {
        return Err(starts.len());
    };
    let offsets = [initial, after_pair, after_cr, after_lf].map(u32::from);
    crate::composition::ScratchReset::default().clear_model(&mut indexes);
    let remaining = indexes.line_starts.len();
    let empty = reader.line_starts(ryo_language::ByteSlice::from(&b""[..]), &mut indexes);
    let &[first] = empty else {
        return Err(empty.len());
    };
    Ok((offsets, remaining, u32::from(first)))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
