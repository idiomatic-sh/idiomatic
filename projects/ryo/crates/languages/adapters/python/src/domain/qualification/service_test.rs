//! The `qualification` service's cases: the builtin catalog answers for builtins only.

use super::interface::Qualification as _;
use super::service::QualificationService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::NameText;

/// A name.
type Input = &'static str;
/// Whether the catalog knows it.
type Value = bool;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_builtin_is_in_the_catalog"),
        word: Word::Succeeds,
        input: || "exec",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("another_name_is_not"),
        word: Word::Succeeds,
        input: || "not_a_builtin_name",
        expect: Expect::Value(false),
    },
];

fn subject(name: Input) -> bool {
    QualificationService
        .builtin_named(NameText::from(name))
        .is_some()
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// All public builtin names in declaration order.
#[derive(Default, Debug, PartialEq, Eq)]
struct Catalog(Vec<&'static str>);

impl super::interface::BuiltinRows for Catalog {
    fn write(&mut self, builtin: super::types::Builtin) {
        self.0.push(<&str>::from(builtin.name));
    }
}

fn check(service: &impl super::interface::BuiltinWriterServicePort) {
    let expected = Catalog(
        include_str!("../../../tests/fixtures/standard/builtin_names.txt")
            .lines()
            .collect(),
    );
    let mut output = Catalog::default();
    assert_ne!(output, expected);
    service.builtin_rows(&mut output);
    assert_eq!(output, expected);
}

#[test]
fn catalog() {
    check(&super::factory::new(
        QualificationService,
        crate::fixtures::contract::QuietKit,
    ));
}
