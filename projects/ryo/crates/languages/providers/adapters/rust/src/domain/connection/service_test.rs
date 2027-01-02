//! Unit tests for `ConnectionService` UTF-8 validation and recovery spans.

use super::factory;
use super::interface::ConnectionServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::{ByteSlice, InvalidSequences};

/// Case selector for source validation tests.
#[derive(Clone, Copy)]
enum Scenario {
    /// Clean ASCII/UTF-8 input produces zero invalid runs.
    ValidUtf8,
    /// Invalid UTF-8 bytes preserve exact multi-byte invalid spans and reuse.
    MalformedUtf8,
}

type Input = Scenario;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("valid_utf8_produces_zero_invalid_runs"),
        word: Word::Succeeds,
        input: || Scenario::ValidUtf8,
        expect: Expect::Value(0_usize),
    },
    Case {
        name: CaseName("malformed_utf8_preserves_invalid_runs"),
        word: Word::Succeeds,
        input: || Scenario::MalformedUtf8,
        expect: Expect::Value(2_usize),
    },
];

fn check(service: &impl ConnectionServicePort) {
    let clean = service.validate_source(ByteSlice::from(b"let x = 1;".as_slice()));
    assert_eq!(<&str>::from(&clean), "let x = 1;");
    assert_eq!(InvalidSequences::from(&clean).count(), 0_usize);

    let raw = b"\xe2\x82ok\xf0\x90\x80!";
    let valid = service.validate_source(ByteSlice::from(raw.as_slice()));
    assert_eq!(
        InvalidSequences::from(&valid).collect::<Vec<_>>(),
        vec![0..2, 4..7]
    );
    let reused = service.validate_source(ByteSlice::from(&valid));
    assert_eq!(
        InvalidSequences::from(&reused).collect::<Vec<_>>(),
        vec![0..2, 4..7]
    );
}

fn subject(scenario: Input) -> Value {
    let service = factory::new(QuietKit);
    match scenario {
        Scenario::ValidUtf8 => {
            let valid = service.validate_source(ByteSlice::from(b"fn main() {}".as_slice()));
            InvalidSequences::from(&valid).count()
        }
        Scenario::MalformedUtf8 => {
            let raw = b"\xe2\x82ok\xf0\x90\x80!";
            let valid = service.validate_source(ByteSlice::from(raw.as_slice()));
            InvalidSequences::from(&valid).count()
        }
    }
}

#[test]
fn succeeds() {
    check(&factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
