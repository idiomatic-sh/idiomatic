//! Unit tests for `query cache` store selection, walk skips, and closed-worker limits.

use super::entry::{at, at_with, memory, memory_with, off};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::cache::types::KeptRun as _;
use instrumentation::Off as InstrumentsOff;
use ryo_language::RootPath;
use ryo_query::{CachePort as _, WorkerCount};

/// Selector variant exercised by one `CASES` row.
#[derive(Clone, Copy, Debug)]
enum CacheChoice {
    /// Selects `cache::off()`.
    Off,
    /// Selects `cache::memory()`.
    Memory,
    /// Selects `cache::memory_with(InstrumentsOff)`.
    MemoryWith,
    /// Selects `cache::at(root/.ryo-cache)`.
    AtBeneathRoot,
    /// Selects `cache::at_with(root/.ryo-cache, InstrumentsOff)`.
    AtWithBeneathRoot,
}

/// Summary of store skip and closed-worker behavior observed on one selector.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CacheBehavior {
    /// Whether initial empty read returned zero scopes.
    initial_empty: bool,
    /// Single expected skip entry (when store is beneath root), else `None`.
    first_skip: Option<&'static str>,
    /// Closed spread worker count when the pool offers 4 workers.
    closed_workers: u32,
}

/// Input type alias matching the `entry-test` template.
type Input = CacheChoice;
/// Output value type alias matching the `entry-test` template.
type Value = CacheBehavior;
/// Failure type alias matching the `entry-test` template.
type Failure = &'static str;

/// Rows proving every public `cache::*` selector behaves as contracted.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("off reads empty, skips nothing, preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::Off,
        expect: Expect::Value(CacheBehavior {
            initial_empty: true,
            first_skip: None,
            closed_workers: 4_u32,
        }),
    },
    Case {
        name: CaseName("memory reads empty, skips nothing, preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::Memory,
        expect: Expect::Value(CacheBehavior {
            initial_empty: true,
            first_skip: None,
            closed_workers: 4_u32,
        }),
    },
    Case {
        name: CaseName("memory_with measures in-process store and preserves workers"),
        word: Word::Succeeds,
        input: || CacheChoice::MemoryWith,
        expect: Expect::Value(CacheBehavior {
            initial_empty: true,
            first_skip: None,
            closed_workers: 4_u32,
        }),
    },
    Case {
        name: CaseName("at skips store directory beneath root and limits closed workers to one"),
        word: Word::Succeeds,
        input: || CacheChoice::AtBeneathRoot,
        expect: Expect::Value(CacheBehavior {
            initial_empty: true,
            first_skip: Some("./.ryo-cache"),
            closed_workers: 1_u32,
        }),
    },
    Case {
        name: CaseName(
            "at_with skips store directory beneath root and limits closed workers to one",
        ),
        word: Word::Succeeds,
        input: || CacheChoice::AtWithBeneathRoot,
        expect: Expect::Value(CacheBehavior {
            initial_empty: true,
            first_skip: Some("./.ryo-cache"),
            closed_workers: 1_u32,
        }),
    },
];

/// Evaluates one `cache::*` selector.
fn subject(choice: CacheChoice) -> Result<CacheBehavior, &'static str> {
    let root = RootPath::from(String::from("/workspace/repo"));
    let workers = WorkerCount::from(4_u32);
    let (initial_empty, skipped, closed_workers) = match choice {
        CacheChoice::Off => {
            let store = off();
            let empty = store.read().is_ok_and(|kept| kept.scopes.is_empty());
            (
                empty,
                store.skipped(&root).0,
                u32::from(store.closed_workers(workers)),
            )
        }
        CacheChoice::Memory => {
            let store = memory();
            let empty = store.read().is_ok_and(|kept| kept.scopes.is_empty());
            (
                empty,
                store.skipped(&root).0,
                u32::from(store.closed_workers(workers)),
            )
        }
        CacheChoice::MemoryWith => {
            let store = memory_with(InstrumentsOff);
            let empty = store.read().is_ok_and(|kept| kept.scopes.is_empty());
            (
                empty,
                store.skipped(&root).0,
                u32::from(store.closed_workers(workers)),
            )
        }
        CacheChoice::AtBeneathRoot => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let store_dir = dir.path().join(".ryo-cache");
            let store = at(store_dir);
            let empty = store.read().is_ok_and(|kept| kept.scopes.is_empty());
            let dir_root = RootPath::from(dir.path().to_string_lossy().into_owned());
            (
                empty,
                store.skipped(&dir_root).0,
                u32::from(store.closed_workers(workers)),
            )
        }
        CacheChoice::AtWithBeneathRoot => {
            let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
            let store_dir = dir.path().join(".ryo-cache");
            let store = at_with(store_dir, InstrumentsOff);
            let empty = store.read().is_ok_and(|kept| kept.scopes.is_empty());
            let dir_root = RootPath::from(dir.path().to_string_lossy().into_owned());
            (
                empty,
                store.skipped(&dir_root).0,
                u32::from(store.closed_workers(workers)),
            )
        }
    };
    let first_skip = match skipped.as_slice() {
        [] => None,
        [only] if only.as_ref() == "./.ryo-cache" => Some("./.ryo-cache"),
        _ => return Err("unexpected skipped entries"),
    };
    Ok(CacheBehavior {
        initial_empty,
        first_skip,
        closed_workers,
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
