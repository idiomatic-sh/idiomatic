//! The `model` service's cases: binary-search lookup of settled sections by heading position.
use super::interface::ModelServicePort;
use super::types::{Scoped, Section, Sections, Up};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::syntax::types::Level;
use crate::fixtures::contract::QuietKit;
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
    super::factory::new(QuietKit).visit_scopes(
        &sections,
        &[],
        &[heading],
        &mut result,
        |result, id, scope| {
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
    assert_eq!(
        crate::domain::relations::collections::relations::fixtures::contract::measured::<
            ryo_language::Scope,
        >(
            concat!(
                env!("CARGO_CRATE_NAME"),
                "::domain::model::service::ModelService.visit_scopes"
            ),
            "scope/input.md",
            include_bytes!("../../../tests/fixtures/relations/scope/input.md")
        ),
        6
    );
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |heading| Ok(subject(heading)));
}

/// Resolve a root, a heading and a missing heading in request order.
fn check(service: &impl ModelServicePort) {
    let root = Position::from(0_u32);
    let heading = Position::from(2_u32);
    let other = Position::from(4_u32);
    let section = Section {
        heading,
        parent: root,
        end: Offset::from(12_u32),
        level: Level(1),
        up: Up::Document,
    };
    let sections = Sections(vec![section]);
    let mut scopes = Vec::new();
    let expected = [
        (root, Scoped::Document),
        (heading, Scoped::Section(section)),
        (other, Scoped::Nothing),
    ];
    assert_ne!(scopes, expected);
    service.visit_scopes(
        &sections,
        &[root],
        &[heading, other],
        &mut scopes,
        |out, id, scope| out.push((id, scope)),
    );
    assert_eq!(scopes, expected);
}
