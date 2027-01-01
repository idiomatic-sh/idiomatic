//! Behavioral contract proofs for `BatchService` covering single-file, streaming, and unified runs.

use super::errors::BatchError;
use super::factory;
use super::interface::BatchServicePort;
use super::types::{
    BatchByteCount, BatchCollectSource, BatchCompleteness, BatchCorpusBytes, BatchCorpusEntry,
    BatchDigest, BatchFileBytes, BatchFileCount, BatchFileIndex, BatchFileMeta,
    BatchFileModulePath, BatchFilePath, BatchFilesSchemaNames, BatchInMemoryEntry,
    BatchInMemoryRequest, BatchLanguageIndex, BatchLineCount, BatchMultiRequest, BatchPullItem,
    BatchPullRequest, BatchRejectedPolicy, BatchStreamEntry, BatchStreamRequest,
    BatchUnifiedSource, BuiltinFilesColumnName, BuiltinFilesRelationName, DiskWorkItem,
    MultiLanguageSlot, MultiWorkBatch, MultiWorkerRecord, MultiWorkerSummary, ProfileCapture,
    RetainedSinglePayload, ScreeningStrategy, SingleWorkBatch, SingleWorkSource,
    SingleWorkerRecord, SingleWorkerSummary, WorkerCacheOrigin, WorkerErrorSlot,
    WorkerProfileState,
};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::types::{
    CacheDomainBounds, CacheKindLimit, CacheOpenStatus, CacheRuleLimit,
};
use crate::outbound::scheduler::fixtures::fake::SchedulerFake;
use crate::outbound::scheduler::types::{ItemIndex, OpenWorkerState, StepVerdict};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, Flag,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxAcceptance, SyntaxPropertyMask,
};
use ryo_operators::compare::errors::ExecError;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{EvalProgram, ExtractProgram};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::DirectProgram;

fn build_compare() -> impl CompareServicePort {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let compare_lower = ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(Off);
    let compare_compiler =
        ryo_operators::compare::concepts::compare_compiler::factory::new(compare_lower, Off);
    let compare_executor = ryo_operators::compare::concepts::compare_executor::factory::new(Off);
    ryo_operators::compare::factory::new(compiler, compare_compiler, compare_executor, Off)
}

fn empty_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::EMPTY,
        token_properties: SyntaxPropertyMask::EMPTY,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    }
}

fn empty_program() -> DirectProgram {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    match compiler.compile_with_capabilities(&[], empty_caps(), &[]) {
        Ok(prog) => prog,
        Err(err) => panic!("empty program compile failed: {err}"),
    }
}

fn plain_meta() -> BatchFileMeta {
    BatchFileMeta {
        meta_executable: Flag::Lowered,
        meta_readable: Flag::Raised,
        meta_module: BatchFileModulePath(Box::from("")),
    }
}

fn default_files_schema() -> BatchFilesSchemaNames {
    BatchFilesSchemaNames {
        files_relation: BuiltinFilesRelationName(Box::from("files")),
        files_path_col: BuiltinFilesColumnName(Box::from("path")),
        files_lines_col: BuiltinFilesColumnName(Box::from("lines")),
        files_bytes_col: BuiltinFilesColumnName(Box::from("bytes")),
    }
}

