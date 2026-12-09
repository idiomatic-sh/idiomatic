//! Pipeline lifecycle and behavioral proofs for [`super::use_case::QueryUseCaseImpl`].
//!
//! Covers cold execution, unchanged warm cache replay, single-file edit invalidation, failed
//! cache publication, bounded `SessionCache` retention, serial vs parallel equivalence, refused
//! requests/rules, cache store read failures, and all [`super::errors::QueryError`] variants.

use super::errors::QueryError;
use super::fixtures::{
    ScanBehavior, broken_query, build_use_case, given_request, line_count_query, named_query,
    rule_id,
};
use super::interface::QueryUseCase as _;
use crate::application::pipeline::constants::SESSION_CACHE;
use crate::application::pipeline::errors::PipelineError;
use crate::application::pipeline::service::{session_cache_len, session_cache_put};
use crate::application::pipeline::types::{CaseSource, CorpusQueryRequest, Port, SessionCache};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::admit::types::{HostRowNumber, SourceLanguage};
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::types::{Cell, Slot};
use crate::domain::route::types::SourceText;
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::fixtures::fake::CacheFake;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::corpus::types::{FileExecutable, FileSize, ReadFailure};
use crate::outbound::memory::types::MemoryBytes;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use crate::outbound::scheduler::types::WorkerCount;
use ryo_engine::ProviderFault;
use ryo_language::FilePath;
use ryo_plan::WrittenText;
use ryo_programs::programs;
use ryo_relations::{HostColumnName, HostKind, HostRelationName, LanguageName};
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_symbols::{FrozenDictionary, TextId};
use ryo_table::Count;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

/// Distinct lifecycle scenario executed by [`subject`].
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Cold run executes load + scan and emits one row per file.
    ColdRunEmitsRows,
    /// Unchanged second run hits warm cache without calling load or scan again.
    WarmReplaySkipsLoadAndScan,
    /// Editing one file invalidates warm cache and re-evaluates with updated output.
    SingleFileEditInvalidatesCache,
    /// Failed cache publication still returns computed rows cleanly.
    FailedPublishReturnsComputedRows,
    /// Bounded session cache retains at most `SESSION_CACHE` entries.
    BoundedSessionCacheCap,
    /// Serial (1 worker) and parallel (4 workers) produce identical sorted rows.
    SerialEqualsParallel,
    /// Unknown named source language refuses only that request in a mixed batch.
    UnknownSourceLanguageRefused,
    /// Refused query with spanned attribution yields `QueryError::Rule`.
    SpannedRuleRefusal,
    /// Cache store read failure refuses runnable requests with `QueryError::Execution`.
    CacheLookupFailure,
    /// Duplicate host relation maps to `QueryError::DuplicateHostRelation`.
    MapDuplicateHostRelation,
    /// Host cell kind mismatch maps to `QueryError::HostCellKind`.
    MapHostCellKind,
    /// Host row width mismatch maps to `QueryError::HostRowWidth`.
    MapHostRowWidth,
    /// Corpus I/O failure maps to `QueryError::Io`.
    MapIo,
    /// Memory budget exhaustion maps to `QueryError::MemoryBudgetExceeded`.
    MapMemoryBudgetExceeded,
    /// Missing rule parameter maps to `QueryError::MissingParameter`.
    MapMissingParameter,
    /// Invalid observation binding maps to `QueryError::ObservationBindings`.
    MapObservationBindings,
    /// Observation execution fault maps to `QueryError::ObservationExecution`.
    MapObservationExecution,
    /// Non-UTF-8 path maps to `QueryError::PathNotText`.
    MapPathNotText,
    /// Unusable project path maps to `QueryError::ProjectPath`.
    MapProjectPath,
    /// Language provider fault maps to `QueryError::Provider`.
    MapProvider,
    /// Oversized input maps to `QueryError::TooLarge`.
    MapTooLarge,
    /// Unspanned rule refusal maps to `QueryError::Unrunnable`.
    MapUnrunnable,
}

/// Observable summary compared by value in `Expect::Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OutcomeSummary {
    /// Decoded numeric subjects in deterministic sorted order.
    numbers: Vec<i64>,
    /// Load invocations observed during the checked phase.
    load_calls: usize,
    /// Scan invocations observed during the checked phase.
    scan_calls: usize,
}

