//! The runner must compare complete answers, including error payloads.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

type Input = u8;
type Value = u8;
type Failure = u8;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a successful call returns the completed count"),
        word: Word::Succeeds,
        input: || 0,
        expect: Expect::Value(|| 2),
    },
    Case {
        name: CaseName("a collaborator fails with a specific code"),
        word: Word::Fails,
        input: || 7,
        expect: Expect::Error(|| 7),
    },
    Case {
        name: CaseName("a weaker implementation loses the rejection code"),
        word: Word::Rejects,
        input: || 13,
        expect: Expect::Error(|| 13),
    },
];

fn subject(status: Input) -> Result<Value, Failure> {
    match status {
        0 => Ok(2),
        code => Err(code),
    }
}

fn check_mismatch(word: Word, answer: Result<Value, Failure>, label: &str) {
    let failure = std::panic::catch_unwind(|| cases::run(CASES, word, |_| answer))
        .expect_err("a wrong value or code must fail the case");
    let message = failure
        .downcast_ref::<String>()
        .expect("runner failure identifies the row");
    assert!(message.contains(label));
    assert!(message.contains(&format!("answered {answer:?}")));
}

#[test]
fn succeeds() {
    check_mismatch(
        Word::Succeeds,
        Ok(1),
        "a successful call returns the completed count",
    );
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn fails() {
    check_mismatch(
        Word::Fails,
        Err(0),
        "a collaborator fails with a specific code",
    );
    cases::run(CASES, Word::Fails, subject);
}

#[test]
fn rejects() {
    check_mismatch(
        Word::Rejects,
        Err(0),
        "a weaker implementation loses the rejection code",
    );
    cases::run(CASES, Word::Rejects, subject);
}
