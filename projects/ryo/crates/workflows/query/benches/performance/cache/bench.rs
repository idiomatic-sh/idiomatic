//! `query`'s `cache` provider variant benchmark comparing `discard`, `file`, and `memory` via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_language::author::types::{Bytes, FilePath, GivenProjectInventory};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, ExecutableMode, MemoryFile, QueryBuildTag,
    QueryConfig, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::ReplayError;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Number of synthetic files queried per iteration.
const FILES: usize = 8;

/// Every cache adapter selected by `QueryConfig::cache`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// No-op discard adapter.
    Discard,
    /// On-disk findings store.
    File,
    /// Bounded in-memory findings store.
    Memory,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 3] = [Self::Discard, Self::File, Self::Memory];
}

/// Builds a fresh corpus + request for `iteration` so every iteration writes new cache state.
fn sample_workload(iteration: u64) -> Result<(Vec<MemoryFile>, BatchQueryRequest), ReplayError> {
    let files: Vec<MemoryFile> = (0..FILES)
        .map(|ix| MemoryFile {
            path: FilePath::from(format!("pkg/file_{ix:02}.txt")),
            data: Bytes::from(format!("iter-{iteration}-file-{ix}\nline-two\n").into_bytes()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    let id = RuleId::try_from(WrittenText::from("bench_cache".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rule = memory::make_query_rule("filesystem.line-count")?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, rule);
    let request = memory::walked_request(PathBuf::from(format!("cache-bench-{iteration}")), rules);
    Ok((files, request))
}

/// Runs a cold + warm query pair on each `cache` adapter variant through `ryo_query::factory::new`.
#[divan::bench(args = Variant::ALL)]
fn keep_and_read(bencher: Bencher<'_, '_>, variant: Variant) {
    let counter = AtomicU64::new(1_u64);
    match variant {
        Variant::Discard => {
            bencher
                .with_inputs(|| sample_workload(counter.fetch_add(1_u64, Ordering::Relaxed)))
                .bench_local_values(|workload| {
                    let Ok((files, request)) = workload else {
                        return 0_usize;
                    };
                    let config = QueryConfig {
                        cache: CacheSelection::Discard,
                        corpus: CorpusSelection::Memory {
                            files,
                            inventory: GivenProjectInventory::default(),
                        },
                        scheduler: SchedulerSelection::Sequential,
                        session_report: SessionReportSelection::Off,
                        ..QueryConfig::default()
                    };
                    let (uc, _scans) = fixtures::build_replay_use_case(
                        ReplayProgramsLoad::new(),
                        config,
                        None,
                        InnerOff,
                    );
                    usize::from(uc.query(request).is_ok())
                });
        }
        Variant::File => {
            bencher
                .with_inputs(|| {
                    let dir = tempfile::tempdir().ok()?;
                    let (files, request) =
                        sample_workload(counter.fetch_add(1_u64, Ordering::Relaxed)).ok()?;
                    Some((dir, files, request))
                })
                .bench_local_values(|workload| {
                    let Some((dir, files, request)) = workload else {
                        return 0_usize;
                    };
                    let config = QueryConfig {
                        cache: CacheSelection::FileExplicit {
                            directory: dir.path().to_path_buf(),
                            build: QueryBuildTag("bench-cache-file".to_owned()),
                        },
                        corpus: CorpusSelection::Memory {
                            files,
                            inventory: GivenProjectInventory::default(),
                        },
                        scheduler: SchedulerSelection::Sequential,
                        session_report: SessionReportSelection::Off,
                        ..QueryConfig::default()
                    };
                    let (uc, _scans) = fixtures::build_replay_use_case(
                        ReplayProgramsLoad::new(),
                        config,
                        None,
                        InnerOff,
                    );
                    usize::from(uc.query(request).is_ok())
                });
        }
        Variant::Memory => {
            bencher
                .with_inputs(|| sample_workload(counter.fetch_add(1_u64, Ordering::Relaxed)))
                .bench_local_values(|workload| {
                    let Ok((files, request)) = workload else {
                        return 0_usize;
                    };
                    let config = QueryConfig {
                        cache: CacheSelection::Memory,
                        corpus: CorpusSelection::Memory {
                            files,
                            inventory: GivenProjectInventory::default(),
                        },
                        scheduler: SchedulerSelection::Sequential,
                        session_report: SessionReportSelection::Off,
                        ..QueryConfig::default()
                    };
                    let (uc, _scans) = fixtures::build_replay_use_case(
                        ReplayProgramsLoad::new(),
                        config,
                        None,
                        InnerOff,
                    );
                    usize::from(uc.query(request).is_ok())
                });
        }
    }
}