/// Builds a deterministic request with one `line_count` rule over `sources`.
fn single_rule_request(sources: Vec<(&str, &str)>) -> CorpusQueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from("r1".to_owned())),
        named_query(line_count_query()),
    );
    let case_sources = sources
        .into_iter()
        .map(|(path, text)| CaseSource {
            path: FilePath::from(path.to_owned()),
            text: SourceText::from(text),
            executable: FileExecutable::PosixNotExecutable,
        })
        .collect();
    given_request(rules, case_sources)
}

/// Extracts sorted integer subjects from a `QueryReport`.
fn sorted_numbers(report: &crate::application::pipeline::types::QueryReport) -> Vec<i64> {
    let mut out: Vec<i64> = report
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            Slot::Value(Cell::Number(num)) => Some(i64::from(num)),
            Slot::Value(
                Cell::File(_) | Cell::Node(_) | Cell::Span(_) | Cell::Symbol(_) | Cell::Flag(_),
            )
            | Slot::Nothing => None,
        })
        .collect();
    out.sort_unstable();
    out
}

/// Builds the canonical spanned [`RefusedQuery`] used for refusal cases.
fn spanned_refusal() -> RefusedQuery {
    RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from("syntax fault".to_owned()),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(6_usize),
        },
        origin: Attribution::Unlocated,
    }
}

/// Executes one lifecycle scenario and answers its typed [`OutcomeSummary`] or [`QueryError`].
fn subject(scenario: Scenario) -> Result<OutcomeSummary, QueryError> {
    match scenario {
        Scenario::ColdRunEmitsRows => run_cold_scenario(),
        Scenario::WarmReplaySkipsLoadAndScan => run_warm_replay_scenario(),
        Scenario::SingleFileEditInvalidatesCache => run_single_file_edit_scenario(),
        Scenario::FailedPublishReturnsComputedRows => run_failed_publish_scenario(),
        Scenario::BoundedSessionCacheCap => Ok(run_bounded_cache_scenario()),
        Scenario::SerialEqualsParallel => run_serial_equals_parallel_scenario(),
        Scenario::UnknownSourceLanguageRefused => run_unknown_language_scenario(),
        Scenario::SpannedRuleRefusal => run_spanned_refusal_scenario(),
        Scenario::CacheLookupFailure => run_cache_lookup_failure_scenario(),
        Scenario::MapDuplicateHostRelation => {
            Err(QueryError::from(PipelineError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            }))
        }
        Scenario::MapHostCellKind => Err(QueryError::from(PipelineError::HostCellKind {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("col".to_owned()),
            expected: HostKind::Number,
        })),
        Scenario::MapHostRowWidth => Err(QueryError::from(PipelineError::HostRowWidth {
            relation: HostRelationName::from("rel".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(2_usize),
            given: Count::from(1_usize),
        })),
        Scenario::MapIo => Err(QueryError::from(PipelineError::Io {
            what: Port::Corpus,
            reason: ReadFailure::from("denied".to_owned()),
        })),
        Scenario::MapMemoryBudgetExceeded => {
            Err(QueryError::from(PipelineError::MemoryBudgetExceeded {
                used: MemoryBytes::from(900_u64),
                budget: MemoryBytes::from(500_u64),
                plans: vec![rule_id(WrittenText::from("r1".to_owned()))],
            }))
        }
        Scenario::MapMissingParameter => Err(QueryError::from(PipelineError::MissingParameter {
            id: rule_id(WrittenText::from("r1".to_owned())),
        })),
        Scenario::MapObservationBindings => {
            Err(QueryError::from(PipelineError::ObservationBindings {
                reason: Message::from("obs bind"),
            }))
        }
        Scenario::MapObservationExecution => {
            Err(QueryError::from(PipelineError::ObservationExecution {
                reason: Message::from("obs exec"),
            }))
        }
        Scenario::MapPathNotText => Err(QueryError::from(PipelineError::PathNotText {
            path: PathBuf::from("/bad"),
        })),
        Scenario::MapProjectPath => Err(QueryError::from(PipelineError::ProjectPath {
            path: FilePath::from("bad".to_owned()),
        })),
        Scenario::MapProvider => Err(QueryError::from(PipelineError::Provider {
            provider: LanguageName::from("sample".to_owned()),
            code: ProviderFault::SpanOutsideFile,
        })),
        Scenario::MapTooLarge => Err(QueryError::from(PipelineError::TooLarge {
            size: FileSize::from(100_u64),
            budget: FileSize::from(50_u64),
        })),
        Scenario::MapUnrunnable => Err(QueryError::from(PipelineError::Unrunnable {
            id: rule_id(WrittenText::from("r1".to_owned())),
            reason: Message::from("unrunnable"),
        })),
    }
}

