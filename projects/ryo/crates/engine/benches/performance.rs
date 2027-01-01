//! Replay runner for `idiomatic-sh-ryo-engine`.

use application::batch::BatchReplay;
use application::compile::CompileReplay;
use application::stream_sink::StreamSinkReplay;
use inbound::use_cases::query::{self as query_replay, QueryReplay};
use outbound::cache::CacheReplay;
use outbound::scheduler::SchedulerReplay;
use ryo_replay::{Capture, ReplayError, Suite};
use std::io;
use std::path::Path;

mod application;
mod inbound;
mod outbound;

fn main() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/query/small");
    let manifest = Capture::manifest(&dir);
    let mut suite = Suite::from_env(io::stdout())?;
    suite.run_with::<QueryReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow(kit.at_point("query.run"))
    })?;
    suite.run_with::<CompileReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow(kit.at_point("query.compile_service"))
    })?;
    suite.run_with::<BatchReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow(kit.at_point("query.batch_single"))
    })?;
    suite.run_with::<StreamSinkReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow_streaming(kit.at_point("query.stream_sink_chunk"))
    })?;
    let cache_dir = tempfile::tempdir()
        .map_err(|err| ReplayError::new(format!("cache replay tempdir failed: {err}")))?;
    suite.run_with::<CacheReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow_cached(
            cache_dir.path().to_path_buf(),
            kit.at_point("query.cache_disk"),
        )
    })?;
    suite.run_with::<SchedulerReplay, _>(&manifest, |kit| {
        query_replay::replay_workflow(kit.at_point("query.scheduler_run"))
    })?;
    suite.finish()
}
