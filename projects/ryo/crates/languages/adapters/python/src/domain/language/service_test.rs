//! The `language` service's cases.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

/// A path.
type Input = &'static str;
/// Whether the language reads the file.
type Value = bool;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_module_is_read"),
        word: Word::Succeeds,
        input: || "ci/gates.py",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_stub_is_read"),
        word: Word::Succeeds,
        input: || "typings/app.pyi",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_module_run_without_a_console_is_read"),
        word: Word::Succeeds,
        input: || "tools/app.pyw",
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("a_file_of_another_language_is_declined"),
        word: Word::Succeeds,
        input: || "pyproject.toml",
        expect: Expect::Value(false),
    },
];

fn subject(path: Input) -> Value {
    super::factory::new(QuietKit).recognizes(SourcePath::from(path)) == Recognition::Reads
}

/// A native suffix followed by another extension does not match.
fn check(service: &impl LanguageServicePort) {
    assert_eq!(
        service.recognizes(SourcePath::from("mod.py")),
        Recognition::Reads
    );
    assert_eq!(
        service.recognizes(SourcePath::from("mod.py.bak")),
        Recognition::Declines
    );
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
