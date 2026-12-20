//! Unit tests for `query cache` store selection, walk skips, and closed-worker limits.
use super::errors::CacheError;
use super::interface::CacheEntryServicePort;
use super::types::{
    CacheAdapter, CacheBuild, CacheFailure, CachePersistence, Kept, KeptEntry, KeptKey, KeptRecord,
    KeptScope, PackBuild, PackCacheLocation, PackCachePolicy,
};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::cache::types::PackCacheDirectory;
use instrumentation::Off as InstrumentsOff;
use ryo_language::author::types::RootPath;
use ryo_query::inbound::use_cases::query::types::QueryWorkers;
use std::fs;
use std::path::Path;

/// Selector variant exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum CacheChoice {
    /// Selects `CacheAdapter::off()`.
    Off,
    /// Selects the instrumented discard adapter.
    OffWith,
    /// Selects `CacheAdapter::memory()`.
    Memory,
    /// Selects `CacheAdapter::memory_with(InstrumentsOff)`.
    MemoryWith,
    /// Selects `CacheAdapter::at(root/.ryo-cache)`.
    AtBeneathRoot,
    /// Selects `CacheAdapter::at_with(root/.ryo-cache, InstrumentsOff)`.
    AtWithBeneathRoot,
}

/// Summary of store skip and closed-worker behavior observed on one selector.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheBehavior {
    /// Whether the selected adapter promises to retain entries.
    persistence: CachePersistence,
    /// Single expected skip entry (when store is beneath root), else `None`.
    first_skip: Option<&'static str>,
    /// Closed spread worker count for two different pool sizes.
    closed_workers: [u32; 2],
}

/// Input type alias matching the `entry-test` template.
type Input = CacheChoice;
/// Output value type alias matching the `entry-test` template.
type Value = CacheBehavior;
/// Failure type alias matching the `entry-test` template.
type Failure = &'static str;

/// Rows proving every public `CacheAdapter::*` selector behaves as contracted.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("off reads empty, skips nothing, preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::Off,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Discard,
            first_skip: None,
            closed_workers: [4, 9],
        }),
    },
    Case {
        name: CaseName("off_with discards writes, skips nothing and preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::OffWith,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Discard,
            first_skip: None,
            closed_workers: [4, 9],
        }),
    },
    Case {
        name: CaseName("memory reads empty, skips nothing, preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::Memory,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Active,
            first_skip: None,
            closed_workers: [4, 9],
        }),
    },
    Case {
        name: CaseName("memory_with measures in-process store and preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::MemoryWith,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Active,
            first_skip: None,
            closed_workers: [4, 9],
        }),
    },
    Case {
        name: CaseName("at skips store directory beneath root and limits closed workers to one"),
        word: Word::Succeeds,
        input: || CacheChoice::AtBeneathRoot,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Active,
            first_skip: Some("./.ryo-cache"),
            closed_workers: [1, 1],
        }),
    },
    Case {
        name: CaseName(
            "at_with skips store directory beneath root and limits closed workers to one",
        ),
        word: Word::Succeeds,
        input: || CacheChoice::AtWithBeneathRoot,
        expect: Expect::Value(CacheBehavior {
            persistence: CachePersistence::Active,
            first_skip: Some("./.ryo-cache"),
            closed_workers: [1, 1],
        }),
    },
];

/// Run the same cache contract directly and through the handle used by query composition.
fn observe<C>(
    store: &CacheAdapter<C>,
    root: &Path,
    policy: &PackCachePolicy,
) -> Result<CacheBehavior, Failure>
where
    C: CacheEntryServicePort,
{
    let root = RootPath::from(root.to_string_lossy().into_owned());
    let direct = behavior(store, &root, policy)?;
    if store.read().map_err(|_err| "initial read failed")? != Kept::default() {
        return Err("a new cache must be empty");
    }
    let updates = Kept {
        scopes: vec![KeptEntry {
            key: KeptKey::default(),
            scope: KeptScope {
                whole: KeptRecord::from(vec![3, 1, 4]),
            },
        }],
    };
    store.keep(&updates).map_err(|_err| "direct write failed")?;
    let expected = match direct.persistence {
        CachePersistence::Active => updates,
        CachePersistence::Discard => Kept::default(),
    };
    if store.read().map_err(|_err| "reread failed")? != expected {
        return Err("store did not honor cache persistence");
    }
    if behavior(store, &root, policy)? != direct {
        return Err("store changed cache behavior after keep");
    }
    Ok(direct)
}

