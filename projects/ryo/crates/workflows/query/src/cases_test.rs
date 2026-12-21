//! Proofs for the crate's case runner and mounted crate-local unit-test support modules.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};

#[path = "../tests/support/catalog/factory.rs"]
pub(crate) mod catalog;
#[path = "../tests/support/cross_file_parts/factory.rs"]
pub(crate) mod cross_file_parts;
#[path = "../tests/support/engine/factory.rs"]
pub(crate) mod engine;
#[path = "../tests/support/full_stack/fake.rs"]
pub(crate) mod full_stack;
#[path = "../tests/support/language/fake.rs"]
pub(crate) mod language;
#[path = "../tests/support/loader/factory.rs"]
pub(crate) mod loader;
#[path = "../tests/support/pack_cache/factory.rs"]
pub(crate) mod pack_cache;
#[path = "../tests/support/plan/factory.rs"]
pub(crate) mod plan;
#[path = "../tests/support/route/factory.rs"]
pub(crate) mod route;
#[path = "../tests/support/scan_engine/factory.rs"]
pub(crate) mod scan_engine;
#[path = "../tests/support/scheduled_corpus/fake.rs"]
pub(crate) mod scheduled_corpus;
#[path = "../tests/support/snapshots/factory.rs"]
pub(crate) mod snapshots;
#[cfg(test)]
#[path = "../tests/support/tables/fake.rs"]
pub(crate) mod tables;
#[path = "../tests/support/visit/factory.rs"]
pub(crate) mod visit;

/// Status code input for the case-runner self-test.
type Input = u8;
/// Output value for the case-runner self-test.
type Value = u8;
/// Error payload for the case-runner self-test.
type Failure = u8;

/// Synthetic cases proving `cases::run` checks full value and error equality.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a successful call returns the completed count"),
        word: Word::Succeeds,
        input: || 0_u8,
        expect: Expect::Value(|| 2_u8),
    },
    Case {
        name: CaseName("a collaborator fails with a specific code"),
        word: Word::Fails,
        input: || 7_u8,
        expect: Expect::Error(|| 7_u8),
    },
    Case {
        name: CaseName("a weaker implementation loses the rejection code"),
        word: Word::Rejects,
        input: || 13_u8,
        expect: Expect::Error(|| 13_u8),
    },
];

/// Subject matching the synthetic `CASES` table.
fn subject(status: Input) -> Result<Value, Failure> {
    match status {
        0_u8 => Ok(2_u8),
        code => Err(code),
    }
}

/// Asserts that `cases::run` panics with the failing row label when the answer differs.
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
        Ok(1_u8),
        "a successful call returns the completed count",
    );
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn fails() {
    check_mismatch(
        Word::Fails,
        Err(0_u8),
        "a collaborator fails with a specific code",
    );
    cases::run(CASES, Word::Fails, subject);
}

#[test]
fn rejects() {
    check_mismatch(
        Word::Rejects,
        Err(0_u8),
        "a weaker implementation loses the rejection code",
    );
    cases::run(CASES, Word::Rejects, subject);
}

/// `SplitMix64` stream for reproducible fault positions and Fisher-Yates permutations.
pub(crate) struct SplitMix64(pub(crate) u64);

impl SplitMix64 {
    pub(crate) fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        word ^ (word >> 31)
    }

    pub(crate) fn index(&mut self, len: usize) -> usize {
        usize::try_from(self.draw() % u64::try_from(len).expect("length fits u64"))
            .expect("index bounded by length")
    }

    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for end in (1..items.len()).rev() {
            items.swap(end, self.index(end + 1));
        }
    }
}
