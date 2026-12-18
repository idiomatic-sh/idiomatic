//! `query`'s `corpus` provider variant benchmark comparing `ignore` and `memory` via
//! `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_language::author::types::{Bytes, FilePath, GivenProjectInventory, RootPath};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, ExecutableMode, MemoryFile, QueryConfig,
    SchedulerSelection, SessionReportSelection,
};
use ryo_replay::ReplayError;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Number of files materialized for each variant run.
const FILES: usize = 32;

/// Every corpus adapter selected by `QueryConfig::corpus`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Disk-walking ignore adapter.
    Ignore,
    /// In-memory corpus adapter.
    Memory,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 2] = [Self::Ignore, Self::Memory];
}

/// Builds `FILES` small synthetic corpus files.
fn sample_files() -> Vec<MemoryFile> {
    (0..FILES)
        .map(|ix| MemoryFile {
            path: FilePath::from(format!("pkg/mod_{ix}.py")),
            data: Bytes::from(format!("def f_{ix}(): return {ix}\n").into_bytes()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect()
}

/// Builds a single-rule query request over `root`.
fn sample_request(root: PathBuf) -> Result<BatchQueryRequest, ReplayError> {
    let id = RuleId::try_from(WrittenText::from("bench_corpus".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rule = memory::make_query_rule("filesystem.line-count")?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, rule);
    Ok(memory::walked_request(root, rules))
}

/// Measures `corpus` variant `variant` without panicking on setup errors.
fn run_variant(bencher: Bencher<'_, '_>, variant: Variant) -> Result<(), ReplayError> {
    let files = sample_files();
    let dir = tempfile::tempdir().map_err(|err| ReplayError::new(err.to_string()))?;
    for file in &files {
        let full = dir.path().join(file.path.as_ref());
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|err| ReplayError::new(err.to_string()))?;
        }
        std::fs::write(&full, file.data.as_ref())
            .map_err(|err| ReplayError::new(err.to_string()))?;
    }
    match variant {
        Variant::Ignore => {
            let config = QueryConfig {
                cache: CacheSelection::Discard,
                corpus: CorpusSelection::Disk {
                    root: RootPath::from(dir.path().to_string_lossy().into_owned()),
                    beside: Vec::new(),
                    skipped_directories: Vec::new(),
                },
                scheduler: SchedulerSelection::Sequential,
                session_report: SessionReportSelection::Off,
                ..QueryConfig::default()
            };
            let (uc, _scans) =
                fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
            let request = sample_request(dir.path().to_path_buf())?;
            bencher
                .with_inputs(|| request.clone())
                .bench_local_values(|req| usize::from(uc.query(req).is_ok()));
        }
        Variant::Memory => {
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
            let (uc, _scans) =
                fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
            let request = sample_request(PathBuf::from("memory"))?;
            bencher
                .with_inputs(|| request.clone())
                .bench_local_values(|req| usize::from(uc.query(req).is_ok()));
        }
    }
    Ok(())
}

/// Lists and queries every file through each `corpus` adapter variant via `ryo_query::factory::new`.
#[divan::bench(args = Variant::ALL)]
fn inventory_and_read(bencher: Bencher<'_, '_>, variant: Variant) {
    assert!(
        run_variant(bencher, variant).is_ok(),
        "corpus variant bench failed for {variant:?}"
    );
}
