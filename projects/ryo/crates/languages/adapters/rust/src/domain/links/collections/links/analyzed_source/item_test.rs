//! The `analyzed_source` reader's decoded rows and partial reports.

use super::item::AnalyzedSourceItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{Reading, want_file};
use crate::fixtures::project::{RepositoryCase, Wrote, read_item};

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ryo_language::ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reports_all_reachable_files"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(Wrote {
            relation: ryo_language::Relation::AnalyzedSource,
            reading: Reading {
                rows: &[
                    &[want_file("a/src/b.rs")],
                    &[want_file("a/src/c.rs")],
                    &[want_file("a/src/lib.rs")],
                ],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("reads_the_project_without_the_declared_child"),
        word: Word::Succeeds,
        input: || RepositoryCase::MissingChild,
        expect: Expect::Value(Wrote {
            relation: ryo_language::Relation::AnalyzedSource,
            reading: Reading {
                rows: &[&[want_file("a/src/c.rs")], &[want_file("a/src/lib.rs")]],
                causes: &[
                    "a/src/lib.rs declares module `b` with no source files (in a/src/lib.rs)",
                ],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    read_item::<AnalyzedSourceItem<crate::CargoRows<crate::fixtures::contract::QuietKit>>>(input)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
    crate::fixtures::project::check_links(
        &AnalyzedSourceItem::<crate::CargoRows<crate::fixtures::contract::QuietKit>>(
            core::marker::PhantomData,
        ),
        CASES,
    );
}