fn build_service(reject: Flag) -> impl BatchServicePort {
    let cache = CacheFake::enabled();
    let single_sched = SchedulerFake::new(
        |_: &SingleWorkBatch| OpenWorkerState::Ready(Vec::new()),
        |batch: &SingleWorkBatch, records: &mut Vec<SingleWorkerRecord>, idx: ItemIndex| {
            let path = match &batch.source {
                SingleWorkSource::InMemory(entries) => entries[idx.0].entry_path.clone(),
                SingleWorkSource::Disk { entries, .. } => match &entries[idx.0] {
                    DiskWorkItem::OnDisk { path, .. } => path.clone(),
                    DiskWorkItem::Override(entry) => entry.entry_path.clone(),
                },
                SingleWorkSource::Stream(entries) => entries[idx.0].clone(),
            };
            records.push(SingleWorkerRecord {
                index: BatchFileIndex(idx.0),
                path,
                acceptance: SyntaxAcceptance::Accepted,
                origin: WorkerCacheOrigin::Live,
                readable: Flag::Raised,
                payload: RetainedSinglePayload::Collected {
                    hits: Vec::new(),
                    diagnostics: Vec::new(),
                },
            });
            StepVerdict::Continue
        },
        |records: Vec<SingleWorkerRecord>| SingleWorkerSummary {
            single_records: records,
            single_profile: WorkerProfileState::Quiet,
            single_error: WorkerErrorSlot::Clear,
            single_panicked: Flag::Lowered,
        },
        || SingleWorkerSummary {
            single_records: Vec::new(),
            single_profile: WorkerProfileState::Quiet,
            single_error: WorkerErrorSlot::Clear,
            single_panicked: Flag::Raised,
        },
    );
    let multi_sched = SchedulerFake::new(
        |_: &MultiWorkBatch| OpenWorkerState::Ready(Vec::new()),
        move |batch: &MultiWorkBatch, records: &mut Vec<MultiWorkerRecord>, idx: ItemIndex| {
            let acceptance = if reject == Flag::Raised {
                SyntaxAcceptance::Rejected
            } else {
                SyntaxAcceptance::Accepted
            };
            let (path, payload) = match &batch.source {
                SingleWorkSource::InMemory(entries) => (
                    entries[idx.0].entry_path.clone(),
                    RetainedSinglePayload::Collected {
                        hits: Vec::new(),
                        diagnostics: Vec::new(),
                    },
                ),
                SingleWorkSource::Disk { entries, .. } => (
                    match &entries[idx.0] {
                        DiskWorkItem::OnDisk { path, .. } => path.clone(),
                        DiskWorkItem::Override(entry) => entry.entry_path.clone(),
                    },
                    RetainedSinglePayload::Collected {
                        hits: Vec::new(),
                        diagnostics: Vec::new(),
                    },
                ),
                SingleWorkSource::Stream(paths) => {
                    (paths[idx.0].clone(), RetainedSinglePayload::Streamed)
                }
            };
            records.push(MultiWorkerRecord {
                index: BatchFileIndex(idx.0),
                path,
                line_count: BatchLineCount(1_u64),
                byte_len: BatchCorpusBytes(4_usize),
                acceptance,
                readable: Flag::Raised,
                rejected_diagnostics: Vec::new(),
                payload,
                extracted_rows: Vec::new(),
            });
            StepVerdict::Continue
        },
        |records: Vec<MultiWorkerRecord>| MultiWorkerSummary {
            multi_records: records,
            multi_profile: WorkerProfileState::Quiet,
            multi_error: WorkerErrorSlot::Clear,
            multi_panicked: Flag::Lowered,
        },
        || MultiWorkerSummary {
            multi_records: Vec::new(),
            multi_profile: WorkerProfileState::Quiet,
            multi_error: WorkerErrorSlot::Clear,
            multi_panicked: Flag::Raised,
        },
    );
    let compare = build_compare();
    factory::new(cache, single_sched, multi_sched, compare, Off)
}

fn empty_multi_req(
    prog: &DirectProgram,
    compare: &EvalProgram,
    entries: Vec<BatchInMemoryEntry>,
) -> BatchMultiRequest {
    BatchMultiRequest {
        languages: Box::from([MultiLanguageSlot {
            language_index: BatchLanguageIndex(0_usize),
            has_match_program: Flag::Lowered,
            match_program: prog.clone(),
            match_rule_ordinals: Box::new([]),
            has_extract: Flag::Lowered,
            extract: ExtractProgram::empty(prog.clone()),
        }]),
        compare: compare.clone(),
        compare_rule_ordinals: Box::new([]),
        files_schema: default_files_schema(),
        source: BatchUnifiedSource::InMemory(entries),
        additional_files: Vec::new(),
        screening: ScreeningStrategy::Screened,
        capture: ProfileCapture::Quiet,
        rejected_policy: BatchRejectedPolicy::ExcludeFromComparison,
    }
}

