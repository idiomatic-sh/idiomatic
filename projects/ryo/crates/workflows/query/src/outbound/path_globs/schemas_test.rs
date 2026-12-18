//! What the schemas of this port accept and refuse, one row of `CASES` for each input.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::outbound::path_globs::errors::PathGlobsError;
use crate::outbound::path_globs::types::{Glob, GlobSchema};

/// Input pattern string converted into [`GlobSchema`].
type Input = &'static str;

/// Validated glob pattern spelling returned for accepted inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AcceptedGlob {
    /// Recursive wildcard glob pattern.
    Recursive,
    /// Brace-alternated text glob pattern.
    BraceAlternation,
}

/// Refusal classification returned for malformed inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefusedGlob {
    /// Rejected with `PathGlobsError::BadGlob` naming the offending pattern.
    BadGlobNamed,
}

/// Accepted glob summary compared by equality in `CASES`.
type Value = AcceptedGlob;

/// Refused glob summary compared by equality in `CASES`.
type Failure = RefusedGlob;

/// The rows of this port's cases: valid glob patterns and malformed patterns.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("recursive_wildcard_glob_succeeds"),
        word: Word::Succeeds,
        input: || "src/**/*.txt",
        expect: Expect::Value(|| AcceptedGlob::Recursive),
    },
    Case {
        name: CaseName("brace_alternation_glob_succeeds"),
        word: Word::Succeeds,
        input: || "{src,tests}/*.txt",
        expect: Expect::Value(|| AcceptedGlob::BraceAlternation),
    },
    Case {
        name: CaseName("unclosed_character_class_refused"),
        word: Word::Refuses,
        input: || "[unclosed",
        expect: Expect::Error(|| RefusedGlob::BadGlobNamed),
    },
    Case {
        name: CaseName("unclosed_brace_group_refused"),
        word: Word::Refuses,
        input: || "{a,b",
        expect: Expect::Error(|| RefusedGlob::BadGlobNamed),
    },
    Case {
        name: CaseName("inverted_character_range_refused"),
        word: Word::Refuses,
        input: || "src/[z-a].txt",
        expect: Expect::Error(|| RefusedGlob::BadGlobNamed),
    },
];

/// Converts one glob pattern string through `TryFrom<GlobSchema> for Glob`.
fn subject(input: Input) -> Result<Value, Failure> {
    match Glob::try_from(GlobSchema::from(String::from(input))) {
        Ok(glob) => {
            assert_eq!(glob.as_ref(), input);
            assert_eq!(glob.to_string(), input);
            if input == "src/**/*.txt" {
                Ok(AcceptedGlob::Recursive)
            } else {
                Ok(AcceptedGlob::BraceAlternation)
            }
        }
        Err(PathGlobsError::BadGlob { glob, reason }) => {
            assert_eq!(glob.as_ref(), input);
            assert_ne!(reason.as_ref(), "");
            Err(RefusedGlob::BadGlobNamed)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
