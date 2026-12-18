//! `query`'s `scheduler` provider variant benchmark comparing `rayon_over` and `sequential` via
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
    CacheSelection, CorpusSelection, ExecutableMode, MemoryFile, QueryConfig, QueryWorkers,
    SchedulerSelection, SessionReportSelection,
};
use ryo_replay::ReplayError;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Number of files scheduled per iteration.
const FILES: usize = 32;

/// Every scheduler adapter selected by `QueryConfig::scheduler`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Rayon thread pool (`rayon_over`) adapter.
    RayonOver,
    /// Inline sequential adapter.
    Sequential,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 2] = [Self::RayonOver, Self::Sequential];
}

/// Measures `scheduler` variant `variant` without panicking on setup errors.
fn run_variant(bencher: Bencher<'_, '_>, variant: Variant) -> Result<(), ReplayError> {
    let files: Vec<MemoryFile> = (0..FILES)
        .map(|ix| MemoryFile {
            path: FilePath::from(format!("src/item_{ix:02}.txt")),
            data: Bytes::from(format!("line-1\nline-2-{ix}\n").into_bytes()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    let id = RuleId::try_from(WrittenText::from("bench_sched".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rule = memory::make_query_rule("filesystem.line-count")?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, rule);
    let request = memory::walked_request(PathBuf::from("bench-scheduler"), rules);
    let scheduler = match variant {
        Variant::RayonOver => SchedulerSelection::Rayon(QueryWorkers(2_u32)),
        Variant::Sequential => SchedulerSelection::Sequential,
    };
    let config = QueryConfig {
        cache: CacheSelection::Discard,
        corpus: CorpusSelection::Memory {
            files,
            inventory: GivenProjectInventory::default(),
        },
        scheduler,
        session_report: SessionReportSelection::Off,
        ..QueryConfig::default()
    };
    let (uc, _scans) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| usize::from(uc.query(req).is_ok()));
    Ok(())
}

/// Runs a query across `FILES` files on each `scheduler` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn spread_jobs(bencher: Bencher<'_, '_>, variant: Variant) {
    assert!(
        run_variant(bencher, variant).is_ok(),
        "scheduler variant bench failed for {variant:?}"
    );
}