fn check(service: &impl BatchServicePort) {
    let prog = empty_program();
    let domain = CacheDomainBounds {
        rule_count: CacheRuleLimit(1_usize),
        kind_count: CacheKindLimit(1_usize),
    };
    assert_eq!(
        service.run_in_memory(BatchInMemoryRequest {
            in_mem_program: prog.clone(),
            in_mem_digest: BatchDigest([1_u8; 32]),
            in_mem_domain: domain,
            in_mem_source: BatchCollectSource::InMemory(Vec::new()),
            in_mem_capture: ProfileCapture::Quiet,
            in_mem_screening: ScreeningStrategy::Screened,
        }),
        Err(BatchError::EmptyFiles)
    );
    assert_eq!(
        service.run_stream(BatchStreamRequest {
            stream_program: prog.clone(),
            stream_digest: BatchDigest([1_u8; 32]),
            stream_domain: domain,
            stream_entries: Vec::new(),
            stream_capture: ProfileCapture::Quiet,
            stream_screening: ScreeningStrategy::Screened,
        }),
        Err(BatchError::EmptyFiles)
    );
    let report = match service.run_in_memory(BatchInMemoryRequest {
        in_mem_program: prog.clone(),
        in_mem_digest: BatchDigest([2_u8; 32]),
        in_mem_domain: domain,
        in_mem_source: BatchCollectSource::InMemory(vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("a.txt")),
            entry_bytes: BatchFileBytes(b"hello\n".to_vec()),
            entry_meta: plain_meta(),
        }]),
        in_mem_capture: ProfileCapture::Detailed,
        in_mem_screening: ScreeningStrategy::Screened,
    }) {
        Ok(rep) => rep,
        Err(err) => panic!("run_in_memory failed: {err}"),
    };
    assert_eq!(report.cache_status, CacheOpenStatus::Created);
    assert_eq!(report.counts.executed_live, BatchFileCount(1_usize));
    let stream = match service.run_stream(BatchStreamRequest {
        stream_program: prog.clone(),
        stream_digest: BatchDigest([2_u8; 32]),
        stream_domain: domain,
        stream_entries: vec![BatchStreamEntry {
            stream_path: BatchFilePath(String::from("a.txt")),
            estimated_len: BatchByteCount(6_u64),
        }],
        stream_capture: ProfileCapture::Quiet,
        stream_screening: ScreeningStrategy::Screened,
    }) {
        Ok(rep) => rep,
        Err(err) => panic!("run_stream failed: {err}"),
    };
    assert_eq!(stream.counts.executed_live, BatchFileCount(1_usize));

    let compare_svc = build_compare();
    let empty_compare = match compare_svc.compile(&[]) {
        Ok(c) => c,
        Err(err) => panic!("empty compare compile failed: {err}"),
    };
    let mut multi_req = empty_multi_req(
        &prog,
        &empty_compare,
        vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("a.txt")),
            entry_bytes: BatchFileBytes(b"hello\n".to_vec()),
            entry_meta: plain_meta(),
        }],
    );
    multi_req.additional_files.push(BatchCorpusEntry {
        corpus_path: BatchFilePath(String::from("b.txt")),
        line_count: BatchLineCount(2_u64),
        byte_len: BatchCorpusBytes(10_usize),
    });
    let multi = match service.run_multi(multi_req) {
        Ok(rep) => rep,
        Err(err) => panic!("run_multi failed: {err}"),
    };
    assert_eq!(multi.completeness, BatchCompleteness::Complete);

    let stream_multi = BatchMultiRequest {
        languages: Box::from([MultiLanguageSlot {
            language_index: BatchLanguageIndex(0_usize),
            has_match_program: Flag::Lowered,
            match_program: prog.clone(),
            match_rule_ordinals: Box::new([]),
            has_extract: Flag::Lowered,
            extract: ExtractProgram::empty(prog.clone()),
        }]),
        compare: empty_compare.clone(),
        compare_rule_ordinals: Box::new([]),
        files_schema: default_files_schema(),
        source: BatchUnifiedSource::Stream(vec![BatchStreamEntry {
            stream_path: BatchFilePath(String::from("s.txt")),
            estimated_len: BatchByteCount(4_u64),
        }]),
        additional_files: Vec::new(),
        screening: ScreeningStrategy::Screened,
        capture: ProfileCapture::Quiet,
        rejected_policy: BatchRejectedPolicy::ExcludeFromComparison,
    };
    let streamed = match service.run_multi(stream_multi) {
        Ok(rep) => rep,
        Err(err) => panic!("stream run_multi failed: {err}"),
    };
    assert_eq!(streamed.counts.executed_live, BatchFileCount(1_usize));

    let dup_entries = vec![
        BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("dup.txt")),
            entry_bytes: BatchFileBytes(b"x".to_vec()),
            entry_meta: plain_meta(),
        },
        BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("dup.txt")),
            entry_bytes: BatchFileBytes(b"y".to_vec()),
            entry_meta: plain_meta(),
        },
    ];
    assert_eq!(
        service.run_multi(empty_multi_req(&prog, &empty_compare, dup_entries)),
        Err(BatchError::DuplicateFilePath)
    );
}

