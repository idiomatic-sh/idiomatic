//! SDK tests for streaming delivery, query modules, pack profiling, and multi-rule 2-stage packs.

use super::compile::{CompiledMultiFileQuery, CompiledQuery};
use super::errors::RunError;
use super::interface::{
    FileLoaderPort, MultiFileRunEntryServicePort as _, QuerySinkPort,
    StreamRunEntryServicePort as _,
};
use super::multi_types::{
    CorpusFileMeta, MultiFilePackSpec, MultiFileRuleSpec, MultiFileRunRequest, RejectedFilePolicy,
};
use super::stream_types::{
    CacheDisposition, CacheLoadOutcome, DetailedRecordedProfile, FileContextMeta, FileDelivery,
    LoadedSourceFile, QueryModule, StreamFileEntry, StreamRunRequest,
};
use super::test_provider::DemoProvider;
use super::types::{
    BatchBytes, BatchCache, BatchPath, BoundProvider, FileIndex, MatchHit, MultiFileRunConfig,
    ProfileRecording, ProviderName, QueryPackSpec, RuleSource, RunConfig, SourceFile,
};
use instrumentation::Off;
use ryo_language::SyntaxAcceptance;
use std::sync::Mutex;

struct SliceLoader(Vec<Vec<u8>>);

impl FileLoaderPort for SliceLoader {
    fn load_file(&self, index: FileIndex, _path: &BatchPath) -> Result<LoadedSourceFile, RunError> {
        let Some(bytes) = self.0.get(index.0) else {
            return Err(RunError::LoaderFailed);
        };
        Ok(LoadedSourceFile {
            source: BatchBytes(bytes.clone()),
            meta: FileContextMeta::standard(),
        })
    }
}

struct RecordingSink(Mutex<Vec<FileDelivery>>);

impl QuerySinkPort for RecordingSink {
    fn on_file_chunk(&self, _file_index: FileIndex, _hits: &[MatchHit]) -> Result<(), RunError> {
        Ok(())
    }

    fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
        self.0.lock().expect("lock").push(delivery);
        Ok(())
    }
}

#[test]
fn streaming_sdk_runner_compiles_modules_exposes_profile_and_replays_warm_cache() {
    let provider = BoundProvider::new(ProviderName(String::from("demo")), DemoProvider::default())
        .expect("bind");
    let spec = QueryPackSpec {
        rules: vec![RuleSource {
            name: String::from("r_mod"),
            source: String::from(
                "import pattern any_ident from \"demo/helpers\";\nmatch n: @any_ident; emit n;",
            ),
        }],
        settings: Vec::new(),
    };
    let modules = vec![QueryModule {
        name: String::from("demo/helpers"),
        source: String::from("pattern any_ident = ident;"),
    }];
    let compiled = CompiledQuery::compile_with_modules(provider, &spec, &modules, Off)
        .expect("compile with module");
    assert_eq!(compiled.program_profile().rules.0, 1_usize);
    let empty_kinds: &[Box<str>] = &[];
    assert_ne!(compiled.kind_names(), empty_kinds);

    let temp = tempfile::tempdir().expect("tempdir");
    let runner = crate::factory::new(
        compiled,
        RunConfig::single_worker().with_cache(BatchCache::Directory(temp.path().to_path_buf())),
    );
    let loader = SliceLoader(vec![b"fn alpha { 1 }".to_vec()]);
    let req = StreamRunRequest {
        files: vec![StreamFileEntry {
            path: BatchPath(String::from("a.demo")),
            estimated_bytes: 14_u64,
        }],
        recording: ProfileRecording::On,
    };

    let sink_cold = RecordingSink(Mutex::new(Vec::new()));
    let cold = runner
        .run_stream(req.clone(), &loader, &sink_cold)
        .expect("cold stream");
    assert_eq!(cold.cache_load, CacheLoadOutcome::Created);
    assert_eq!(cold.live_file_indices, vec![FileIndex(0_usize)]);
    assert_eq!(cold.replayed_file_indices, Vec::new());
    assert!(matches!(cold.profile, DetailedRecordedProfile::Recorded(_)));
    let deliveries = sink_cold.0.into_inner().expect("unlock");
    assert_eq!(deliveries.len(), 1_usize);
    assert_eq!(deliveries[0].cache_disposition, CacheDisposition::Live);
    assert_eq!(deliveries[0].acceptance, SyntaxAcceptance::Accepted);
    assert_eq!(deliveries[0].hits.len(), 1_usize);

    let sink_warm = RecordingSink(Mutex::new(Vec::new()));
    let warm = runner
        .run_stream(req, &loader, &sink_warm)
        .expect("warm stream");
    assert_eq!(warm.cache_load, CacheLoadOutcome::Loaded);
    assert_eq!(warm.live_file_indices, Vec::new());
    assert_eq!(warm.replayed_file_indices, vec![FileIndex(0_usize)]);
    assert_eq!(
        sink_warm.0.into_inner().expect("unlock")[0].cache_disposition,
        CacheDisposition::Replayed
    );
}

#[test]
fn multi_file_pack_preserves_rule_ordinals_and_additional_corpus_files() {
    let provider = BoundProvider::new(ProviderName(String::from("demo")), DemoProvider::default())
        .expect("bind");
    let pack = MultiFilePackSpec {
        rules: vec![
            MultiFileRuleSpec {
                name: String::from("r0_stage1"),
                source: String::from("match n: ident; emit n;"),
                params: Vec::new(),
            },
            MultiFileRuleSpec {
                name: String::from("r1_line_budget"),
                source: String::from("compare f in files where f.lines > 50; emit f.path;"),
                params: Vec::new(),
            },
        ],
        modules: Vec::new(),
        hosted_schemas: Vec::new(),
    };
    let compiled = CompiledMultiFileQuery::compile_pack_with_instruments(provider, &pack, Off)
        .expect("compile multi-file pack");
    let runner = crate::factory::new_multi_file(compiled, MultiFileRunConfig::single_worker());
    let report = runner
        .run_multi_with_corpus(
            MultiFileRunRequest {
                files: vec![SourceFile {
                    path: BatchPath(String::from("src/a.demo")),
                    source: BatchBytes(b"fn ok { 1 }".to_vec()),
                }],
                hosted_tables: Vec::new(),
                recording: ProfileRecording::Off,
                rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
            },
            vec![CorpusFileMeta {
                path: BatchPath(String::from("other/big.txt")),
                lines: 120_u64,
                bytes: 2048_usize,
            }],
        )
        .expect("run multi with corpus");
    assert_eq!(report.files.len(), 1_usize);
    assert_eq!(report.files[0].hits[0].rule.0, 0_usize);
    assert_eq!(report.compare_hits.len(), 1_usize);
    assert_eq!(report.compare_hits[0].rule.0, 1_usize);
    assert_eq!(report.compare_hits[0].file, "other/big.txt");
}
