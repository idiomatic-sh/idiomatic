//! The `model` service's cases: binary-search lookup of settled sections by heading position.

use super::super::interface::Model as _;
use super::super::types::{Scoped, Section, Sections, Up};
use super::ModelService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::Level;
use ryo_language::{Offset, Position};

/// Query heading position.
type Input = Position;
/// Optional section end offset in bytes.
type Value = Option<u32>;
/// Infallible unit error type.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("finds_existing_section_by_heading_position"),
        word: Word::Succeeds,
        input: || Position::from(4_u32),
        expect: Expect::Value(Some(20)),
    },
    Case {
        name: CaseName("returns_none_for_non_heading_position"),
        word: Word::Succeeds,
        input: || Position::from(2_u32),
        expect: Expect::Value(None),
    },
];

/// Queries a two-section table for `heading`.
fn subject(heading: Input) -> Value {
    let sections = Sections(vec![
        Section {
            heading: Position::from(1_u32),
            parent: Position::from(0_u32),
            end: Offset::from(10_u32),
            level: Level(1),
            up: Up::Document,
        },
        Section {
            heading: Position::from(4_u32),
            parent: Position::from(0_u32),
            end: Offset::from(20_u32),
            level: Level(1),
            up: Up::Document,
        },
    ]);
    let mut result = Vec::new();
    ModelService::new(&crate::fixtures::contract::QuietKit).visit_scopes(
        &sections,
        &[],
        &[heading],
        |id, scope| {
            assert_eq!(id, heading);
            result.push(match scope {
                Scoped::Section(section) => Some(u32::from(section.end)),
                Scoped::Nothing => None,
                Scoped::Document => Some(0),
            });
        },
    );
    assert_eq!(result.len(), 1);
    result.pop().flatten()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |heading| Ok(subject(heading)));
}
