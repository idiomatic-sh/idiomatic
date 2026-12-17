//! The `source_dependency` item's cases, every row in full: each import that names a module a file of the repository is, and why the
//! relation is read in part.
use super::item::SourceDependencyItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::project;
use crate::fixtures::project::{Reading, WORKSPACE};
use ryo_language::Relation;

/// The manifests and files of a repository: each file with its path and its text.
type Input = &'static [(&'static str, &'static str)];
/// What the item writes for it: every row, every column shown, and why it reads the relation only in part.
type Value = Reading;
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_import_links_the_local_module_with_its_written_spelling"),
        word: Word::Succeeds,
        input: || &[("app.py", "import local\n"), ("local.py", "answer = 42\n")],
        expect: Expect::Value(Reading {
            rows: &["app.py > local.py at 7..12 as \"local\""],
            causes: &[],
        }),
    },
    Case {
        name: CaseName("an_import_of_a_missing_local_module_reports_only_the_importing_file"),
        word: Word::Succeeds,
        input: || &[("a/__init__.py", ""), ("app.py", "import a.missing\n")],
        expect: Expect::Value(Reading {
            rows: &[],
            causes: &["`a.missing` names a module of the repository that no file is (file 1)"],
        }),
    },
    Case {
        name: CaseName("a_repository_whose_files_import_nothing_has_no_row"),
        word: Word::Succeeds,
        input: || WORKSPACE,
        expect: Expect::Value(Reading {
            rows: &[],
            causes: &[],
        }),
    },
];

fn subject(files: Input) -> Value {
    project::reading::<SourceDependencyItem, _>(&crate::fixtures::manifest::worker(), files)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &SourceDependencyItem,
        Relation::SourceDependency,
        CASES,
    );
}