/// Cold run executes load and scan once and returns sorted numeric answers.
fn run_cold_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("a.txt", "hello"), ("b.txt", "world!")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

/// Warm replay on a fresh use case sharing the cache skips load and scan.
fn run_warm_replay_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let req = single_rule_request(vec![("a.txt", "abc"), ("b.txt", "defgh")]);
    let first = build_use_case(
        WorkerCount::from(1_u32),
        cache.clone(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let _cold = first.use_case.query(vec![req.clone()]).remove(0_usize)?;

    let warm = build_use_case(
        WorkerCount::from(1_u32),
        cache,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let report = warm.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: warm.loads.load(Ordering::SeqCst),
        scan_calls: warm.scans.load(Ordering::SeqCst),
    })
}

/// Editing one file invalidates the scope key and recomputes the updated answer.
fn run_single_file_edit_scenario() -> Result<OutcomeSummary, QueryError> {
    let cache = CacheFake::new();
    let first = build_use_case(
        WorkerCount::from(1_u32),
        cache.clone(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let _cold = first
        .use_case
        .query(vec![single_rule_request(vec![
            ("a.txt", "abc"),
            ("b.txt", "def"),
        ])])
        .remove(0_usize)?;

    let second = build_use_case(
        WorkerCount::from(1_u32),
        cache,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let edited = second
        .use_case
        .query(vec![single_rule_request(vec![
            ("a.txt", "abc"),
            ("b.txt", "def1234567"),
        ])])
        .remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&edited),
        load_calls: second.loads.load(Ordering::SeqCst),
        scan_calls: second.scans.load(Ordering::SeqCst),
    })
}

/// Failed cache publication never discards computed answers.
fn run_failed_publish_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing_keep = CacheFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        failing_keep,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("only.txt", "1234")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: harness.loads.load(Ordering::SeqCst),
        scan_calls: harness.scans.load(Ordering::SeqCst),
    })
}

/// Bounded `SessionCache` caps retained entries at `SESSION_CACHE`.
fn run_bounded_cache_scenario() -> OutcomeSummary {
    let cache = SessionCache::default();
    let dummy = programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    );
    let total = SESSION_CACHE.saturating_add(4_usize);
    for idx in 0_usize..total {
        let mut key = [0_u8; 16];
        let raw = u64::try_from(idx).unwrap_or(u64::MAX).to_le_bytes();
        if let Some(prefix) = key.get_mut(..8_usize) {
            prefix.copy_from_slice(&raw);
        }
        session_cache_put(&cache, DigestKey(key), dummy.clone());
    }
    let retained = i64::try_from(usize::from(session_cache_len(&cache))).unwrap_or(i64::MAX);
    OutcomeSummary {
        numbers: vec![retained],
        load_calls: 0_usize,
        scan_calls: 0_usize,
    }
}

