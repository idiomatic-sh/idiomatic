//! Pipeline lifecycle and behavioral proofs for [`super::use_case::QueryUseCaseImpl`].
//!
//! Covers cold execution, unchanged warm cache replay, single-file edit invalidation, failed
//! cache publication, bounded `SessionCache` retention, serial vs parallel equivalence, refused
//! requests/rules, and cache store read failures via `crate::cases`.

use super::errors::QueryError;
use super::fixtures::{
    ScanBehavior, broken_query, build_use_case, given_request, line_count_query, named_query,
    rule_id,
};
use super::interface::QueryUseCase as _;
use crate::application::pipeline::constants::SESSION_CACHE;
use crate::application::pipeline::service::{session_cache_len, session_cache_put};
use crate::application::pipeline::types::SessionCache;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::admit::types::SourceLanguage;
use crate::domain::answer_codec::types::DigestKey;
use crate::domain::decode::types::{Cell, Slot};
use crate::outbound::cache::errors::CacheError;
use crate::outbound::cache::types::{CacheDirectory, CacheFailure};
use crate::outbound::kept_run::fixtures::fake::KeptRunFake;
use crate::outbound::query_headings::types::Message;
use crate::outbound::refusal::fixtures::fake::RefusalFake;
use crate::outbound::refusal::types::Refusal;
use ryo_programs::programs;
use ryo_relations::LanguageName;
use ryo_ryoql::{Attribution, ByteOffset, QuerySpan, RefusalMessage, RefusedKind, RefusedQuery};
use ryo_symbols::{FrozenDictionary, TextId};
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
fn single_rule_request(
    sources: Vec<(&str, &str)>,
) -> crate::application::pipeline::types::QueryRequest {
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(rule_id("r1"), named_query(line_count_query()));
    given_request(rules, sources)
}

/// Extracts sorted integer subjects from a `QueryReport`.
fn sorted_numbers(report: &crate::application::pipeline::types::QueryReport) -> Vec<i64> {
    let mut out: Vec<i64> = report
        .rows
        .iter()
        .filter_map(|row| match row.subject {
            Slot::Value(Cell::Number(num)) => Some(num),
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
    }
}

/// Cold run executes load and scan once and returns sorted numeric answers.
fn run_cold_scenario() -> Result<OutcomeSummary, QueryError> {
    let harness = build_use_case(
        1_u32,
        KeptRunFake::new(),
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
    let kept = KeptRunFake::new();
    let req = single_rule_request(vec![("a.txt", "abc"), ("b.txt", "defgh")]);
    let first = build_use_case(
        1_u32,
        kept.clone(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let _cold = first.use_case.query(vec![req.clone()]).remove(0_usize)?;

    let warm = build_use_case(
        1_u32,
        kept,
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
    let kept = KeptRunFake::new();
    let first = build_use_case(
        1_u32,
        kept.clone(),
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
        1_u32,
        kept,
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
    let failing_keep = KeptRunFake::failing_keep(CacheError::Unwritable {
        directory: CacheDirectory::from(PathBuf::from("/readonly")),
        reason: CacheFailure::from("disk full"),
    });
    let harness = build_use_case(
        1_u32,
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
    let retained = i64::try_from(session_cache_len(&cache)).unwrap_or(i64::MAX);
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
        1_u32,
        KeptRunFake::new(),
        RefusalFake::unspanned(),
        ScanBehavior::EmitByteLength,
    );
    let parallel = build_use_case(
        4_u32,
        KeptRunFake::new(),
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
        1_u32,
        KeptRunFake::new(),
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
        1_u32,
        KeptRunFake::new(),
        RefusalFake::answering(Refusal::Spanned(spanned_refusal())),
        ScanBehavior::EmitByteLength,
    );
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(rule_id("bad_rule"), named_query(broken_query()));
    let req = given_request(rules, vec![("a.txt", "x")]);
    let report = harness.use_case.query(vec![req]).remove(0_usize)?;
    Ok(OutcomeSummary {
        numbers: sorted_numbers(&report),
        load_calls: 0_usize,
        scan_calls: 0_usize,
    })
}

/// Unreadable cache store fails the lookup with `QueryError::Execution`.
fn run_cache_lookup_failure_scenario() -> Result<OutcomeSummary, QueryError> {
    let failing = KeptRunFake::failing_lookup(CacheError::Unreadable {
        directory: CacheDirectory::from(PathBuf::from("/broken")),
        reason: CacheFailure::from("cache store unreadable"),
    });
    let harness = build_use_case(
        1_u32,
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
                id: rule_id("bad_rule"),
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
