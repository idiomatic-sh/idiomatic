//! The `qualification` service's cases: the builtin catalog answers for builtins only.

use super::interface::QualificationServicePort;
use super::types::Builtin;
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
    let mut entries = Vec::<Builtin>::new();
    super::factory::new(
        super::constants::BUILTINS,
        crate::fixtures::contract::QuietKit,
    )
    .builtin_rows(&mut entries);
    entries
        .iter()
        .any(|entry| entry.name == NameText::from(name))
}

/// All public builtin names in declaration order.
#[derive(Default, Debug, PartialEq, Eq)]
struct Catalog(Vec<&'static str>);

impl Extend<Builtin> for Catalog {
    fn extend<T>(&mut self, iter: T)
    where
        T: IntoIterator<Item = Builtin>,
    {
        self.0
            .extend(iter.into_iter().map(|builtin| <&str>::from(builtin.name)));
    }
}

fn check(service: &impl QualificationServicePort) {
    let expected = Catalog(
        include_str!("../../../tests/fixtures/standard/builtin_names.txt")
            .lines()
            .collect(),
    );
    let mut output = Catalog::default();
    assert_ne!(output, expected);
    service.builtin_rows(&mut output);
    assert_eq!(output, expected);
    let mut builtins = Vec::<Builtin>::new();
    service.builtin_rows(&mut builtins);
    for (name, minor) in [("exec", 0_i64), ("breakpoint", 7), ("aiter", 10)] {
        let version = super::types::Version {
            major: ryo_language::integer_from_le_bytes(3_i64.to_le_bytes()),
            minor: ryo_language::integer_from_le_bytes(minor.to_le_bytes()),
        };
        assert_eq!(
            builtins
                .iter()
                .find(|entry| entry.name == NameText::from(name))
                .map(|entry| entry.since),
            Some(version)
        );
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        super::constants::BUILTINS,
        crate::fixtures::contract::QuietKit,
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