#[test]
fn batch_service_satisfies_contract_and_covers_error_variants() {
    let service = build_service(Flag::Lowered);
    check(&service);

    let rejecting = build_service(Flag::Raised);
    let prog = empty_program();
    let compare_svc = build_compare();
    let empty_compare = match compare_svc.compile(&[]) {
        Ok(c) => c,
        Err(err) => panic!("empty compare compile failed: {err}"),
    };
    let mut fail_req = empty_multi_req(
        &prog,
        &empty_compare,
        vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("bad.txt")),
            entry_bytes: BatchFileBytes(b"x".to_vec()),
            entry_meta: plain_meta(),
        }],
    );
    fail_req.rejected_policy = BatchRejectedPolicy::FailComparison;
    assert_eq!(
        rejecting.run_multi(fail_req),
        Err(BatchError::IncompleteStageOne)
    );

    let excluded = match rejecting.run_multi(empty_multi_req(
        &prog,
        &empty_compare,
        vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("bad.txt")),
            entry_bytes: BatchFileBytes(b"x".to_vec()),
            entry_meta: plain_meta(),
        }],
    )) {
        Ok(report) => report,
        Err(err) => panic!("rejected file exclusion must succeed: {err}"),
    };
    assert_eq!(
        excluded.completeness,
        BatchCompleteness::PartialExcludedRejected {
            excluded_count: BatchFileCount(1_usize),
        }
    );

    let variants = [
        BatchError::Walk(WalkError::Rejected),
        BatchError::Cache(CacheError::Corrupt),
        BatchError::WorkerPanicked,
        BatchError::LoaderFailed,
        BatchError::SinkFailed,
        BatchError::EncodingOverflow,
        BatchError::ReservedRelationName,
        BatchError::DuplicateRelationName,
        BatchError::Compare(ExecError::ColumnOutOfBounds),
    ];
    assert!(matches!(variants[0], BatchError::Walk(_)));
    assert!(matches!(variants[1], BatchError::Cache(_)));
    assert_eq!(variants[2], BatchError::WorkerPanicked);
    assert_eq!(variants[3], BatchError::LoaderFailed);
    assert_eq!(variants[4], BatchError::SinkFailed);
    assert_eq!(variants[5], BatchError::EncodingOverflow);
    assert_eq!(variants[6], BatchError::ReservedRelationName);
    assert_eq!(variants[7], BatchError::DuplicateRelationName);
    assert!(matches!(variants[8], BatchError::Compare(_)));

    let dup_mem = BatchInMemoryRequest {
        in_mem_program: prog.clone(),
        in_mem_digest: BatchDigest([0_u8; 32]),
        in_mem_domain: CacheDomainBounds {
            rule_count: CacheRuleLimit(1_usize),
            kind_count: CacheKindLimit(0_usize),
        },
        in_mem_source: BatchCollectSource::InMemory(vec![
            BatchInMemoryEntry {
                entry_path: BatchFilePath(String::from("dup.txt")),
                entry_bytes: BatchFileBytes(b"a".to_vec()),
                entry_meta: plain_meta(),
            },
            BatchInMemoryEntry {
                entry_path: BatchFilePath(String::from("dup.txt")),
                entry_bytes: BatchFileBytes(b"b".to_vec()),
                entry_meta: plain_meta(),
            },
        ]),
        in_mem_capture: ProfileCapture::Quiet,
        in_mem_screening: ScreeningStrategy::Screened,
    };
    assert_eq!(
        service.run_in_memory(dup_mem),
        Err(BatchError::DuplicateFilePath)
    );
    let dup_multi = empty_multi_req(
        &prog,
        &empty_compare,
        vec![
            BatchInMemoryEntry {
                entry_path: BatchFilePath(String::from("dup.txt")),
                entry_bytes: BatchFileBytes(b"a".to_vec()),
                entry_meta: plain_meta(),
            },
            BatchInMemoryEntry {
                entry_path: BatchFilePath(String::from("dup.txt")),
                entry_bytes: BatchFileBytes(b"b".to_vec()),
                entry_meta: plain_meta(),
            },
        ],
    );
    assert_eq!(
        service.run_multi(dup_multi),
        Err(BatchError::DuplicateFilePath)
    );
}