/// Check all three decisions on the same injected store.
fn behavior<C>(
    store: &CacheAdapter<C>,
    root: &RootPath,
    policy: &PackCachePolicy,
) -> Result<CacheBehavior, Failure>
where
    C: CacheEntryServicePort,
{
    if &store.pack_cache() != policy {
        return Err("unexpected rule pack directory or build policy");
    }
    let sibling = RootPath::from(format!("{}/other", root.as_ref()));
    if !store.skipped(&sibling).0.is_empty() {
        return Err("a walk outside the store should skip nothing");
    }
    let skipped = store.skipped(root);
    let first_skip = match skipped.0.as_slice() {
        [] => None,
        [only] if only.as_ref() == "./.ryo-cache" => Some("./.ryo-cache"),
        _ => return Err("unexpected skipped entries"),
    };
    Ok(CacheBehavior {
        persistence: store.persistence(),
        first_skip,
        closed_workers: [4_u32, 9].map(|n| u32::from(store.closed_workers(QueryWorkers::from(n)))),
    })
}

/// Evaluate one public cache selector against its promised storage policy.
fn subject(choice: CacheChoice) -> Result<CacheBehavior, Failure> {
    let root = Path::new("/workspace/repo");
    match choice {
        CacheChoice::Off => observe(&CacheAdapter::off(), root, &PackCachePolicy::Disabled),
        CacheChoice::OffWith => observe(
            &CacheAdapter::off_with(InstrumentsOff),
            root,
            &PackCachePolicy::Disabled,
        ),
        CacheChoice::Memory => observe(&CacheAdapter::memory(), root, &PackCachePolicy::Disabled),
        CacheChoice::MemoryWith => observe(
            &CacheAdapter::memory_with(InstrumentsOff),
            root,
            &PackCachePolicy::Disabled,
        ),
        CacheChoice::AtBeneathRoot | CacheChoice::AtWithBeneathRoot => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let store_dir = dir.path().join(".ryo-cache");
            let policy = PackCachePolicy::Enabled(PackCacheLocation {
                directory: PackCacheDirectory::from(store_dir.clone()),
                build: PackBuild::Running,
            });
            let result = if matches!(choice, CacheChoice::AtBeneathRoot) {
                observe(&CacheAdapter::at(store_dir.clone()), dir.path(), &policy)?
            } else {
                observe(
                    &CacheAdapter::at_with(store_dir.clone(), InstrumentsOff),
                    dir.path(),
                    &policy,
                )?
            };
            // Verify real on-disk persistence survives reopening a fresh CacheAdapter on the same directory.
            let reopened = CacheAdapter::at(store_dir);
            let persisted = reopened.read().map_err(|_err| "reopened read failed")?;
            let expected = Kept {
                scopes: vec![KeptEntry {
                    key: KeptKey::default(),
                    scope: KeptScope {
                        whole: KeptRecord::from(vec![3, 1, 4]),
                    },
                }],
            };
            if persisted != expected {
                return Err("reopened disk cache did not retain persisted scopes");
            }
            // Verify genuine filesystem I/O failure surfaces as `CacheError::Io`.
            let blocker = dir.path().join("not-a-dir");
            fs::write(&blocker, b"file").map_err(|_err| "write blocker failed")?;
            let unwritable = CacheAdapter::at(blocker.join("nested"));
            if !matches!(unwritable.keep(&expected), Err(CacheError::Io { .. })) {
                return Err("unwritable cache directory must fail with CacheError::Io");
            }
            // Verify unavailable build identity surfaces as `CacheError::Unidentified`.
            let broken_build = CacheAdapter::at_with_build(
                dir.path().join("broken-build"),
                CacheBuild::Unavailable(CacheFailure::from("build id unavailable")),
                InstrumentsOff,
            );
            if !matches!(broken_build.read(), Err(CacheError::Unidentified { .. })) {
                return Err("unavailable build identity must fail with CacheError::Unidentified");
            }
            Ok(result)
        }
    }
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}
