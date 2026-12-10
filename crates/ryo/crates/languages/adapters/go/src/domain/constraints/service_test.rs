//! Tests for `ConstraintsService`.

use super::interface::Constraints as _;
use super::service::ConstraintsService;
use super::types::{At, Constraint, ConstraintBytes};
use crate::cases::{Case, CaseName, Expect, Word, run};

type Input = (&'static [u8], usize);
type Value = Constraint;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("recognizes_go_build_in_header"),
        word: Word::Succeeds,
        input: || (b"//go:build linux\npackage p\n", 0),
        expect: Expect::Value(Constraint::GoBuild),
    },
    Case {
        name: CaseName("recognizes_plus_build_before_blank_line"),
        word: Word::Succeeds,
        input: || (b"// +build linux\n\npackage p\n", 0),
        expect: Expect::Value(Constraint::PlusBuild),
    },
    Case {
        name: CaseName("ignores_plus_build_without_following_blank_line"),
        word: Word::Succeeds,
        input: || (b"// +build linux\npackage p\n", 0),
        expect: Expect::Value(Constraint::Other),
    },
];

fn subject((bytes, at): Input) -> Value {
    ConstraintsService.constraint(ConstraintBytes(bytes), At(at))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
