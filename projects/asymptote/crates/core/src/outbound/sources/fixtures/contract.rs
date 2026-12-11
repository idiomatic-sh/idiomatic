//! What every `sources` adapter must pass: a file beneath the root is read, stat'd, digested, and
//! located inside it, while lexical escapes, absolute paths, and escaping links (including broken
//! ones) are refused by `read`, reported absent by `stats` and `digests`, and located outside by
//! `locate`.

// Error locations are contractual; diagnostic wording belongs to each implementation.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::sources::errors::SourcesError;
use crate::outbound::sources::interface::SourcesPort;
use asymptote_values::domain::reports::constants::ABSENT;
use asymptote_values::domain::reports::types::{Digest, FileStat, FileState};
use asymptote_values::domain::violations::types::{Located, RepoPath};

/// The path read.
type Input = &'static str;
/// Its text.
type Value = std::borrow::Cow<'static, str>;
/// The sources' error, which a refusal row expects by its path.
type Failure = SourcesError;

/// The contract's rows: every implementation runs them, over a root holding `src/a.rs` with the
/// text `fn a() {}`, a sibling file outside it at `../secret`, an escaping link `out`, and a
/// broken escaping link `broken_out`.
pub const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a_file_beneath_the_root_is_read"),
        word: Word::Succeeds,
        input: || "src/a.rs",
        expect: Expect::Value(std::borrow::Cow::Borrowed("fn a() {}")),
    },
    Case {
        name: CaseName("a_path_out_of_the_root_is_refused"),
        word: Word::Refuses,
        input: || "../secret",
        expect: Expect::Refusal(|actual| {
            if actual
                == &(SourcesError::Outside {
                    path: "../secret".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("an_absolute_path_is_refused"),
        word: Word::Refuses,
        input: || "/etc/hosts",
        expect: Expect::Refusal(|actual| {
            if actual
                == &(SourcesError::Outside {
                    path: "/etc/hosts".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_link_out_of_the_root_is_refused"),
        word: Word::Refuses,
        input: || "out",
        expect: Expect::Refusal(|actual| {
            if actual == &(SourcesError::Outside { path: "out".into() }) {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_broken_link_out_of_the_root_is_refused"),
        word: Word::Refuses,
        input: || "broken_out",
        expect: Expect::Refusal(|actual| {
            if actual
                == &(SourcesError::Outside {
                    path: "broken_out".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
    Case {
        name: CaseName("a_missing_file_is_unreadable"),
        word: Word::Fails,
        input: || "src/missing.rs",
        expect: Expect::Refusal(|error| {
            if matches!(error, SourcesError::Unreadable {path,reason} if path == "src/missing.rs" && !reason.is_empty())
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
];

/// Runs the contract's rows against one implementation, over the product it is bound to.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub fn check(adapter: &impl SourcesPort) {
    let subject = |path: Input| -> Result<String, Failure> {
        Ok(adapter.read(&RepoPath(path.into()))?.0.trim().to_owned())
    };
    run(CASES, Word::Succeeds, |input| {
        subject(input).map(std::borrow::Cow::Owned)
    });
    run(CASES, Word::Refuses, |input| {
        subject(input).map(std::borrow::Cow::Owned)
    });
    run(CASES, Word::Fails, |input| {
        subject(input).map(std::borrow::Cow::Owned)
    });
    let paths = [
        RepoPath("src/a.rs".into()),
        RepoPath("src/missing.rs".into()),
        RepoPath("../secret".into()),
        RepoPath("/etc/hosts".into()),
        RepoPath("out".into()),
        RepoPath("broken_out".into()),
    ];
    let stats = adapter.stats(&paths);
    assert!(
        matches!(
            stats.files.as_slice(),
            [
                FileStat {
                    state: FileState::Present { .. },
                    ..
                },
                absent @ ..
            ] if absent.len() == 5
                && absent
                    .iter()
                    .all(|entry| entry.state == FileState::Absent)
        ),
        "a present file has a size and a time; missing and outside paths are absent"
    );
    let absent_digest = Digest(ABSENT.into());
    let digests = adapter.digests(&paths).0;
    assert!(
        matches!(
            digests.as_slice(),
            [present, rest @ ..]
                if present.digest != absent_digest
                    && rest.len() == 5
                    && rest.iter().all(|entry| entry.digest == absent_digest)
        ),
        "a present file has a non-absent digest; missing and outside paths yield the absent digest"
    );
    assert_eq!(
        adapter.locate(&RepoPath("src/a.rs".into())),
        Located::Inside,
        "a file beneath the root is located inside it"
    );
    assert_eq!(
        adapter.locate(&RepoPath("src/missing.rs".into())),
        Located::Inside,
        "a missing file beneath the root is located inside it"
    );
    for outside in [
        "../secret",
        "../../outside/new.rs",
        "/etc/hosts",
        "out",
        "broken_out",
    ] {
        assert!(
            matches!(
                adapter.locate(&RepoPath(outside.into())),
                Located::Outside(_)
            ),
            "path `{outside}` must be located outside the root"
        );
    }
}
