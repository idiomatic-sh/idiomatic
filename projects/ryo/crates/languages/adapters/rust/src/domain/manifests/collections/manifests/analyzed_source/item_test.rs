//! The `analyzed_source` reader's decoded rows and partial reports.
use super::item::AnalyzedSourceItem;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::Reading;
use crate::fixtures::project::{RepositoryCase, Wrote};
use ryo_language::Relation;
use ryo_language::connection::errors::ProjectError;

type Input = RepositoryCase;
type Value = Wrote;
type Failure = ProjectError;

/// The expected result of reading just this item from the repository.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reports_all_reachable_files"),
        word: Word::Succeeds,
        input: || RepositoryCase::Linked,
        expect: Expect::Value(Wrote {
            relation: Relation::AnalyzedSource,
            reading: Reading {
                rows: &[
                    &[contract::want_file("a/src/b.rs")],
                    &[contract::want_file("a/src/c.rs")],
                    &[contract::want_file("a/src/lib.rs")],
                ],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("broken_root_has_no_reachable_sources"),
        word: Word::Succeeds,
        input: || RepositoryCase::Broken,
        expect: Expect::Value(Wrote {
            relation: Relation::AnalyzedSource,
            reading: Reading {
                rows: &[],
                causes: &[],
            },
        }),
    },
    Case {
        name: CaseName("reads_the_project_without_the_declared_child"),
        word: Word::Succeeds,
        input: || RepositoryCase::MissingChild,
        expect: Expect::Value(Wrote {
            relation: Relation::AnalyzedSource,
            reading: Reading {
                rows: &[
                    &[contract::want_file("a/src/c.rs")],
                    &[contract::want_file("a/src/lib.rs")],
                ],
                causes: &[
                    "a/src/lib.rs declares module `b` with no source files (in a/src/lib.rs)",
                ],
            },
        }),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    crate::fixtures::project::read_item::<AnalyzedSourceItem, _>(
        &crate::fixtures::project::worker(),
        input,
    )
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
    crate::fixtures::manifest::check(
        &crate::fixtures::project::worker(),
        &AnalyzedSourceItem,
        Relation::AnalyzedSource,
        CASES,
    );
}
