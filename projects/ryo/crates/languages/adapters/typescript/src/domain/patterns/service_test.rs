//! Unit cases for `PatternsService`.

use super::interface::PatternsServicePort as _;
use super::types::PatternRole;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::file_view::types::{PatternElementFact, PatternNesting, PatternParentKind};
use crate::domain::syntax::types::PatternNode;
use ryo_language::{ByteSpan, ChildOrdinal, Integer, Offset, Position};

type Input = (PatternParentKind, ChildOrdinal);
type Value = PatternRole;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("non_range_parent_uses_body_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Other, ChildOrdinal::from(0_u32)),
        expect: Expect::Value(PatternRole::Body),
    },
    Case {
        name: CaseName("range_first_child_uses_min_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Range, ChildOrdinal::from(0_u32)),
        expect: Expect::Value(PatternRole::Min),
    },
    Case {
        name: CaseName("range_second_child_uses_max_role"),
        word: Word::Succeeds,
        input: || (PatternParentKind::Range, ChildOrdinal::from(1_u32)),
        expect: Expect::Value(PatternRole::Max),
    },
];

fn subject((parent_kind, ordinal): (PatternParentKind, ChildOrdinal)) -> PatternRole {
    let element = PatternElementFact {
        id: Position::from(10_u32),
        carrier: Position::from(0_u32),
        parent: Position::from(9_u32),
        kind: PatternNode::Character,
        span: ByteSpan {
            start: Offset::from(1_u32),
            end: Offset::from(2_u32),
        },
        value: Integer::from(97_i64),
        ordinal,
        nesting: PatternNesting::Nested,
        parent_kind,
    };
    reader().role(&element)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Construct the reader with its production dependencies.
fn reader() -> impl super::interface::PatternsServicePort {
    let instruments = crate::fixtures::contract::QuietKit;
    let views = crate::domain::file_view::factory::new(instruments);
    let syntax = crate::domain::syntax_reading::factory::new(instruments, views.clone());
    super::factory::new(instruments, views, syntax)
}
