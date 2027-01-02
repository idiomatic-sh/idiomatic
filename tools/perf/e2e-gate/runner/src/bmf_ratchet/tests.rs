//! Unit and contract tests for the 14-language deterministic BMF ratchet.

use super::fixtures::{
    JSON_VACUUM_EXPECTATION, PYTHON_EXPECTATION, WorkloadExpectation, synth_json_vacuum_fixture,
};
use super::verify::{
    SyntaxTreePointKind, WorkloadObserved, canonical_findings_dedup_digest,
    classify_syntax_tree_point, verify_stage_instrumentation, verify_workload_expectation,
};
use super::*;
use ryo_sdk::query::{ByteSpan, QueryResult, Span};
use std::collections::BTreeSet;

#[test]
fn bmf_ratchet_emits_valid_deterministic_asymptote_bmf() {
    let first = collect_bmf_ratchet().expect("first bmf-ratchet run");
    let second = collect_bmf_ratchet().expect("second bmf-ratchet run");

    assert_eq!(first.len(), 14);
    let expected_benches = [
        "e2e-ratchet/bash",
        "e2e-ratchet/css",
        "e2e-ratchet/elixir",
        "e2e-ratchet/go",
        "e2e-ratchet/haskell",
        "e2e-ratchet/html",
        "e2e-ratchet/json-vacuum",
        "e2e-ratchet/markdown",
        "e2e-ratchet/python",
        "e2e-ratchet/rust",
        "e2e-ratchet/sql",
        "e2e-ratchet/toml",
        "e2e-ratchet/typescript",
        "e2e-ratchet/yaml-vacuum",
    ];
    for expected_bench in expected_benches {
        let m1 = first
            .get(expected_bench)
            .unwrap_or_else(|| panic!("missing benchmark {expected_bench}"));
        let m2 = second
            .get(expected_bench)
            .unwrap_or_else(|| panic!("missing benchmark {expected_bench} on rerun"));

        for expected_measure in [
            "alloc_count",
            "alloc_bytes",
            "alloc_bytes_per_source_byte",
            "allocs_per_kb",
            "anchor_dispatches",
            "dispatches_per_1k_nodes",
            "nodes_visited",
            "parse_calls",
            "semantic_calls",
        ] {
            let v1 = m1
                .get(expected_measure)
                .unwrap_or_else(|| panic!("missing {expected_bench}/{expected_measure}"))
                .value;
            let v2 = m2
                .get(expected_measure)
                .unwrap_or_else(|| panic!("missing {expected_bench}/{expected_measure} on rerun"))
                .value;
            assert!(
                v1.is_finite() && v1 >= 0.0,
                "{expected_bench}/{expected_measure} invalid: {v1}"
            );
            assert_eq!(
                v1, v2,
                "{expected_bench}/{expected_measure} must be deterministic across runs"
            );
        }

        assert!(
            m1["alloc_count"].value > 0.0,
            "{expected_bench} recorded 0 allocs"
        );
        assert!(
            m1["alloc_bytes"].value > 0.0,
            "{expected_bench} recorded 0 alloc bytes"
        );
        assert!(
            m1["nodes_visited"].value > 0.0,
            "{expected_bench} recorded 0 nodes_visited"
        );
        assert!(
            m1["anchor_dispatches"].value > 0.0,
            "{expected_bench} recorded 0 anchor_dispatches"
        );
        assert_eq!(
            m1["parse_calls"].value, 1.0,
            "{expected_bench} expected exactly 1 parse call on 1-file workload"
        );
    }

    // Verify SQL scope resolution is honestly tracked in semantic_calls (never silently dropped).
    assert!(
        first["e2e-ratchet/sql"]["semantic_calls"].value >= 1.0,
        "sql workload must record SqlPoint::Scope in semantic_calls"
    );

    // Verify JSON wire format matches Asymptote's MetricsSchema exactly (no unknown fields).
    let text = serde_json::to_string_pretty(&first).expect("serialize BMF");
    let parsed: BTreeMap<String, BTreeMap<String, BTreeMap<String, f64>>> =
        serde_json::from_str(&text).expect("parse BMF");
    for (bench, measures) in &parsed {
        assert!(!bench.is_empty());
        for (name, fields) in measures {
            assert!(!name.is_empty());
            assert_eq!(fields.len(), 1);
            let val = fields["value"];
            assert!(val.is_finite() && val >= 0.0);
        }
    }
}

