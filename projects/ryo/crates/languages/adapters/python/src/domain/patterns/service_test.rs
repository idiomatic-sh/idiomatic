//! The `patterns` service's cases: the globs a workspace names its member directories with.
use super::interface::PatternsServicePort;
use super::types::{PackageMembership, WorkspaceEntry};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::patterns::types::{Directory, Matching, Pattern};
use crate::fixtures::contract::QuietKit;

/// What a row asks: whether the directory, the second text, is named by the pattern, the first.
type Input = (&'static str, &'static str);
/// The answer: `yes` or `no`.
type Value = &'static str;
/// The service refuses nothing.
type Failure = ();

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_star_is_a_run_of_characters_inside_one_part"),
        word: Word::Succeeds,
        input: || ("packages/*", "packages/a"),
        expect: Expect::Value("yes"),
    },
    Case {
        name: CaseName("a_star_does_not_cross_a_separator"),
        word: Word::Succeeds,
        input: || ("packages/*", "packages/a/b"),
        expect: Expect::Value("no"),
    },
    Case {
        name: CaseName("two_stars_are_any_number_of_parts"),
        word: Word::Succeeds,
        input: || ("libs/**", "libs/a/b"),
        expect: Expect::Value("yes"),
    },
    Case {
        name: CaseName("a_question_mark_is_one_character"),
        word: Word::Succeeds,
        input: || ("pkg-?", "pkg-1"),
        expect: Expect::Value("yes"),
    },
];

/// Whether the row's pattern names its directory.
fn subject((pattern, directory): Input) -> Value {
    match super::factory::new(QuietKit)
        .matches_directory(&Pattern(pattern.into()), Directory(directory))
    {
        Matching::Matches => "yes",
        Matching::Differs => "no",
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

fn check(service: &impl PatternsServicePort) {
    let members = [Pattern("libs/*".into())];
    let excludes = [Pattern("libs/test".into())];
    let candidates: [WorkspaceEntry<'_, u32>; 4] = [
        WorkspaceEntry {
            manifest: &1,
            directory: Directory("src"),
            members: &members,
            excludes: &excludes,
        },
        WorkspaceEntry {
            manifest: &2,
            directory: Directory("src/libs/a"),
            members: &[],
            excludes: &[],
        },
        WorkspaceEntry {
            manifest: &3,
            directory: Directory("src/libs/test"),
            members: &[],
            excludes: &[],
        },
        WorkspaceEntry {
            manifest: &4,
            directory: Directory("libs/b"),
            members: &[],
            excludes: &[],
        },
    ];
    assert_eq!(
        service.matches_directory(&Pattern("libs/*".into()), Directory("libs/a")),
        Matching::Matches
    );
    assert_eq!(
        service.matches_directory(&Pattern("libs/*".into()), Directory("libs/a/b")),
        Matching::Differs
    );
    assert_eq!(
        service.members_of(candidates.into_iter()).0,
        vec![PackageMembership {
            workspace: 1,
            package: 2
        }]
    );
}
