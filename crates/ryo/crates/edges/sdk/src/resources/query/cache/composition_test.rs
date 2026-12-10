//! Composition tests for `store_skip` (all 8 baseline cases plus sibling-prefix, trailing-slash,
//! empty-path, and real symlink canonicalization cases) and REQ-SDK-9 unidentified-build semantics.

use super::composition::{build_at, build_at_with_build, store_skip};
use super::connections::connect;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::language::types::LanguageRegistrations;
use crate::resources::query::run::types::{Linter, WorkerPool};
use instrumentation::Off as InstrumentsOff;
use ryo_language::{GivenProjectInventory, ProjectSearchScope};
use ryo_plan::{RuleId, WrittenText};
use ryo_query::outbound::cache::types::{CacheBuild, CacheFailure, Kept};
use ryo_query::{
    CacheError, CachePort as _, ClosedInventory, Corpus, CorpusListing, NamedQuery,
    ProjectAuthorityInputs, QueryApplicability, QueryError, QueryRequest, RepositorySource,
    SourceLanguage,
};
use ryo_ryoql::{QueryText, RyoQlQuery};
use std::collections::BTreeMap;
use std::fs;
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
    /// Real symlinked root tested against a real store directory (both existing and non-existing).
    SymlinkedRootSkip,
    /// Unidentified build identity passed into `build_at_with_build` and `Linter::new` with a real
    /// rule, verifying REQ-SDK-9 (`QueryError::Execution` on runnable requests, empty on empty).
    UnidentifiedBuild,
    /// Empty path passed into `cache::at(PathBuf::new())`, verifying `CacheDirectorySchema` refusal.
    EmptyCacheDirectory,
}

/// Output observed by one composition test row.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CompositionOutcome {
    /// Computed skip path (or `None` when not beneath root).
    Skip(Option<&'static str>),
    /// Observed symlinked-root skip pairs.
    SymlinkSkip {
        /// Store under real path, root via symlink (store exists on disk).
        existing_store_via_symlink_root: Option<&'static str>,
        /// Store under symlink (does NOT exist on disk yet), root via real path.
        missing_store_via_real_root: Option<&'static str>,
    },
    /// Observed REQ-SDK-9 unidentified-build behavior with a real rule.
    UnidentifiedBehavior {
        /// `CachePort::read()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        read_unidentified: bool,
        /// `CachePort::keep()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        keep_unidentified: bool,
        /// Empty batch answer length.
        empty_len: usize,
        /// Count of runnable requests refused with `QueryError::Execution` matching the store text.
        execution_refusals: usize,
    },
}

/// Input type alias matching the `composition-test` template.
type Input = CompositionInput;
/// Output value type alias matching the `composition-test` template.
type Value = CompositionOutcome;
/// Failure type alias matching the `composition-test` template.
type Failure = &'static str;