#[test]
fn classify_syntax_tree_point_covers_all_14_adapters_and_fails_closed_on_unknown() {
    // Parse points across all 14 language adapters.
    for point in [
        "ryo_bash::outbound::syntax_tree::adapters::flat_tree::adapter.parse",
        "ryo_css::outbound::syntax_tree::adapters::cssparser_tree::types.parse",
        "ryo_elixir::outbound::syntax_tree::adapters::ts_tree::types.parse",
        "ryo_go::outbound::syntax_tree::adapters::ts_go::types.parse",
        "ryo_haskell::outbound::syntax_tree::adapters::ts_tree::types.parse",
        "ryo_html::outbound::syntax_tree::adapters::html5gum_tree::types.parse",
        "ryo_json::outbound::syntax_tree::adapters::jsonc_tree::types.parse",
        "ryo_markdown::outbound::syntax_tree::adapters::pulldown_tree::types.parse",
        "ryo_python::outbound::syntax_tree::adapters::ruff_tree::types.parse",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.parse",
        "ryo_sql::outbound::syntax_tree::adapters::sqlparser_tree::types.parse",
        "ryo_toml::outbound::syntax_tree::adapters::toml_tree::types.parse",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.parse",
        "ryo_yaml::outbound::syntax_tree::adapters::ts_yaml::types.parse",
    ] {
        assert_eq!(
            classify_syntax_tree_point(point),
            SyntaxTreePointKind::Parse,
            "expected Parse for {point}"
        );
    }

    // Semantic / scope / binding / qualified / CFG / flow points across adapters.
    for point in [
        "ryo_bash::outbound::syntax_tree::adapters::flat_tree::adapter.bindings",
        "ryo_elixir::outbound::syntax_tree::adapters::ts_tree::types.bindings",
        "ryo_elixir::outbound::syntax_tree::adapters::ts_tree::types.qualified",
        "ryo_go::outbound::syntax_tree::adapters::ts_go::types.bindings",
        "ryo_go::outbound::syntax_tree::adapters::ts_go::types.qualified",
        "ryo_haskell::outbound::syntax_tree::adapters::ts_tree::types.bindings",
        "ryo_haskell::outbound::syntax_tree::adapters::ts_tree::types.qualified",
        "ryo_html::outbound::syntax_tree::adapters::html5gum_tree::types.bindings",
        "ryo_python::outbound::syntax_tree::adapters::ruff_tree::types.semantic",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.bindings",
        "ryo_sql::outbound::syntax_tree::adapters::sqlparser_tree::types.scope",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.semantic",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.cfg",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.flow",
    ] {
        assert_eq!(
            classify_syntax_tree_point(point),
            SyntaxTreePointKind::Semantic,
            "expected Semantic for {point}"
        );
    }

    // Known non-work metadata/comment/token/path/pointer points across adapters.
    for point in [
        "ryo_css::outbound::syntax_tree::adapters::cssparser_tree::types.tokens",
        "ryo_markdown::outbound::syntax_tree::adapters::pulldown_tree::types.tokens",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.directives",
        "ryo_toml::outbound::syntax_tree::adapters::toml_tree::types.paths",
        "ryo_yaml::outbound::syntax_tree::adapters::ts_yaml::types.pointer",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.dialect",
        "ryo_typescript::outbound::syntax_tree::adapters::oxc_tree::types.identity",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.provider_identity",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.capabilities",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.comments",
        "ryo_rust::outbound::syntax_tree::adapters::ra_tree::adapter.storage",
    ] {
        assert_eq!(
            classify_syntax_tree_point(point),
            SyntaxTreePointKind::KnownNonWork,
            "expected KnownNonWork for {point}"
        );
    }

    // Non-syntax-tree engine/walk points stay outside syntax_tree classification.
    assert_eq!(
        classify_syntax_tree_point("ryo_operators::direct_walk::service.walk"),
        SyntaxTreePointKind::NonSyntaxTree
    );

    // Unrecognized syntax_tree suffix must fail closed instead of silently dropping to 0.
    assert_eq!(
        classify_syntax_tree_point(
            "ryo_sql::outbound::syntax_tree::adapters::sqlparser_tree::types.new_unclassified_pass"
        ),
        SyntaxTreePointKind::Unknown
    );
}

