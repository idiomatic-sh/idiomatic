//! Composition tests for `store_skip` (all 8 path normalization cases) and unidentified-build
//! cache error semantics.

use super::composition::{build_at_with_build, store_skip};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::types::LanguageRegistrations;
use crate::resources::query::run::types::{Linter, WorkerPool};
use instrumentation::Off as InstrumentsOff;
use ryo_language::{GivenProjectInventory, ProjectSearchScope};
use ryo_query::outbound::cache::types::{CacheBuild, CacheFailure, Kept};
use ryo_query::{
    CacheError, CachePort as _, ClosedInventory, Corpus, CorpusListing, ProjectAuthorityInputs,
    QueryReport, QueryRequest, RepositorySource, SourceLanguage,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Input for one composition test row.
#[derive(Clone, Debug)]
enum CompositionInput {
    /// Pair `(store, root)` for `store_skip`.
    StoreSkip {
        /// Store directory path.
        store: PathBuf,
        /// Repository root path.
        root: PathBuf,
    },
    /// Unidentified build identity passed into `build_at_with_build` and `Linter::new`.
    UnidentifiedBuild,
}

/// Output observed by one composition test row.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CompositionOutcome {
    /// Computed skip path (or `None` when not beneath root).
    Skip(Option<&'static str>),
    /// Direct `CachePort::{read, keep}` returned `Unidentified` with original reason, empty batch
    /// bypassed the pipeline, and runnable requests degraded gracefully without panicking.
    UnidentifiedBehavior {
        /// `CachePort::read()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        read_unidentified: bool,
        /// `CachePort::keep()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        keep_unidentified: bool,
        /// Empty batch answer length.
        empty_len: usize,
        /// Two runnable empty-rule requests completed cleanly via cache-miss degradation.
        both_completed: bool,
    },
}

/// Input type alias matching the `composition-test` template.
type Input = CompositionInput;
/// Output value type alias matching the `composition-test` template.
type Value = CompositionOutcome;
/// Failure type alias matching the `composition-test` template.
type Failure = &'static str;

/// Rows proving all 8 `store_skip` normalization cases and unidentified-build cache behavior.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("a store beneath the current directory root is skipped"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from(".ryo-cache"),
            root: PathBuf::from("."),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store and a root spelled differently name the same directory"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("./repo/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store with a parent component names the directory it reaches"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/sub/../.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("an absolute store beneath a relative root is skipped"),
        word: Word::Succeeds,
        input: || {
            let cwd = std::env::current_dir().expect("cwd");
            CompositionInput::StoreSkip {
                store: cwd.join("repo").join(".ryo-cache"),
                root: PathBuf::from("repo"),
            }
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store deeper beneath the root is skipped by its whole path"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/target/ryo/cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./target/ryo/cache"))),
    },
    Case {
        name: CaseName("a store outside the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("other/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("a store above the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo"),
            root: PathBuf::from("repo/sub"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("a store that is the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("unidentified build surfaces CacheError::Unidentified and degrades cleanly"),
        word: Word::Succeeds,
        input: || CompositionInput::UnidentifiedBuild,
        expect: Expect::Value(CompositionOutcome::UnidentifiedBehavior {
            read_unidentified: true,
            keep_unidentified: true,
            empty_len: 0_usize,
            both_completed: true,
        }),
    },
];

/// Evaluates one composition test input.
fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        CompositionInput::StoreSkip { store, root } => {
            let actual = store_skip(&store, &root).map(|path| path.as_ref().to_owned());
            let mapped = match actual.as_deref() {
                None => None,
                Some("./.ryo-cache") => Some("./.ryo-cache"),
                Some("./target/ryo/cache") => Some("./target/ryo/cache"),
                Some(_) => return Err("unexpected store_skip output"),
            };
            Ok(CompositionOutcome::Skip(mapped))
        }
        CompositionInput::UnidentifiedBuild => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let store = build_at_with_build(
                dir.path().join(".ryo-cache"),
                CacheBuild::Unavailable(CacheFailure::from("missing binary build id")),
                InstrumentsOff,
            );
            let read_unidentified = matches!(
                store.read(),
                Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("missing binary build id")
            );
            let keep_unidentified = matches!(
                store.keep(&Kept::default()),
                Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("missing binary build id")
            );
            let linter = Linter::new(
                LanguageRegistrations::default(),
                WorkerPool::current_thread(InstrumentsOff),
                store,
            );
            let empty_len = linter.lint(Vec::new()).len();
            let make_req = || QueryRequest {
                project_inputs: ProjectAuthorityInputs {
                    repository: RepositorySource::FromCorpus,
                    inventory: ClosedInventory::FromCorpus,
                },
                given_project_inventory: GivenProjectInventory::default(),
                source_language: SourceLanguage::Recognized,
                root: dir.path().to_path_buf(),
                project_search_scope: ProjectSearchScope::default(),
                rules: BTreeMap::new(),
                files: Vec::new(),
                hosted: Vec::new(),
                corpus: Corpus::Disk(CorpusListing::Walked),
                beside: Vec::new(),
            };
            let answers = linter.lint(vec![make_req(), make_req()]);
            let both_completed = answers.len() == 2_usize
                && answers
                    .iter()
                    .all(|answer| *answer == Ok(QueryReport::default()));
            Ok(CompositionOutcome::UnidentifiedBehavior {
                read_unidentified,
                keep_unidentified,
                empty_len,
                both_completed,
            })
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
