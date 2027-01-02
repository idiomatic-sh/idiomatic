//! Contract tests for TypeScript IEEE-754 binary64 exactness verification.

use super::factory;
use super::interface::DecodedServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::{Flag, NameText};

type Input = (&'static str, f64);
type Value = Flag;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("exact_decimal_integer_raises"),
        word: Word::Succeeds,
        input: || ("42", 42.0_f64),
        expect: Expect::Value(Flag::Raised),
    },
    Case {
        name: CaseName("inexact_decimal_integer_lowers"),
        word: Word::Succeeds,
        input: || ("9007199254740993", 9007199254740992.0_f64),
        expect: Expect::Value(Flag::Lowered),
    },
    Case {
        name: CaseName("exact_hex_integer_raises"),
        word: Word::Succeeds,
        input: || ("0x1fffffffffffff", 9007199254740991.0_f64),
        expect: Expect::Value(Flag::Raised),
    },
    Case {
        name: CaseName("inexact_hex_integer_lowers"),
        word: Word::Succeeds,
        input: || ("0x20000000000001", 9007199254740992.0_f64),
        expect: Expect::Value(Flag::Lowered),
    },
    Case {
        name: CaseName("exact_octal_and_binary_raise"),
        word: Word::Succeeds,
        input: || ("0b1010", 10.0_f64),
        expect: Expect::Value(Flag::Raised),
    },
];

fn check(service: &impl DecodedServicePort) {
    assert_eq!(
        service.exact_digits(NameText::from("0"), FloatBits::from(0.0_f64.to_le_bytes())),
        Flag::Raised
    );
    assert_eq!(
        service.exact_digits(NameText::from("0o77"), FloatBits::from(63.0_f64.to_le_bytes())),
        Flag::Raised
    );
}

fn subject((written, value): Input) -> Value {
    let service = factory::new(QuietKit);
    service.exact_digits(NameText::from(written), FloatBits::from(value.to_le_bytes()))
}

#[test]
fn succeeds() {
    check(&factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |given| Ok(subject(given)));
}