/// Serial and multi-worker parallel runs emit identical sorted answers.
fn run_serial_equals_parallel_scenario() -> Result<OutcomeSummary, QueryError> {
    let sources = vec![
        ("f1.txt", "a"),
        ("f2.txt", "bb"),
        ("f3.txt", "ccc"),
        ("f4.txt", "dddd"),
        ("f5.txt", "eeeee"),
    ];
    let serial = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let parallel = build_use_case(
        WorkerCount::from(4_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let serial_rep = serial
        .use_case
        .query(vec![single_rule_request(sources.clone())])
        .remove(0_usize)?;
    let parallel_rep = parallel
        .use_case
        .query(vec![single_rule_request(sources)])
        .remove(0_usize)?;
    let serial_nums = sorted_numbers(&serial_rep);
    let parallel_nums = sorted_numbers(&parallel_rep);
    let equivalent = usize::from(serial_nums == parallel_nums);
    Ok(OutcomeSummary {
        numbers: parallel_nums,
        load_calls: equivalent,
        scan_calls: parallel.scans.load(Ordering::SeqCst),
    })
}

/// Unknown named source language refuses only the bad slot in a mixed batch.
fn run_unknown_language_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let mut bad_req = single_rule_request(vec![("a.txt", "hi")]);
    bad_req.source_language = SourceLanguage::Named(LanguageName::from("unknown".to_owned()));
    let good_req = single_rule_request(vec![("b.txt", "ok")]);
    let mut results = harness.use_case.query(vec![good_req, bad_req]);
    let _good = results.remove(0_usize)?;
    let bad = results.remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&bad),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Broken rule delegates to `RefusalPort` and surfaces `QueryError::Rule`.
fn run_spanned_refusal_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        CacheFake::new(),
        RefusalFake::answering(Refusal::Spanned(spanned_refusal())),
        ScanBehavior::EmitByteLength,
    );
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        rule_id(WrittenText::from("bad_rule".to_owned())),
        named_query(broken_query()),
    );
    let req = given_request(
        rules,
        vec![CaseSource {
            path: FilePath::from("a.txt".to_owned()),
            text: SourceText::from("x"),
            executable: FileExecutable::PosixNotExecutable,
        }],
    );
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Unreadable cache store fails the lookup with `QueryError::Execution`.
fn run_cache_lookup_failure_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing = CacheFake::failing_read(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache store unreadable"),
    });
    let harness = build_use_case(
        WorkerCount::from(1_u32),
        failing,
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let req = single_rule_request(vec![("a.txt", "hi")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Builds the complete lifecycle case table verified by the `pipeline@0.1.0` runners.
fn cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("cold_run_loads_scans_and_emits_rows"),
            word: Word::Succeeds,
            input: || Scenario::ColdRunEmitsRows,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![5_i64, 6_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("unchanged_warm_replay_skips_load_and_scan"),
            word: Word::Succeeds,
            input: || Scenario::WarmReplaySkipsLoadAndScan,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![3_i64, 5_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("single_file_edit_invalidates_warm_cache"),
            word: Word::Succeeds,
            input: || Scenario::SingleFileEditInvalidatesCache,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![3_i64, 10_i64],
                load_calls: 1_usize,
                scan_calls: 2_usize,
            }),
        },
        Case {
            name: CaseName("failed_cache_publication_returns_computed_rows"),
            word: Word::Succeeds,
            input: || Scenario::FailedPublishReturnsComputedRows,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![4_i64],
                load_calls: 1_usize,
                scan_calls: 1_usize,
            }),
        },
        Case {
            name: CaseName("bounded_session_cache_caps_at_session_cache_constant"),
            word: Word::Succeeds,
            input: || Scenario::BoundedSessionCacheCap,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![64_i64],
                load_calls: 0_usize,
                scan_calls: 0_usize,
            }),
        },
        Case {
            name: CaseName("serial_and_parallel_produce_identical_outcomes"),
            word: Word::Succeeds,
            input: || Scenario::SerialEqualsParallel,
            expect: Expect::Value(OutcomeSummary {
                numbers: vec![1_i64, 2_i64, 3_i64, 4_i64, 5_i64],
                load_calls: 1_usize,
                scan_calls: 5_usize,
            }),
        },
        Case {
            name: CaseName("unknown_source_language_refuses_only_that_slot"),
            word: Word::Refuses,
            input: || Scenario::UnknownSourceLanguageRefused,
            expect: Expect::Error(QueryError::SourceLanguage {
                name: LanguageName::from("unknown".to_owned()),
            }),
        },
        Case {
            name: CaseName("refused_rule_with_spanned_attribution_returns_rule_error"),
            word: Word::Refuses,
            input: || Scenario::SpannedRuleRefusal,
            expect: Expect::Error(QueryError::Rule {
                id: rule_id(WrittenText::from("bad_rule".to_owned())),
                error: spanned_refusal(),
            }),
        },
        Case {
            name: CaseName("unreadable_cache_store_fails_runnable_request"),
            word: Word::Fails,
            input: || Scenario::CacheLookupFailure,
            expect: Expect::Error(QueryError::Execution {
                reason: Message::from("cache store unreadable"),
            }),
        },
    ]
    .into_iter()
    .chain(error_mapping_cases())
    .collect()
}

