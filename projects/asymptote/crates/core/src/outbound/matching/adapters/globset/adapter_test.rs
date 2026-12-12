//! The globset adapter of the matching port runs the contract, caches compiled glob sets within its bound,
//! and refuses a pattern that is no glob without poisoning the cache.

use super::adapter::MatchingGlobsetAdapter;
use super::constants::COMPILED_SETS;
use super::types::CompiledSets;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::matching::errors::MatchingError;
use crate::outbound::matching::fixtures::contract::check;
use crate::outbound::matching::interface::MatchingPort as _;
use asymptote_values::domain::selection::types::{PathMatch, PathPattern};
use asymptote_values::domain::violations::types::RepoPath;

/// Which question is asked.
#[derive(Clone, Copy, Debug)]
enum Question {
    /// The shared port contract.
    Contract,
    /// Repeated matches reuse the cached set and invalid patterns do not poison or pollute it.
    RepeatedAndInvalid,
    /// Distinct pattern sets beyond [`COMPILED_SETS`] keep the cache strictly bounded.
    BoundedCache,
    /// An unclosed character class is refused.
    InvalidPattern(&'static str),
}

type Input = Question;
/// Whether the path matched or the cache property held.
type Value = PathMatch;
type Failure = MatchingError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the_adapter_keeps_the_contract"),
        word: Word::Succeeds,
        input: || Question::Contract,
        expect: Expect::Value(PathMatch::Matched),
    },
    Case {
        name: CaseName("repeated_matches_reuse_compiled_sets_without_invalid_poisoning"),
        word: Word::Succeeds,
        input: || Question::RepeatedAndInvalid,
        expect: Expect::Value(PathMatch::Matched),
    },
    Case {
        name: CaseName("compiled_set_cache_stays_within_its_bound"),
        word: Word::Succeeds,
        input: || Question::BoundedCache,
        expect: Expect::Value(PathMatch::Matched),
    },
    Case {
        name: CaseName("an_unclosed_class_is_no_glob"),
        word: Word::Refuses,
        input: || Question::InvalidPattern("src/[a"),
        expect: Expect::Refusal(|actual| {
            if actual
                == &(MatchingError::Pattern {
                    pattern: "src/[a".into(),
                    reason: "unclosed character class; missing ']'".into(),
                })
            {
                crate::cases::Selection::Matches
            } else {
                crate::cases::Selection::Differs
            }
        }),
    },
];

fn cached_len(sets: &CompiledSets) -> usize {
    sets.0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len()
}

fn subject(question: Input) -> Result<Value, Failure> {
    let adapter = MatchingGlobsetAdapter::default();
    match question {
        Question::Contract => {
            check(&adapter);
            Ok(PathMatch::Matched)
        }
        Question::RepeatedAndInvalid => {
            let patterns = [PathPattern("crates/core/**".into())];
            let hit = RepoPath("crates/core/src/lib.rs".into());
            let miss = RepoPath("crates/values/src/lib.rs".into());
            assert_eq!(
                adapter.matches(&patterns, &hit)?,
                PathMatch::Matched,
                "first call matches"
            );
            assert_eq!(
                cached_len(adapter.compiled()),
                1,
                "compiled set is cached once"
            );
            assert_eq!(
                adapter.matches(&patterns, &hit)?,
                PathMatch::Matched,
                "repeated call reuses cached set for match"
            );
            assert_eq!(
                adapter.matches(&patterns, &miss)?,
                PathMatch::Unmatched,
                "repeated call reuses cached set for miss"
            );
            assert_eq!(
                cached_len(adapter.compiled()),
                1,
                "cache still holds the single compiled set"
            );
            let bad = [PathPattern("src/[a".into())];
            assert!(
                matches!(
                    adapter.matches(&bad, &hit),
                    Err(MatchingError::Pattern { .. })
                ),
                "invalid pattern returns Pattern error"
            );
            assert_eq!(
                cached_len(adapter.compiled()),
                1,
                "invalid pattern is never cached"
            );
            assert_eq!(
                adapter.matches(&patterns, &hit)?,
                PathMatch::Matched,
                "cache remains healthy after an invalid pattern"
            );
            Ok(PathMatch::Matched)
        }
        Question::BoundedCache => {
            let total = COMPILED_SETS + 16;
            for index in 0..total {
                let pattern = [PathPattern(format!("dir_{index}/**").into())];
                let hit = RepoPath(format!("dir_{index}/file.rs").into());
                assert_eq!(
                    adapter.matches(&pattern, &hit)?,
                    PathMatch::Matched,
                    "distinct pattern set matches"
                );
                assert!(
                    cached_len(adapter.compiled()) <= COMPILED_SETS,
                    "compiled set cache never exceeds COMPILED_SETS"
                );
            }
            let final_len = cached_len(adapter.compiled());
            assert!(
                final_len > 0 && final_len <= COMPILED_SETS,
                "cache holds bounded entries after overflow"
            );
            Ok(PathMatch::Matched)
        }
        Question::InvalidPattern(pattern) => {
            // The refusal row's selector checks the error, its pattern and reason included.
            adapter.matches(&[PathPattern(pattern.into())], &RepoPath("src/a".into()))
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}
