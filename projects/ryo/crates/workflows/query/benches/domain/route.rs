//! Replay the `route` domain service across all four corpora.

use crate::outbound::corpus::memory::{CorpusFixture, expected_lines, load_corpus, matches_rows};
use instrumentation::Instruments;
use ryo_engine::ExecutablePermission;
use ryo_language::FilePath;
use ryo_query::domain::admit::types::{HostCell, HostNumber, HostRelation, HostRow};
use ryo_query::domain::route::service::{
    build_request_hosts, file_weight, merge_overlays, pack_shards,
};
use ryo_query::domain::route::types::{
    BindingCount, ByteLength, FileIndex, OverlayEntry, RouteFile, ShardBudget, SourceText,
};
use ryo_relations::description::types::{HostColumnName, HostKind, HostRelationName, HostedColumn};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Prepared state for [`RouteReplay`].
pub(crate) struct RouteState {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
}

/// Replay case for the `route` domain service.
pub(crate) struct RouteReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for RouteReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.route");
    type Prepared = RouteState;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        _kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.route\t")?;
        Ok(Preparation {
            prepared: RouteState { fixture },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let base_paths: Vec<FilePath> = state
            .fixture
            .files
            .iter()
            .map(|file| FilePath::from(file.path.clone()))
            .collect();
        let beside = vec![OverlayEntry {
            overlay_path: FilePath::from("overlay/extra.txt".to_owned()),
            source: SourceText::from("extra\n".to_owned()),
            permission: ExecutablePermission::NotExecutable,
        }];
        let merged = merge_overlays(&base_paths, &[], &beside);
        let route_files: Vec<RouteFile> = state
            .fixture
            .files
            .iter()
            .enumerate()
            .map(|(ix, file)| RouteFile {
                index: FileIndex::from(ix),
                length: ByteLength::from(u64::try_from(file.bytes().len()).unwrap_or(u64::MAX)),
                distinct_bindings: BindingCount::from(state.fixture.rules.len().max(1)),
            })
            .collect();
        let total_weight: u64 = route_files
            .iter()
            .map(|rf| file_weight(rf.length, rf.distinct_bindings).0)
            .sum();
        let shards = pack_shards(&route_files, ShardBudget::from(2_usize));
        let bins: Vec<String> = shards
            .iter()
            .map(|shard| {
                let ids: Vec<String> = shard.files.iter().map(|idx| idx.0.to_string()).collect();
                format!("[{}]", ids.join(","))
            })
            .collect();
        let hosts = build_request_hosts(
            vec![HostRelation {
                name: HostRelationName::from("replay_meta".to_owned()),
                columns: vec![HostedColumn {
                    name: HostColumnName::from("files".to_owned()),
                    kind: HostKind::Number,
                }],
                rows: vec![HostRow {
                    cells: vec![HostCell::Number(HostNumber::from(
                        i64::try_from(state.fixture.files.len()).unwrap_or(i64::MAX),
                    ))],
                }],
            }],
            BTreeMap::new(),
        );
        Ok(vec![format!(
            "query.route\tmerged={}\tshards={}\tbins={}\tweight={total_weight}\thosts={}",
            merged.paths.len(),
            shards.len(),
            bins.join(";"),
            hosts.relations.len()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.route summary", expected, &rows),
            Err(err) => checks.check("query.route summary", Err(err)),
        }
    }
}