#[test]
fn workload_expectation_rejects_partial_hits_duplicates_wrong_files_or_missing_rules() {
    use ryo_sdk::query::{ByteOffset, RuleId};

    let valid = WorkloadObserved {
        file_name: "ratchet.py",
        files_evaluated: 1,
        rules_compiled: 418,
        dedup_hits: PYTHON_EXPECTATION.expected_dedup_hits,
        sha256_dedup: PYTHON_EXPECTATION.expected_sha256_dedup,
        nodes_visited: PYTHON_EXPECTATION.min_nodes_visited,
        anchor_dispatches: PYTHON_EXPECTATION.min_anchor_dispatches,
    };
    assert!(verify_workload_expectation(&valid, PYTHON_EXPECTATION).is_ok());

    // Emitting 80 copies of 1 valid finding must fail immediately.
    let dup_hit = QueryResult {
        rule: RuleId::from("F401"),
        file: FilePath::from("ratchet.py"),
        span: Span::Range(ByteSpan {
            start: ByteOffset(0_u32),
            end: ByteOffset(9_u32),
        }),
        fields: Vec::new(),
    };
    let dup_80 = vec![dup_hit; 80];
    let (dedup_count, dup_sha) =
        canonical_findings_dedup_digest("ratchet.py", &dup_80).expect("digest");
    assert_eq!(dedup_count, 1);
    let err_dups = verify_workload_expectation(
        &WorkloadObserved {
            dedup_hits: dedup_count,
            sha256_dedup: &dup_sha,
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("80 copies of 1 finding must fail");
    assert!(err_dups.contains("unique canonical hits"), "{err_dups}");

    // Exact dedup count with wrong canonical digest must also fail closed.
    let err_sha = verify_workload_expectation(
        &WorkloadObserved {
            sha256_dedup: "0000000000000000000000000000000000000000000000000000000000000000",
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("wrong canonical finding digest must fail");
    assert!(err_sha.contains("sha256_dedup mismatch"), "{err_sha}");

    let err_files = verify_workload_expectation(
        &WorkloadObserved {
            files_evaluated: 0,
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("wrong file count must fail");
    assert!(err_files.contains("files"), "{err_files}");

    let err_rules = verify_workload_expectation(
        &WorkloadObserved {
            rules_compiled: 417,
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("missing rule must fail");
    assert!(err_rules.contains("rules"), "{err_rules}");

    let err_nodes = verify_workload_expectation(
        &WorkloadObserved {
            nodes_visited: PYTHON_EXPECTATION.min_nodes_visited - 1,
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("insufficient nodes_visited must fail");
    assert!(err_nodes.contains("AST nodes"), "{err_nodes}");

    let err_dispatches = verify_workload_expectation(
        &WorkloadObserved {
            anchor_dispatches: PYTHON_EXPECTATION.min_anchor_dispatches - 1,
            ..valid
        },
        PYTHON_EXPECTATION,
    )
    .expect_err("insufficient anchor_dispatches must fail");
    assert!(
        err_dispatches.contains("anchor dispatches"),
        "{err_dispatches}"
    );
}

#[test]
fn disconnected_instrumentation_fails_bmf_validation_loudly() {
    let err_empty_stages = verify_stage_instrumentation("ratchet.json", 0, 1, 10, 1024, 20, 2048)
        .expect_err("empty stages must fail loudly");
    assert!(
        err_empty_stages.contains("0 instrumented stages"),
        "{err_empty_stages}"
    );

    let err_zero_parse = verify_stage_instrumentation("ratchet.json", 3, 0, 10, 1024, 20, 2048)
        .expect_err("zero parse calls must fail loudly");
    assert!(
        err_zero_parse.contains("0 syntax_tree parse calls"),
        "{err_zero_parse}"
    );

    let err_zero_allocs = verify_stage_instrumentation("ratchet.json", 3, 1, 0, 0, 20, 2048)
        .expect_err("zero stage allocations must fail loudly");
    assert!(
        err_zero_allocs.contains("zero stage allocations"),
        "{err_zero_allocs}"
    );

    // End-to-end negative check: wiring an uninstrumented provider (`&provider` with Off)
    // against a fresh `ExclusiveProfiler` must fail closed instead of silently passing.
    let _alloc_guard = AllocTrackingGuard::enable();
    let spec = spec_for(PackLanguage::JsonVacuum);
    let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
    let rules = load_pack_rules(&pack, spec.fragment_prefix).expect("load json vacuum");
    let json_src = synth_json_vacuum_fixture();
    let disconnected_profiler = ExclusiveProfiler::default();
    let provider = ryo_json::factory::new(instrumentation::Off);
    let client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        &provider,
    );
    let err = measure_with_client(
        &disconnected_profiler,
        &client,
        WorkloadInput {
            rules,
            file_name: "ratchet.json",
            warmup_content: b"{}\n",
            content: json_src.as_bytes(),
            expect: JSON_VACUUM_EXPECTATION,
        },
    )
    .expect_err("disconnected instrumentation must fail measure_with_client loudly");
    assert!(
        err.contains("disconnected") || err.contains("0 instrumented stages"),
        "unexpected error: {err}"
    );
}

#[test]
fn omitted_zero_hit_rule_fails_bmf_validation_despite_identical_hits_and_digest() {
    let _alloc_guard = AllocTrackingGuard::enable();
    let spec = spec_for(PackLanguage::JsonVacuum);
    let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
    let all_rules = load_pack_rules(&pack, spec.fragment_prefix).expect("load json vacuum");
    assert_eq!(all_rules.len(), JSON_VACUUM_EXPECTATION.expected_rules);
    let json_src = synth_json_vacuum_fixture();

    let probe_provider = ryo_json::factory::new(instrumentation::Off);
    let probe_client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        &probe_provider,
    );
    let probe_prog = probe_client
        .compile(all_rules.clone())
        .expect("compile full json vacuum");
    let probe_report = probe_prog
        .query(Files::Memory(vec![SourceFile::from((
            FilePath::from("ratchet.json"),
            FileBytes(json_src.as_bytes().to_vec()),
        ))]))
        .expect("probe query");
    let hit_rule_ids: BTreeSet<&str> = probe_report
        .results
        .iter()
        .map(|r| r.rule.0.as_ref())
        .collect();
    let zero_hit_idx = all_rules
        .iter()
        .position(|rule| !hit_rule_ids.contains(rule.id.0.as_ref()))
        .expect("json-vacuum fixture must have at least one zero-hit rule");

    let mut reduced_rules = all_rules;
    let dropped = reduced_rules.remove(zero_hit_idx);
    assert_eq!(
        reduced_rules.len(),
        JSON_VACUUM_EXPECTATION.expected_rules - 1
    );

    let profiler = ExclusiveProfiler::default();
    let provider = ryo_json::factory::new(profiler.clone());
    let client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        Instrumented {
            languages: &provider,
            instruments: profiler.clone(),
        },
    );
    let err = measure_with_client(
        &profiler,
        &client,
        WorkloadInput {
            rules: reduced_rules,
            file_name: "ratchet.json",
            warmup_content: b"{}\n",
            content: json_src.as_bytes(),
            expect: JSON_VACUUM_EXPECTATION,
        },
    )
    .expect_err("omitting a zero-hit rule must fail BMF validation via rules_compiled");
    assert!(
        err.contains("compiled 50 rules (expected exact 51)"),
        "expected rules_compiled failure after dropping zero-hit rule `{}`: got {err}",
        dropped.id.0
    );
}

#[test]
fn measure_with_client_trusts_compiled_plan_rule_count_over_input_len_and_rejects_mismatched_hit_path()
 {
    use ryo_sdk::query::{ByteOffset, Error as SdkError, Program, RuleId};

    let bad_path_hit = QueryResult {
        rule: RuleId::from("F401"),
        file: FilePath::from("wrong_other_file.py"),
        span: Span::Range(ByteSpan {
            start: ByteOffset(0_u32),
            end: ByteOffset(5_u32),
        }),
        fields: Vec::new(),
    };
    let err_path = canonical_findings_dedup_digest("ratchet.py", &[bad_path_hit])
        .expect_err("mismatched hit file path must fail closed");
    assert!(
        err_path.contains("unexpected file path `wrong_other_file.py`"),
        "unexpected path error: {err_path}"
    );

    struct DroppingRuleClient<'a, C> {
        inner: &'a C,
        drop_rule_id: String,
    }

    impl<C: Client> Client for DroppingRuleClient<'_, C> {
        type Program = C::Program;

        fn compile(&self, mut rules: Vec<Rule>) -> Result<Self::Program, SdkError> {
            rules.retain(|r| r.id.0.as_ref() != self.drop_rule_id.as_str());
            self.inner.compile(rules)
        }
    }

    let _alloc_guard = AllocTrackingGuard::enable();
    let spec = spec_for(PackLanguage::JsonVacuum);
    let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
    let all_rules = load_pack_rules(&pack, spec.fragment_prefix).expect("load json vacuum");
    assert_eq!(all_rules.len(), JSON_VACUUM_EXPECTATION.expected_rules);
    let json_src = synth_json_vacuum_fixture();

    let probe_provider = ryo_json::factory::new(instrumentation::Off);
    let probe_client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        &probe_provider,
    );
    let probe_prog = probe_client
        .compile(all_rules.clone())
        .expect("compile full json vacuum");
    let probe_report = probe_prog
        .query(Files::Memory(vec![SourceFile::from((
            FilePath::from("ratchet.json"),
            FileBytes(json_src.as_bytes().to_vec()),
        ))]))
        .expect("probe query");
    let hit_rule_ids: BTreeSet<&str> = probe_report
        .results
        .iter()
        .map(|r| r.rule.0.as_ref())
        .collect();
    let zero_hit_rule_id = all_rules
        .iter()
        .find(|rule| !hit_rule_ids.contains(rule.id.0.as_ref()))
        .expect("zero-hit rule")
        .id
        .0
        .to_string();

    let profiler = ExclusiveProfiler::default();
    let provider = ryo_json::factory::new(profiler.clone());
    let inner_client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        Instrumented {
            languages: &provider,
            instruments: profiler.clone(),
        },
    );
    let dropping_client = DroppingRuleClient {
        inner: &inner_client,
        drop_rule_id: zero_hit_rule_id,
    };
    let err = measure_with_client(
        &profiler,
        &dropping_client,
        WorkloadInput {
            rules: all_rules,
            file_name: "ratchet.json",
            warmup_content: b"{}\n",
            content: json_src.as_bytes(),
            expect: JSON_VACUUM_EXPECTATION,
        },
    )
    .expect_err("compiled plan rule count drop must fail even when input.rules.len() == 51");
    assert!(
        err.contains("compiled 50 rules (expected exact 51)"),
        "expected compiled plan count failure: {err}"
    );

    let rust_profiler = ExclusiveProfiler::default();
    let rust_provider = ryo_rust::factory::new(rust_profiler.clone());
    let rust_client = ryo_sdk::factory::new(
        Settings {
            workers: Workers(NonZeroUsize::MIN),
            cache: Cache::Off,
        },
        Instrumented {
            languages: &rust_provider,
            instruments: rust_profiler.clone(),
        },
    );
    let unified_source = b"fn alpha() {}\nfn beta() {}\n";
    let unified_rules = crate::load_starlark_rules(
        [
            ("U_MATCH", "QUERY = query(select.ast(\"fn\"))\n"),
            (
                "U_COMPARE",
                concat!(
                    "nm = field(\"name\", \"name\")\n",
                    "f = select.ast(\"fn\").has(nm)\n",
                    "QUERY = query(f.count(gt(1), by = \"file\", distinct = nm.text))\n",
                ),
            ),
        ],
        BTreeMap::new(),
    )
    .expect("load unified stage-1 + stage-2 rules");
    let unified_prog = rust_client
        .compile(unified_rules.clone())
        .expect("compile unified pack");
    let unified_report = unified_prog
        .query(Files::Memory(vec![SourceFile::from((
            FilePath::from("lib.rs"),
            FileBytes(unified_source.to_vec()),
        ))]))
        .expect("query unified pack");
    assert_eq!(unified_report.stats.rules_compiled.0, 2);
    let mut actual_findings: Vec<(&str, &str, u32, u32)> = unified_report
        .results
        .iter()
        .map(|hit| {
            let (start, end) = match hit.span {
                Span::Range(ByteSpan { start, end }) => (start.0, end.0),
                Span::File => (0, 0),
            };
            (hit.rule.0.as_ref(), hit.file.0.as_ref(), start, end)
        })
        .collect();
    actual_findings.sort_unstable();
    assert_eq!(
        actual_findings,
        vec![
            ("U_COMPARE", "lib.rs", 0, 13),
            ("U_COMPARE", "lib.rs", 14, 26),
            ("U_MATCH", "lib.rs", 0, 13),
            ("U_MATCH", "lib.rs", 14, 26),
        ]
    );
    let (unified_dedup, unified_sha) =
        canonical_findings_dedup_digest("lib.rs", &unified_report.results).expect("unified digest");
    assert_eq!(unified_dedup, 4);
    let unified_expect = WorkloadExpectation {
        expected_files: 1,
        expected_rules: 2,
        expected_dedup_hits: unified_dedup,
        expected_sha256_dedup: &unified_sha,
        min_nodes_visited: 1,
        min_anchor_dispatches: 1,
    };
    let unified_metrics = measure_with_client(
        &rust_profiler,
        &rust_client,
        WorkloadInput {
            rules: unified_rules.clone(),
            file_name: "lib.rs",
            warmup_content: b"fn warmup() {}\n",
            content: unified_source,
            expect: unified_expect,
        },
    )
    .expect("real unified Stage-1 + Stage-2 pack must pass BMF validation");
    assert!(unified_metrics.nodes_visited >= 1);
    assert!(unified_metrics.anchor_dispatches >= 1);

    let unified_err = measure_with_client(
        &rust_profiler,
        &rust_client,
        WorkloadInput {
            rules: unified_rules,
            file_name: "lib.rs",
            warmup_content: b"fn warmup() {}\n",
            content: unified_source,
            expect: WorkloadExpectation {
                expected_rules: 3,
                ..unified_expect
            },
        },
    )
    .expect_err("unified pack with fewer compiled rules than expected must fail closed");
    assert!(
        unified_err.contains("compiled 2 rules (expected exact 3)"),
        "expected unified compiled-rule mismatch: {unified_err}"
    );
}

#[test]
fn process_wide_alloc_bytes_captures_fs_read_storage_on_large_whitespace_input() {
    let _alloc_guard = AllocTrackingGuard::enable();
    let spec = spec_for(PackLanguage::JsonVacuum);
    let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
    let rules = load_pack_rules(&pack, spec.fragment_prefix).expect("load json vacuum");

    let tiny = b"{}";
    let mut padded = vec![b' '; 1_048_576];
    padded[0] = b'{';
    padded[1_048_575] = b'}';

    let measure_raw = |bytes: &[u8]| -> (u64, u64) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let path = tmp.path().join("ws.json");
        fs::write(&path, bytes).expect("write");
        let profiler = ExclusiveProfiler::default();
        let provider = ryo_json::factory::new(profiler.clone());
        let client = ryo_sdk::factory::new(
            Settings {
                workers: Workers(NonZeroUsize::MIN),
                cache: Cache::Off,
            },
            Instrumented {
                languages: &provider,
                instruments: profiler.clone(),
            },
        );
        let program = client.compile(rules.clone()).expect("compile json vacuum");
        assert!(profiler.reset().is_ok());
        let (_, before_bytes) = exclusive::thread_alloc_totals();
        let read_buf = fs::read(&path).expect("read");
        let report = program
            .query(Files::Memory(vec![SourceFile::from((
                FilePath::from("ws.json"),
                FileBytes(read_buf),
            ))]))
            .expect("exec");
        drop(canonical_findings_dedup_digest("ws.json", &report.results).expect("digest"));
        drop(report);
        let (_, after_bytes) = exclusive::thread_alloc_totals();
        let snap = profiler.snapshot().expect("snap");
        let stage_bytes: u64 = snap
            .stages
            .values()
            .map(|t| u64::try_from(t.self_alloc_bytes).unwrap_or(u64::MAX))
            .sum();
        (after_bytes.wrapping_sub(before_bytes), stage_bytes)
    };

    let (tiny_proc, _tiny_stage) = measure_raw(tiny);
    let (big_proc, big_stage) = measure_raw(&padded);
    assert!(
        big_proc >= tiny_proc + 1_048_576,
        "1 MiB whitespace input must reflect >= 1 MiB extra process-wide allocation (tiny={tiny_proc}, big={big_proc}, big_stage={big_stage})"
    );
    assert!(
        big_proc >= big_stage,
        "process-wide alloc bytes ({big_proc}) must be >= stage-only alloc bytes ({big_stage})"
    );
}