#[test]
fn pull_stream_window_enforces_strict_byte_cap_without_overshoot() {
    let service = build_service(Flag::Lowered);
    let prog = empty_program();
    let domain = CacheDomainBounds {
        rule_count: CacheRuleLimit(1_usize),
        kind_count: CacheKindLimit(1_usize),
    };
    let collect_window_sizes = |sizes: &[usize]| -> Vec<usize> {
        let entries: Vec<BatchInMemoryEntry> = sizes
            .iter()
            .enumerate()
            .map(|(idx, &len)| BatchInMemoryEntry {
                entry_path: BatchFilePath(format!("f{idx}.txt")),
                entry_bytes: BatchFileBytes(vec![b'a'; len]),
                entry_meta: plain_meta(),
            })
            .collect();
        let stream = match service.open_pull_stream(BatchPullRequest::Single(Box::new(
            BatchInMemoryRequest {
                in_mem_program: prog.clone(),
                in_mem_digest: BatchDigest([9_u8; 32]),
                in_mem_domain: domain,
                in_mem_source: BatchCollectSource::InMemory(entries),
                in_mem_capture: ProfileCapture::Quiet,
                in_mem_screening: ScreeningStrategy::Screened,
            },
        ))) {
            Ok(s) => s,
            Err(err) => panic!("open_pull_stream failed: {err}"),
        };
        let mut windows = Vec::new();
        for step in stream {
            match step {
                Ok(BatchPullItem::Window(files)) => windows.push(files.len()),
                Ok(BatchPullItem::Done { .. }) => {}
                Err(err) => panic!("unexpected pull stream error: {err}"),
            }
        }
        windows
    };
    let mib = 1024_usize * 1024_usize;
    assert_eq!(
        collect_window_sizes(&[10_usize * mib, 10_usize * mib]),
        vec![1_usize, 1_usize]
    );
    assert_eq!(
        collect_window_sizes(&[8_usize * mib, 8_usize * mib, 1_usize]),
        vec![2_usize, 1_usize]
    );
    assert_eq!(
        collect_window_sizes(&[17_usize * mib, 1_usize]),
        vec![1_usize, 1_usize]
    );
}
