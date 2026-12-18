//! `query`'s `session_report` provider variant benchmark comparing `check_session_line`,
//! `node_counters_event`, and `off` via `ryo_query::factory::new`.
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
    CacheSelection, CorpusSelection, ExecutableMode, MemoryFile, QueryConfig, SchedulerSelection,
    SessionReportSelection,
};
use ryo_replay::ReplayError;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Every session report adapter selected by `QueryConfig::session_report`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Bounded `CHECK_SESSION live` buffer adapter.
    CheckSessionLine,
    /// Tracing info event adapter.
    NodeCountersEvent,
    /// No-op discard adapter.
    Off,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 3] = [Self::CheckSessionLine, Self::NodeCountersEvent, Self::Off];
}

/// Measures `session_report` variant `variant` without panicking on setup errors.
fn run_variant(bencher: Bencher<'_, '_>, variant: Variant) -> Result<(), ReplayError> {
    let files = vec![MemoryFile {
        path: FilePath::from("a.txt".to_owned()),
        data: Bytes::from(b"hello\n".to_vec()),
        permission: ExecutableMode::PosixNotExecutable,
    }];
    let id = RuleId::try_from(WrittenText::from("bench_report".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rule = memory::make_query_rule("filesystem.line-count")?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, rule);
    let request = memory::walked_request(PathBuf::from("bench-report"), rules);
    let session_report = match variant {
        Variant::CheckSessionLine => SessionReportSelection::CheckSessionLine,
        Variant::NodeCountersEvent => SessionReportSelection::NodeCountersEvent,
        Variant::Off => SessionReportSelection::Off,
    };
    let config = QueryConfig {
        cache: CacheSelection::Discard,
        corpus: CorpusSelection::Memory {
            files,
            inventory: GivenProjectInventory::default(),
        },
        scheduler: SchedulerSelection::Sequential,
        session_report,
        ..QueryConfig::default()
    };
    let (uc, _scans) =
        fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, InnerOff);
    bencher
        .with_inputs(|| request.clone())
        .bench_local_values(|req| usize::from(uc.query(req).is_ok()));
    Ok(())
}

/// Records one query round through each `session_report` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn report_round(bencher: Bencher<'_, '_>, variant: Variant) {
    assert!(
        run_variant(bencher, variant).is_ok(),
        "session_report variant bench failed for {variant:?}"
    );
}
