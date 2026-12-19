//! `query`'s `load` provider variant benchmark comparing uncached `programs` and `.ryopack`-cached
//! loading via `ryo_query::factory::new`.
use crate::fixtures;
use crate::fixtures::ReplayProgramsLoad;
use crate::outbound::corpus::memory;
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_language::author::types::GivenProjectInventory;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    CacheSelection, CorpusSelection, PackCacheSelection, QueryBuildTag, QueryConfig,
    SchedulerSelection, SessionReportSelection,
};
use ryo_replay::ReplayError;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Every load configuration variant selected by `QueryConfig::pack_cache`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Uncached `programs` adapter.
    Programs,
    /// On-disk `.ryopack` cached `programs` adapter.
    ProgramsWithCache,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 2] = [Self::Programs, Self::ProgramsWithCache];
}

/// Measures `load` variant `variant` without panicking on setup errors.
fn run_variant(bencher: Bencher<'_, '_>, variant: Variant) -> Result<(), ReplayError> {
    let id = RuleId::try_from(WrittenText::from("bench-rule".to_owned()))
        .map_err(|err| ReplayError::new(format!("{err:?}")))?;
    let rule = memory::make_query_rule("filesystem.line-count")?;
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(id, rule);
    let request = memory::walked_request(PathBuf::from("bench-load"), rules);

    match variant {
        Variant::Programs => {
            let config = QueryConfig {
                cache: CacheSelection::Discard,
                pack_cache: PackCacheSelection::Disabled,
                corpus: CorpusSelection::Memory {
                    files: Vec::new(),
                    inventory: GivenProjectInventory::default(),
                },
                scheduler: SchedulerSelection::Sequential,
                session_report: SessionReportSelection::Off,
                ..QueryConfig::default()
            };
            bencher
                .with_inputs(|| {
                    let (uc, _scans) = fixtures::build_replay_use_case(
                        ReplayProgramsLoad::new(),
                        config.clone(),
                        None,
                        InnerOff,
                    );
                    (uc, request.clone())
                })
                .bench_local_values(|(uc, req)| {
                    let res = uc.query(req);
                    assert!(
                        res.is_ok(),
                        "uncached load bench query must succeed: {res:?}"
                    );
                    res.map_or(0_usize, |report| report.rows.len())
                });
        }
        Variant::ProgramsWithCache => {
            let dir = tempfile::tempdir().map_err(|err| ReplayError::new(err.to_string()))?;
            let config = QueryConfig {
                cache: CacheSelection::Discard,
                pack_cache: PackCacheSelection::Explicit {
                    directory: dir.path().to_path_buf(),
                    build: QueryBuildTag("bench-load-pack".to_owned()),
                },
                corpus: CorpusSelection::Memory {
                    files: Vec::new(),
                    inventory: GivenProjectInventory::default(),
                },
                scheduler: SchedulerSelection::Sequential,
                session_report: SessionReportSelection::Off,
                ..QueryConfig::default()
            };
            let (warm_uc, _warm_scans) = fixtures::build_replay_use_case(
                ReplayProgramsLoad::new(),
                config.clone(),
                None,
                InnerOff,
            );
            let warm_report = warm_uc
                .query(request.clone())
                .map_err(|err| ReplayError::new(err.to_string()))?;
            assert!(
                warm_report.unread.is_empty(),
                "pack cache warm-up must succeed cleanly"
            );
            // Fresh QueryUseCase per iteration isolates in-memory session cache so persistent
            // `.ryopack` restoration is actually benchmarked.
            bencher
                .with_inputs(|| {
                    let (uc, _iter_scans) = fixtures::build_replay_use_case(
                        ReplayProgramsLoad::new(),
                        config.clone(),
                        None,
                        InnerOff,
                    );
                    (uc, request.clone())
                })
                .bench_local_values(|(uc, req)| {
                    let res = uc.query(req);
                    assert!(
                        res.is_ok(),
                        "pack-cached load bench query must succeed: {res:?}"
                    );
                    res.map_or(0_usize, |report| report.rows.len())
                });
        }
    }
    Ok(())
}

/// Measures rule loading across uncached and `.ryopack`-cached configurations.
#[divan::bench(args = Variant::ALL)]
fn load_group(bencher: Bencher<'_, '_>, variant: Variant) {
    assert!(
        run_variant(bencher, variant).is_ok(),
        "load variant bench failed for {variant:?}"
    );
}
