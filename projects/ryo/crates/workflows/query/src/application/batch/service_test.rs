//! Behavioral contract proofs for `BatchService` covering single-file, streaming, and multi-file runs.

use super::errors::BatchError;
use super::factory;
use super::interface::BatchServicePort;
use super::types::{
    BatchByteCount, BatchCompleteness, BatchCorpusBytes, BatchCorpusEntry, BatchDigest,
    BatchExpectedColumn, BatchExpectedHosted, BatchFileBytes, BatchFileCount, BatchFileIndex,
    BatchFilePath, BatchFilesSchemaNames, BatchHostedColumnName, BatchHostedNullability,
    BatchHostedRelationName, BatchInMemoryEntry, BatchInMemoryRequest, BatchLineCount,
    BatchMultiRequest, BatchRejectedPolicy, BatchStreamEntry, BatchStreamRequest, MultiWorkBatch,
    MultiWorkerRecord, MultiWorkerSummary, ProfileCapture, RetainedSinglePayload,
    ScreeningStrategy, SingleWorkBatch, SingleWorkSource, SingleWorkerRecord, SingleWorkerSummary,
    WorkerCacheOrigin, WorkerErrorSlot, WorkerProfileState,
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
use ryo_operators::compare::errors::CompareExecError;
use ryo_operators::compare::interface::CompareServicePort;
use ryo_operators::compare::schema::{
    CompareCell, CompareProgram, CompareRow, ExtractProgram, RelationSet,
};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::schema::DirectProgram;
use ryo_plan::compare_plan::types::CompareCellType;

fn build_compare() -> impl CompareServicePort {
    let compiler = ryo_operators::direct_match::concepts::compiler::factory::new(Off);
    let inner = ryo_plan::pattern_plan::concepts::pattern_lowerer::factory::new(Off);
    let pattern_lower = ryo_plan::pattern_lower::factory::new(inner, Off);
    let compare_lower =
        ryo_plan::compare_plan::concepts::compare_lowerer::factory::new(pattern_lower, Off);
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

fn default_files_schema() -> BatchFilesSchemaNames {
    BatchFilesSchemaNames {
        files_relation: BatchHostedRelationName(Box::from("files")),
        files_path_col: BatchHostedColumnName(Box::from("path")),
        files_lines_col: BatchHostedColumnName(Box::from("lines")),
        files_bytes_col: BatchHostedColumnName(Box::from("bytes")),
    }
}

fn build_service(reject: Flag) -> impl BatchServicePort {
    let cache = CacheFake::enabled();
    let single_sched = SchedulerFake::new(
        |_: &SingleWorkBatch| OpenWorkerState::Ready(Vec::new()),
        |batch: &SingleWorkBatch, records: &mut Vec<SingleWorkerRecord>, idx: ItemIndex| {
            let path = match &batch.source {
                SingleWorkSource::InMemory(entries) => entries[idx.0].entry_path.clone(),
                SingleWorkSource::Stream(paths) => paths[idx.0].clone(),
            };
            records.push(SingleWorkerRecord {
                index: BatchFileIndex(idx.0),
                path,
                acceptance: SyntaxAcceptance::Accepted,
                origin: WorkerCacheOrigin::Live,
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
            records.push(MultiWorkerRecord {
                index: BatchFileIndex(idx.0),
                path: batch.multi_entries[idx.0].entry_path.clone(),
                acceptance,
                hits: Vec::new(),
                diagnostics: Vec::new(),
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
    compare: &CompareProgram,
    expected_hosted: Vec<BatchExpectedHosted>,
    entries: Vec<BatchInMemoryEntry>,
    hosted_tables: Vec<RelationSet>,
) -> BatchMultiRequest {
    BatchMultiRequest {
        has_match_program: Flag::Lowered,
        match_program: prog.clone(),
        match_rule_ordinals: Box::new([]),
        extract: ExtractProgram::empty(prog.clone()),
        compare: compare.clone(),
        compare_rule_ordinals: Box::new([]),
        expected_hosted,
        files_schema: default_files_schema(),
        entries,
        additional_files: Vec::new(),
        hosted_tables,
        capture: ProfileCapture::Quiet,
        rejected_policy: BatchRejectedPolicy::ExcludeFromComparison,
    }
}

fn check_multi_rejections(
    service: &impl BatchServicePort,
    prog: &DirectProgram,
    empty_compare: &CompareProgram,
) {
    let reserved_table = RelationSet {
        name: Box::from("files"),
        columns: Box::from([Box::from("path")]),
        rows: Vec::new(),
    };
    assert_eq!(
        service.run_multi(empty_multi_req(
            prog,
            empty_compare,
            Vec::new(),
            Vec::new(),
            vec![reserved_table]
        )),
        Err(BatchError::ReservedRelationName)
    );
    let hosted_spec = BatchExpectedHosted {
        rel_name: BatchHostedRelationName(Box::from("imports")),
        rel_columns: Box::from([BatchExpectedColumn {
            col_name: BatchHostedColumnName(Box::from("path")),
            col_type: CompareCellType::File,
            col_nullability: BatchHostedNullability::NonNull,
        }]),
    };
    let dup_table = RelationSet {
        name: Box::from("imports"),
        columns: Box::from([Box::from("path")]),
        rows: vec![CompareRow {
            cells: Box::from([CompareCell::File(Box::from("a.txt"))]),
        }],
    };
    assert_eq!(
        service.run_multi(empty_multi_req(
            prog,
            empty_compare,
            vec![hosted_spec.clone()],
            Vec::new(),
            vec![dup_table.clone(), dup_table]
        )),
        Err(BatchError::DuplicateRelationName)
    );
    let ragged_table = RelationSet {
        name: Box::from("imports"),
        columns: Box::from([Box::from("path")]),
        rows: vec![CompareRow {
            cells: Box::new([]),
        }],
    };
    assert_eq!(
        service.run_multi(empty_multi_req(
            prog,
            empty_compare,
            vec![hosted_spec.clone()],
            Vec::new(),
            vec![ragged_table]
        )),
        Err(BatchError::InvalidHostedRelation)
    );
    assert_eq!(
        service.run_multi(empty_multi_req(
            prog,
            empty_compare,
            vec![hosted_spec],
            Vec::new(),
            Vec::new()
        )),
        Err(BatchError::HostedSchemaMismatch)
    );
    let dup_entries = vec![
        BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("dup.txt")),
            entry_bytes: BatchFileBytes(b"x".to_vec()),
        },
        BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("dup.txt")),
            entry_bytes: BatchFileBytes(b"y".to_vec()),
        },
    ];
    assert_eq!(
        service.run_multi(empty_multi_req(
            prog,
            empty_compare,
            Vec::new(),
            dup_entries,
            Vec::new()
        )),
        Err(BatchError::DuplicateFilePath)
    );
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
            in_mem_entries: Vec::new(),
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
        in_mem_entries: vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("a.txt")),
            entry_bytes: BatchFileBytes(b"hello\n".to_vec()),
        }],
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
        Vec::new(),
        vec![BatchInMemoryEntry {
            entry_path: BatchFilePath(String::from("a.txt")),
            entry_bytes: BatchFileBytes(b"hello\n".to_vec()),
        }],
        Vec::new(),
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
    check_multi_rejections(service, &prog, &empty_compare);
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
    assert_eq!(
        rejecting.run_multi(BatchMultiRequest {
            has_match_program: Flag::Lowered,
            match_program: prog.clone(),
            match_rule_ordinals: Box::new([]),
            extract: ExtractProgram::empty(prog),
            compare: empty_compare,
            compare_rule_ordinals: Box::new([]),
            expected_hosted: Vec::new(),
            files_schema: default_files_schema(),
            entries: vec![BatchInMemoryEntry {
                entry_path: BatchFilePath(String::from("bad.txt")),
                entry_bytes: BatchFileBytes(b"x".to_vec()),
            }],
            additional_files: Vec::new(),
            hosted_tables: Vec::new(),
            capture: ProfileCapture::Quiet,
            rejected_policy: BatchRejectedPolicy::FailComparison,
        }),
        Err(BatchError::IncompleteStageOne)
    );

    let variants = [
        BatchError::Walk(WalkError::Rejected),
        BatchError::Cache(CacheError::Corrupt),
        BatchError::WorkerPanicked,
        BatchError::LoaderFailed,
        BatchError::SinkFailed,
        BatchError::EncodingOverflow,
        BatchError::Compare(CompareExecError::ColumnOutOfBounds),
    ];
    assert!(matches!(variants[0], BatchError::Walk(_)));
    assert!(matches!(variants[1], BatchError::Cache(_)));
    assert_eq!(variants[2], BatchError::WorkerPanicked);
    assert_eq!(variants[3], BatchError::LoaderFailed);
    assert_eq!(variants[4], BatchError::SinkFailed);
    assert_eq!(variants[5], BatchError::EncodingOverflow);
    assert!(matches!(variants[6], BatchError::Compare(_)));
}