/// Builds the remaining [`QueryError`] variant mapping cases verified by `refuses` and `fails`.
fn error_mapping_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("duplicate_host_relation_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapDuplicateHostRelation,
            expect: Expect::Error(QueryError::DuplicateHostRelation {
                name: HostRelationName::from("dup".to_owned()),
            }),
        },
        Case {
            name: CaseName("host_cell_kind_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapHostCellKind,
            expect: Expect::Error(QueryError::HostCellKind {
                relation: HostRelationName::from("rel".to_owned()),
                row: HostRowNumber::from(0_usize),
                column: HostColumnName::from("col".to_owned()),
                expected: HostKind::Number,
            }),
        },
        Case {
            name: CaseName("host_row_width_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapHostRowWidth,
            expect: Expect::Error(QueryError::HostRowWidth {
                relation: HostRelationName::from("rel".to_owned()),
                row: HostRowNumber::from(0_usize),
                expected: Count::from(2_usize),
                given: Count::from(1_usize),
            }),
        },
        Case {
            name: CaseName("corpus_io_fails"),
            word: Word::Fails,
            input: || Scenario::MapIo,
            expect: Expect::Error(QueryError::Io {
                what: Port::Corpus,
                reason: ReadFailure::from("denied".to_owned()),
            }),
        },
        Case {
            name: CaseName("memory_budget_exceeded_fails"),
            word: Word::Fails,
            input: || Scenario::MapMemoryBudgetExceeded,
            expect: Expect::Error(QueryError::MemoryBudgetExceeded {
                used: MemoryBytes::from(900_u64),
                budget: MemoryBytes::from(500_u64),
                plans: vec![rule_id(WrittenText::from("r1".to_owned()))],
            }),
        },
        Case {
            name: CaseName("missing_parameter_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapMissingParameter,
            expect: Expect::Error(QueryError::MissingParameter {
                id: rule_id(WrittenText::from("r1".to_owned())),
            }),
        },
    ]
    .into_iter()
    .chain(runtime_error_mapping_cases())
    .collect()
}

/// Builds the remaining runtime/path/provider [`QueryError`] mapping cases.
fn runtime_error_mapping_cases() -> Vec<Case<Scenario, OutcomeSummary, QueryError>> {
    vec![
        Case {
            name: CaseName("observation_bindings_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapObservationBindings,
            expect: Expect::Error(QueryError::ObservationBindings {
                reason: Message::from("obs bind"),
            }),
        },
        Case {
            name: CaseName("observation_execution_fails"),
            word: Word::Fails,
            input: || Scenario::MapObservationExecution,
            expect: Expect::Error(QueryError::ObservationExecution {
                reason: Message::from("obs exec"),
            }),
        },
        Case {
            name: CaseName("path_not_text_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapPathNotText,
            expect: Expect::Error(QueryError::PathNotText {
                path: PathBuf::from("/bad"),
            }),
        },
        Case {
            name: CaseName("project_path_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapProjectPath,
            expect: Expect::Error(QueryError::ProjectPath {
                path: FilePath::from("bad".to_owned()),
            }),
        },
        Case {
            name: CaseName("provider_fault_fails"),
            word: Word::Fails,
            input: || Scenario::MapProvider,
            expect: Expect::Error(QueryError::Provider {
                provider: LanguageName::from("sample".to_owned()),
                code: ProviderFault::SpanOutsideFile,
            }),
        },
        Case {
            name: CaseName("too_large_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapTooLarge,
            expect: Expect::Error(QueryError::TooLarge {
                size: FileSize::from(100_u64),
                budget: FileSize::from(50_u64),
            }),
        },
        Case {
            name: CaseName("unrunnable_rule_refuses"),
            word: Word::Refuses,
            input: || Scenario::MapUnrunnable,
            expect: Expect::Error(QueryError::Unrunnable {
                id: rule_id(WrittenText::from("r1".to_owned())),
                reason: Message::from("unrunnable"),
            }),
        },
    ]
}

#[test]
fn succeeds() {
    run(&cases(), Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(&cases(), Word::Refuses, subject);
}

#[test]
fn fails() {
    run(&cases(), Word::Fails, subject);
}