/// Rows proving all `store_skip` normalization/symlink cases and REQ-SDK-9 unidentified-build behavior.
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
        name: CaseName("a sibling directory sharing a name prefix is not skipped"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo-2/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("trailing slashes on root and store normalize identically"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/.ryo-cache/"),
            root: PathBuf::from("repo/"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("empty store path produces no skip"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::new(),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("symlinked root canonicalizes both existing and not-yet-created stores"),
        word: Word::Succeeds,
        input: || CompositionInput::SymlinkedRootSkip,
        expect: Expect::Value(CompositionOutcome::SymlinkSkip {
            existing_store_via_symlink_root: Some("./.ryo-cache"),
            missing_store_via_real_root: Some("./.ryo-future"),
        }),
    },
    Case {
        name: CaseName(
            "REQ-SDK-9: unidentified build returns Execution for each runnable request with a real rule",
        ),
        word: Word::Succeeds,
        input: || CompositionInput::UnidentifiedBuild,
        expect: Expect::Value(CompositionOutcome::UnidentifiedBehavior {
            read_unidentified: true,
            keep_unidentified: true,
            empty_len: 0_usize,
            execution_refusals: 2_usize,
        }),
    },
    Case {
        name: CaseName(
            "cache::at(empty path) is refused by CacheDirectorySchema as CacheError::Unidentified",
        ),
        word: Word::Succeeds,
        input: || CompositionInput::EmptyCacheDirectory,
        expect: Expect::Value(CompositionOutcome::UnidentifiedBehavior {
            read_unidentified: true,
            keep_unidentified: true,
            empty_len: 0_usize,
            execution_refusals: 1_usize,
        }),
    },
];

/// Builds a runnable `QueryRequest` with one real `filesystem.file` rule over `root`.
fn real_rule_request(root: PathBuf) -> QueryRequest {
    let mut rules = BTreeMap::new();
    let id = RuleId::try_from(WrittenText::from(String::from("list-files"))).expect("rule id");
    let query = RyoQlQuery::try_from(QueryText::from(String::from(
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
    )))
    .expect("valid query");
    let _old = rules.insert(
        id,
        NamedQuery {
            query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root,
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }
}

/// Maps a skip path string into the closed static set expected by `CASES`.
fn classify_skip(actual: Option<&str>) -> Result<Option<&'static str>, Failure> {
    match actual {
        None => Ok(None),
        Some("./.ryo-cache") => Ok(Some("./.ryo-cache")),
        Some("./.ryo-future") => Ok(Some("./.ryo-future")),
        Some("./target/ryo/cache") => Ok(Some("./target/ryo/cache")),
        Some(_) => Err("unexpected store_skip output"),
    }
}

/// Evaluates the symlinked-root canonicalization case.
fn eval_symlinked_root_skip() -> Result<Value, Failure> {
    let base = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    let real_root = base.path().join("real-repo");
    let existing_store = real_root.join(".ryo-cache");
    fs::create_dir_all(&existing_store).map_err(|_err| "mkdir failed")?;
    let link_root = base.path().join("link-repo");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real_root, &link_root).map_err(|_err| "symlink failed")?;
    #[cfg(not(unix))]
    let link_root = real_root.clone();

    let connections = connect();
    let existing_via_link =
        store_skip(&connections, &existing_store, &link_root).map(|path| path.as_ref().to_owned());
    let missing_via_real = store_skip(&connections, &link_root.join(".ryo-future"), &real_root)
        .map(|path| path.as_ref().to_owned());
    Ok(CompositionOutcome::SymlinkSkip {
        existing_store_via_symlink_root: classify_skip(existing_via_link.as_deref())?,
        missing_store_via_real_root: classify_skip(missing_via_real.as_deref())?,
    })
}

/// Evaluates REQ-SDK-9 unidentified-build behavior over a real rule.
fn eval_unidentified_build() -> Result<Value, Failure> {
    let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    fs::write(dir.path().join("hello.txt"), "hello").map_err(|_err| "write failed")?;
    let failure = CacheFailure::from("missing binary build id");
    let expected_msg = CacheError::Unidentified {
        reason: failure.clone(),
    }
    .to_string();
    let store = build_at_with_build(
        connect(),
        dir.path().join(".ryo-cache"),
        CacheBuild::Unavailable(failure),
        InstrumentsOff,
    );
    let read_unidentified = matches!(
        store.read(),
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing binary build id"
    );
    let keep_unidentified = matches!(
        store.keep(&Kept::default()),
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing binary build id"
    );
    let linter = Linter::new(
        LanguageRegistrations::default(),
        WorkerPool::current_thread(InstrumentsOff),
        store,
    );
    let empty_len = linter.lint(Vec::new()).len();
    let answers = linter.lint(vec![
        real_rule_request(dir.path().to_path_buf()),
        real_rule_request(dir.path().to_path_buf()),
    ]);
    let execution_refusals = answers
        .iter()
        .filter(|answer| {
            matches!(
                answer,
                Err(QueryError::Execution { reason }) if reason.as_ref() == expected_msg
            )
        })
        .count();
    Ok(CompositionOutcome::UnidentifiedBehavior {
        read_unidentified,
        keep_unidentified,
        empty_len,
        execution_refusals,
    })
}

/// Evaluates `cache::at(PathBuf::new())` schema refusal behavior.
fn eval_empty_cache_directory() -> Result<Value, Failure> {
    let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    fs::write(dir.path().join("hello.txt"), "hello").map_err(|_err| "write failed")?;
    let store = build_at(connect(), PathBuf::new(), InstrumentsOff);
    let read_unidentified = matches!(
        store.read(),
        Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("must not be empty")
    );
    let keep_unidentified = matches!(
        store.keep(&Kept::default()),
        Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("must not be empty")
    );
    let linter = Linter::new(
        LanguageRegistrations::default(),
        WorkerPool::current_thread(InstrumentsOff),
        store,
    );
    let empty_len = linter.lint(Vec::new()).len();
    let answers = linter.lint(vec![real_rule_request(dir.path().to_path_buf())]);
    let execution_refusals = answers
        .iter()
        .filter(|answer| {
            matches!(
                answer,
                Err(QueryError::Execution { reason }) if reason.as_ref().contains("must not be empty")
            )
        })
        .count();
    Ok(CompositionOutcome::UnidentifiedBehavior {
        read_unidentified,
        keep_unidentified,
        empty_len,
        execution_refusals,
    })
}

/// Evaluates one composition test input.
fn subject(input: Input) -> Result<Value, Failure> {
    match input {
        CompositionInput::StoreSkip { store, root } => {
            let actual = store_skip(&connect(), &store, &root).map(|path| path.as_ref().to_owned());
            Ok(CompositionOutcome::Skip(classify_skip(actual.as_deref())?))
        }
        CompositionInput::SymlinkedRootSkip => eval_symlinked_root_skip(),
        CompositionInput::UnidentifiedBuild => eval_unidentified_build(),
        CompositionInput::EmptyCacheDirectory => eval_empty_cache_directory(),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
