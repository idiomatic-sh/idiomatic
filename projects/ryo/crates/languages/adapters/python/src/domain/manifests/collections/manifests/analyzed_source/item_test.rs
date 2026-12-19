//! Unit tests for the `analyzed-source` manifest relation item.
use super::item::AnalyzedSourceItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::project;
use crate::fixtures::project::{IMPORTS, Reading};
use ryo_language::Relation;

/// Repository files fed into the manifest item.
type Input = &'static [(&'static str, &'static str)];
/// Expected rows and causes emitted by `AnalyzedSourceItem`.
type Value = Reading;
/// Infallible test subject.
type Failure = ();

/// Expected rows for `analyzed-source` over the `IMPORTS` repository.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("lists_every_analyzed_python_source_file"),
    word: Word::Succeeds,
    input: || IMPORTS,
    expect: Expect::Value(Reading {
        rows: &[
            "app.py",
            "ns/part.py",
            "packages/lib_one/src/lib_one/__init__.py",
            "packages/lib_one/src/lib_one/workers.py",
            "tools/__init__.py",
            "tools/cli.py",
        ],
        causes: &[],
    }),
}];

/// Runs `AnalyzedSourceItem` over `files`.
fn subject(files: Input) -> Value {
    project::reading::<AnalyzedSourceItem, _>(&crate::fixtures::manifest::worker(), files)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
    crate::fixtures::manifest::check(
        &crate::fixtures::manifest::worker(),
        &AnalyzedSourceItem,
        Relation::AnalyzedSource,
        CASES,
    );
}
