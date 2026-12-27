//! Comprehensive unit tests for the native Rust replay, audit, keyed-fill, baseline, and tool-deps verifiers.

#[cfg(unix)]
use crate::verify::tool_deps::check_tool_symlink;
use crate::verify::{
    CallgrindMetrics, Contract, DispatchedKey, base_revision_from_event, callgrind_benchmark_name,
    contract_for, dispatched_key, fill_clock, format_callgrind_bmf, operator_identities,
    parse_callgrind_summary, run_baseline, run_cli,
    runner::{DEFAULT_CALLGRIND_CASES, inventory, inventory_json},
    tool_deps::{
        check_config_table, check_manifest_git_pins, check_workspace_git_pins, normalize_git_url,
        validate_graph,
    },
    validate_workload_files, verify_audit_report, verify_complete, verify_report, verify_workflow,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

/// Monotonic counter so parallel tests get isolated scratch directories.
static SCRATCH_ID: AtomicU64 = AtomicU64::new(0);

/// Create a fresh unique scratch directory under the OS temp dir.
fn scratch_dir(label: &str) -> PathBuf {
    let seq = SCRATCH_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "ryo-replay-verify-{label}-{}-{seq}",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&path));
    assert_eq!(fs::create_dir_all(&path).ok(), Some(()));
    path
}

/// Assert that a `Result` is `Ok`, panicking with its error message otherwise.
fn assert_ok<T, E>(result: Result<T, E>)
where
    E: std::fmt::Display,
{
    if let Err(error) = result {
        panic!("expected Ok, got Err: {error}");
    }
}

/// Assert that a `Result` is `Err`, panicking otherwise.
fn assert_err<T, E>(result: Result<T, E>)
where
    T: std::fmt::Debug,
{
    if let Ok(value) = result {
        panic!("expected Err, got Ok: {value:?}");
    }
}

/// Parse a TOML manifest string or panic with the parse diagnostic.
fn parse_toml(raw: &str) -> toml::Table {
    match toml::from_str(raw) {
        Ok(value) => value,
        Err(error) => panic!("valid toml: {error}"),
    }
}

/// Build a single-operation component contract with one `probe` point.
fn sample_component_contract() -> Contract {
    let table = parse_toml(
        r#"
[operations]
probe = 1
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
"#,
    );
    match contract_for(Path::new("case.toml"), &table, "probe") {
        Ok(contract) => contract,
        Err(error) => panic!("valid contract: {error}"),
    }
}

/// Build a passing component sample transcript block.
fn sample_transcript(digest: &str, wall: &str, cpu: &str) -> String {
    format!(
        "CHECK\tPASS\tprobe\tcapture\tcase corpus=small digest={digest}\n\
         CHECK\tPASS\tprobe\tprepare\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\trun\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\toracle.value\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tpoint.probe.present\tcorpus=small sample=1 expected=true observed=true\n\
         CHECK\tPASS\tprobe\tpoint.probe.calls\tcorpus=small sample=1 expected=1 observed=1\n\
         CHECK\tPASS\tprobe\tcomponent-entry\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tcomponent-dispatch-count\tcorpus=small sample=1 matched\n\
         OPERATIONS\tprobe\tcount=1\n\
         REPLAY\tprobe\tcorpus=small\tsample=1\tcapture={digest}\twall_ns={wall}\tthread_cpu_ns={cpu}\n\
         POINT\tprobe\tcalls=1\twall_ns={wall}\tthread_cpu_ns={cpu}\n\
         CHECK-SUMMARY\tpassed=8\tfailed=0\n"
    )
}

#[test]
fn component_report_accepts_complete_receipts_and_rejects_mismatched_single_point_clock() {
    let digest = "a".repeat(64);
    let contract = sample_component_contract();
    let contracts = BTreeMap::from([(digest.clone(), contract)]);
    let single = BTreeMap::from([(digest.clone(), "probe".to_owned())]);
    let enclosures = BTreeSet::new();

    let good = sample_transcript(&digest, "120", "110");
    assert_ok(verify_report(
        "probe",
        &contracts,
        &good,
        &single,
        &enclosures,
    ));

    let mismatched = good.replace(
        "POINT\tprobe\tcalls=1\twall_ns=120\tthread_cpu_ns=110",
        "POINT\tprobe\tcalls=1\twall_ns=99\tthread_cpu_ns=110",
    );
    assert_err(verify_report(
        "probe",
        &contracts,
        &mismatched,
        &single,
        &enclosures,
    ));
}

#[test]
fn component_report_rejects_corrupted_summary_capture_outputs_and_clocks() {
    let digest = "a".repeat(64);
    let contract = sample_component_contract();
    let contracts = BTreeMap::from([(digest.clone(), contract)]);
    let single = BTreeMap::from([(digest.clone(), "probe".to_owned())]);
    let enclosures = BTreeSet::new();
    let good = sample_transcript(&digest, "120", "110");

    let missing_summary = good.replace("CHECK-SUMMARY\tpassed=8\tfailed=0\n", "");
    assert_err(verify_report(
        "probe",
        &contracts,
        &missing_summary,
        &single,
        &enclosures,
    ));

    let wrong_summary = good.replace("passed=8", "passed=7");
    assert_err(verify_report(
        "probe",
        &contracts,
        &wrong_summary,
        &single,
        &enclosures,
    ));

    let missing_output = good
        .replace(
            "CHECK\tPASS\tprobe\toracle.value\tcorpus=small sample=1 matched\n",
            "",
        )
        .replace("passed=8", "passed=7");
    assert_err(verify_report(
        "probe",
        &contracts,
        &missing_output,
        &single,
        &enclosures,
    ));

    let failed_row = good.replace("CHECK\tPASS\tprobe\trun", "CHECK\tFAIL\tprobe\trun");
    assert_err(verify_report(
        "probe",
        &contracts,
        &failed_row,
        &single,
        &enclosures,
    ));

    let wrong_ops = good.replace("OPERATIONS\tprobe\tcount=1", "OPERATIONS\tprobe\tcount=2");
    assert_err(verify_report(
        "probe",
        &contracts,
        &wrong_ops,
        &single,
        &enclosures,
    ));

    let wrong_capture_id = good.replace(
        &format!("capture={digest}"),
        &format!("capture={}", "f".repeat(64)),
    );
    assert_err(verify_report(
        "probe",
        &contracts,
        &wrong_capture_id,
        &single,
        &enclosures,
    ));

    let non_numeric_clock = good.replace("wall_ns=120", "wall_ns=-1");
    assert_err(verify_report(
        "probe",
        &contracts,
        &non_numeric_clock,
        &single,
        &enclosures,
    ));

    let dup_field = good.replace("wall_ns=120", "wall_ns=120\twall_ns=120");
    assert_err(verify_report(
        "probe",
        &contracts,
        &dup_field,
        &single,
        &enclosures,
    ));
}

#[test]
fn explicit_enclosing_clock_and_outcomes_are_enforced() {
    let table = parse_toml(
        r#"
[operations]
probe = 1
[components]
probe = "src/probe/service.rs"
[entry_clocks]
probe = "outer"
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "outer"
calls = 1
counts = { rows = 3 }
outcomes = { hit = 2 }
[[points]]
operation = "probe"
point = "inner"
calls = 2
counts = {}
"#,
    );
    let contract = match contract_for(Path::new("case.toml"), &table, "probe") {
        Ok(value) => value,
        Err(error) => panic!("valid enclosing contract: {error}"),
    };
    let digest = "e".repeat(64);
    let contracts = BTreeMap::from([(digest.clone(), contract)]);
    let single = BTreeMap::from([(digest.clone(), "outer".to_owned())]);
    let enclosures = BTreeSet::from([digest.clone()]);

    let good = format!(
        "CHECK\tPASS\tprobe\tcapture\tcase digest={digest}\n\
         CHECK\tPASS\tprobe\tprepare\tsample=1 completed\n\
         CHECK\tPASS\tprobe\trun\tsample=1 completed\n\
         CHECK\tPASS\tprobe\toracle.value\tsample=1 matched\n\
         CHECK\tPASS\tprobe\tpoint.outer.present\tsample=1 expected=true observed=true\n\
         CHECK\tPASS\tprobe\tpoint.outer.calls\tsample=1 expected=1 observed=1\n\
         CHECK\tPASS\tprobe\tpoint.outer.count.rows\tsample=1 expected=3 observed=3\n\
         CHECK\tPASS\tprobe\tpoint.outer.outcome.hit\tsample=1 expected=2 observed=2\n\
         CHECK\tPASS\tprobe\tpoint.inner.present\tsample=1 expected=true observed=true\n\
         CHECK\tPASS\tprobe\tpoint.inner.calls\tsample=1 expected=2 observed=2\n\
         CHECK\tPASS\tprobe\tcomponent-clock\tsample=1 matched\n\
         CHECK\tPASS\tprobe\tcomponent-entry\tsample=1 matched\n\
         CHECK\tPASS\tprobe\tcomponent-dispatch-count\tsample=1 matched\n\
         OPERATIONS\tprobe\tcount=1\n\
         REPLAY\tprobe\tsample=1\tcapture={digest}\twall_ns=300\tthread_cpu_ns=280\n\
         POINT\touter\tcalls=1\trows=3\twall_ns=300\tthread_cpu_ns=280\n\
         POINT\tinner\tcalls=2\twall_ns=150\tthread_cpu_ns=140\n\
         OUTCOME\touter\thit\tcount=2\n\
         CHECK-SUMMARY\tpassed=13\tfailed=0\n"
    );
    assert_ok(verify_report(
        "probe",
        &contracts,
        &good,
        &single,
        &enclosures,
    ));

    let missing_outcome = good.replace("OUTCOME\touter\thit\tcount=2\n", "");
    assert_err(verify_report(
        "probe",
        &contracts,
        &missing_outcome,
        &single,
        &enclosures,
    ));

    let missing_clock = good
        .replace(
            "CHECK\tPASS\tprobe\tcomponent-clock\tsample=1 matched\n",
            "",
        )
        .replace("passed=13", "passed=12");
    assert_err(verify_report(
        "probe",
        &contracts,
        &missing_clock,
        &single,
        &enclosures,
    ));
}

#[test]
fn batch_clock_requires_matching_batch_point_and_rejects_invalid_manifest() {
    let table = parse_toml(
        r#"
[operations]
batch = 3
[components]
batch = "src/batch/service.rs"
[batch_clocks]
batch = "item"
[expected_outputs]
batch = ["rows"]
[[points]]
operation = "batch"
point = "item"
calls = 3
counts = {}
"#,
    );
    let contract = match contract_for(Path::new("case.toml"), &table, "batch") {
        Ok(value) => value,
        Err(error) => panic!("valid batch contract: {error}"),
    };
    assert_eq!(contract.batch_clock.as_deref(), Some("item"));
    let digest = "1".repeat(64);
    let contracts = BTreeMap::from([(digest.clone(), contract)]);
    let good = format!(
        "CHECK\tPASS\tbatch\tcapture\tcase digest={digest}\n\
         CHECK\tPASS\tbatch\tprepare\tsample=1 completed\n\
         CHECK\tPASS\tbatch\trun\tsample=1 completed\n\
         CHECK\tPASS\tbatch\toracle.rows\tsample=1 matched\n\
         CHECK\tPASS\tbatch\tpoint.item.present\tsample=1 expected=true observed=true\n\
         CHECK\tPASS\tbatch\tpoint.item.calls\tsample=1 expected=3 observed=3\n\
         CHECK\tPASS\tbatch\tcomponent-batch-clock\tsample=1 matched\n\
         CHECK\tPASS\tbatch\tcomponent-dispatch-count\tsample=1 matched\n\
         CHECK\tPASS\tbatch\tcomponent-entry\tsample=1 matched\n\
         OPERATIONS\tbatch\tcount=3\n\
         REPLAY\tbatch\tsample=1\tcapture={digest}\twall_ns=90\tthread_cpu_ns=80\n\
         POINT\titem\tcalls=3\twall_ns=90\tthread_cpu_ns=80\n\
         CHECK-SUMMARY\tpassed=9\tfailed=0\n"
    );
    assert_ok(verify_report(
        "batch",
        &contracts,
        &good,
        &BTreeMap::new(),
        &BTreeSet::new(),
    ));

    let bad_clock = good.replace(
        "POINT\titem\tcalls=3\twall_ns=90",
        "POINT\titem\tcalls=3\twall_ns=45",
    );
    assert_err(verify_report(
        "batch",
        &contracts,
        &bad_clock,
        &BTreeMap::new(),
        &BTreeSet::new(),
    ));

    let bad_manifest = parse_toml(
        r#"
[operations]
batch = 1
[components]
batch = "src/batch/service.rs"
[batch_clocks]
batch = "item"
[expected_outputs]
batch = ["rows"]
[[points]]
operation = "batch"
point = "item"
calls = 1
counts = {}
"#,
    );
    assert_err(contract_for(Path::new("case.toml"), &bad_manifest, "batch"));
}

#[test]
fn workflow_report_accepts_non_component_capture() {
    let table = parse_toml(
        r#"
[operations]
query = 1
[expected_outputs]
query = ["rows"]
"#,
    );
    let contract = match contract_for(Path::new("case.toml"), &table, "query") {
        Ok(value) => value,
        Err(error) => panic!("valid contract: {error}"),
    };
    let digest = "b".repeat(64);
    let contracts = BTreeMap::from([(digest.clone(), contract)]);
    let transcript = format!(
        "CHECK\tPASS\tquery\tcapture\tcase digest={digest}\n\
         CHECK\tPASS\tquery\tprepare\tsample=1 completed\n\
         CHECK\tPASS\tquery\trun\tsample=1 completed\n\
         CHECK\tPASS\tquery\toracle.rows\tsample=1 matched\n\
         CHECK\tPASS\tquery\tpoints\tsample=1 no points expected or observed\n\
         OPERATIONS\tquery\tcount=1\n\
         REPLAY\tquery\tsample=1\tcapture={digest}\twall_ns=50\tthread_cpu_ns=40\n\
         CHECK-SUMMARY\tpassed=5\tfailed=0\n"
    );
    assert_ok(verify_workflow("query", &contracts, &transcript));
    assert_err(verify_report(
        "query",
        &contracts,
        &transcript,
        &BTreeMap::new(),
        &BTreeSet::new(),
    ));
}

#[test]
fn audit_report_requires_positive_control_final_wrong_answer_and_valid_subset() {
    let digest = "c".repeat(64);
    let contract = sample_component_contract();
    let contracts = BTreeMap::from([(("probe".to_owned(), digest.clone()), contract)]);
    let good = format!(
        "CHECK\tPASS\tprobe\tcapture\tcase corpus=small digest={digest}\n\
         CHECK\tPASS\tprobe\tprepare\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\trun\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\toracle.value\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tpoint.probe.present\tcorpus=small sample=1 expected=true observed=true\n\
         CHECK\tPASS\tprobe\tpoint.probe.calls\tcorpus=small sample=1 expected=1 observed=1\n\
         CHECK\tPASS\tprobe\tcomponent-entry\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tcomponent-dispatch-count\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\taudit.wrong-answer\tcorpus=small sample=1 rejected=value\n\
         CHECK-SUMMARY\tpassed=9\tfailed=0\n"
    );
    assert_eq!(verify_audit_report(&contracts, &good), Vec::<String>::new());

    let unknown_output = good.replace("rejected=value", "rejected=unknown");
    assert_ne!(
        verify_audit_report(&contracts, &unknown_output),
        Vec::<String>::new()
    );

    let duplicate_output = good.replace("rejected=value", "rejected=value,value");
    assert_ne!(
        verify_audit_report(&contracts, &duplicate_output),
        Vec::<String>::new()
    );

    let reordered = format!(
        "CHECK\tPASS\tprobe\tcapture\tcase corpus=small digest={digest}\n\
         CHECK\tPASS\tprobe\taudit.wrong-answer\tcorpus=small sample=1 rejected=value\n\
         CHECK\tPASS\tprobe\tprepare\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\trun\tcorpus=small sample=1 completed\n\
         CHECK\tPASS\tprobe\toracle.value\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tpoint.probe.present\tcorpus=small sample=1 expected=true observed=true\n\
         CHECK\tPASS\tprobe\tpoint.probe.calls\tcorpus=small sample=1 expected=1 observed=1\n\
         CHECK\tPASS\tprobe\tcomponent-entry\tcorpus=small sample=1 matched\n\
         CHECK\tPASS\tprobe\tcomponent-dispatch-count\tcorpus=small sample=1 matched\n\
         CHECK-SUMMARY\tpassed=9\tfailed=0\n"
    );
    assert_ne!(
        verify_audit_report(&contracts, &reordered),
        Vec::<String>::new()
    );

    let failed_check = good.replace("CHECK\tPASS\tprobe\trun", "CHECK\tFAIL\tprobe\trun");
    assert_ne!(
        verify_audit_report(&contracts, &failed_check),
        Vec::<String>::new()
    );
}

#[test]
fn keyed_fill_dispatch_rejects_misplaced_clocks_mixed_fills_and_huge_key_count() {
    let digest = "d".repeat(64);
    let transcript = format!(
        "REPLAY\tfill.a\tsample=1\tcapture={digest}\twall_ns=80\tthread_cpu_ns=70\n\
         POINT\tr.fill_key\tcalls=1\tkey_count=2\tkey_ordinal=1\twall_ns=80\tthread_cpu_ns=70\n\
         CHECK-SUMMARY\tpassed=1\tfailed=0\n"
    );
    let key = dispatched_key(&transcript, true);
    assert_eq!(
        key.ok(),
        Some(Some(DispatchedKey {
            count: 2,
            ordinal: 1
        }))
    );

    let mixed_fill = format!(
        "REPLAY\tfill.a\tsample=1\tcapture={digest}\twall_ns=80\tthread_cpu_ns=70\n\
         POINT\tr.fill_key\tcalls=1\tkey_count=2\tkey_ordinal=1\twall_ns=80\tthread_cpu_ns=70\n\
         POINT\tr.fill\tcalls=1\twall_ns=80\tthread_cpu_ns=70\n\
         CHECK-SUMMARY\tpassed=1\tfailed=0\n"
    );
    assert_err(dispatched_key(&mixed_fill, true));

    let bad_clock = transcript.replace(
        "POINT\tr.fill_key\tcalls=1\tkey_count=2\tkey_ordinal=1\twall_ns=80",
        "POINT\tr.fill_key\tcalls=1\tkey_count=2\tkey_ordinal=1\twall_ns=1",
    );
    assert_err(dispatched_key(&bad_clock, true));

    let misplaced_counter = format!(
        "REPLAY\tfill.a\tsample=1\tcapture={digest}\twall_ns=80\tthread_cpu_ns=70\n\
         POINT\tr.other\tcalls=1\tkey_count=2\tkey_ordinal=1\twall_ns=80\tthread_cpu_ns=70\n\
         CHECK-SUMMARY\tpassed=1\tfailed=0\n"
    );
    assert_err(dispatched_key(&misplaced_counter, false));

    let mut ops = BTreeMap::new();
    let _prev_a: Option<DispatchedKey> = ops.insert(
        "fill.a".to_owned(),
        DispatchedKey {
            count: 2,
            ordinal: 1,
        },
    );
    assert_err(verify_complete("src/a.rs", &ops));
    let _prev_b: Option<DispatchedKey> = ops.insert(
        "fill.b".to_owned(),
        DispatchedKey {
            count: 2,
            ordinal: 2,
        },
    );
    assert_ok(verify_complete("src/a.rs", &ops));

    let huge = BTreeMap::from([(
        "fill.huge".to_owned(),
        DispatchedKey {
            count: u64::MAX,
            ordinal: 1,
        },
    )]);
    assert_err(verify_complete("src/a.rs", &huge));

    assert_eq!(
        fill_clock("fill.a", 1, &[("r.fill_key", 1)], None).ok(),
        Some(Some("r.fill_key".to_owned()))
    );
    assert_err(fill_clock("fill.a", 2, &[("r.fill_key", 1)], None));
}

#[test]
fn literal_path_and_operator_identity_rules_reject_invalid_manifests_and_booleans() {
    let valid_table = parse_toml(
        r#"
[[files]]
path = "src/input.ts.capture"
literal_path = "src/input.ts"
roles = ["input"]
sha256 = "abc"
[operations]
select_rows = 1
"qualified.op" = 1
"operators.direct_match.matcher" = 2
".leading_dot" = 1
"trailing_dot." = 1
"double..dot" = 1
"Upper.case" = 1
"op.1digit" = 1
decoy_bool = true
"#,
    );
    assert_ok(validate_workload_files(
        Path::new("case.toml"),
        &valid_table,
    ));
    assert_eq!(
        operator_identities(&valid_table).ok(),
        Some(BTreeSet::from([
            "operators.direct_match.matcher".to_owned(),
            "qualified.op".to_owned(),
            "select_rows".to_owned(),
        ]))
    );

    let non_table_ops = parse_toml("operations = \"broken\"\n");
    assert_err(operator_identities(&non_table_ops));

    let bad_table = parse_toml(
        r#"
[[files]]
path = "src/input.ts"
literal_path = "src/input.ts"
roles = ["input"]
sha256 = "abc"
"#,
    );
    assert_err(validate_workload_files(Path::new("case.toml"), &bad_table));
}

#[test]
fn operator_identities_recognizes_all_twelve_dotted_workspace_operations() {
    let fixtures_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../projects/ryo/crates/kernel/operators/tests/fixtures");
    let manifests = [
        fixtures_root.join("direct_match/projection/case.toml"),
        fixtures_root.join("direct_walk/preorder/case.toml"),
        fixtures_root.join("walk_runner/screen_and_walk/case.toml"),
    ];
    let mut found = BTreeSet::new();
    for path in manifests {
        let raw = match fs::read_to_string(&path) {
            Ok(content) => content,
            Err(error) => panic!("failed to read {}: {error}", path.display()),
        };
        let table = parse_toml(&raw);
        let ids = match operator_identities(&table) {
            Ok(ids) => ids,
            Err(error) => panic!(
                "failed to extract identities from {}: {error}",
                path.display()
            ),
        };
        found.extend(ids);
    }
    let expected = BTreeSet::from([
        "operators.direct_match".to_owned(),
        "operators.direct_match.compiler".to_owned(),
        "operators.direct_match.evaluator".to_owned(),
        "operators.direct_match.flow_reachability".to_owned(),
        "operators.direct_match.matcher".to_owned(),
        "operators.direct_match.screener".to_owned(),
        "operators.direct_match.token_roots".to_owned(),
        "operators.direct_match.trie_dispatch".to_owned(),
        "operators.direct_walk".to_owned(),
        "operators.direct_walk.file_walker".to_owned(),
        "operators.walk_runner".to_owned(),
        "operators.walk_runner.walk_pass".to_owned(),
    ]);
    assert_eq!(found, expected);
}

#[test]
fn inventory_fails_loudly_on_nontable_operations_or_components() {
    let root = scratch_dir("nontable");
    let fixture_dir = root.join("tests/fixtures/bad");
    assert_eq!(fs::create_dir_all(&fixture_dir).ok(), Some(()));

    assert_eq!(
        fs::write(fixture_dir.join("case.toml"), "operations = 42\n").ok(),
        Some(())
    );
    assert_err(inventory(&root, None));

    assert_eq!(
        fs::write(
            fixture_dir.join("case.toml"),
            "[operations]\nprobe = 1\ncomponents = [\"bad\"]\n"
        )
        .ok(),
        Some(())
    );
    assert_err(inventory(&root, None));

    drop(fs::remove_dir_all(&root));
}

#[test]
fn github_event_parsing_resolves_bases_and_refuses_unreadable_or_malformed_files() {
    let dir = scratch_dir("event");
    let missing = dir.join("missing.json");
    assert_err(base_revision_from_event(&missing));

    let malformed = dir.join("malformed.json");
    assert_eq!(fs::write(&malformed, "{not valid json").ok(), Some(()));
    assert_err(base_revision_from_event(&malformed));

    let bad_pr = dir.join("bad_pr.json");
    assert_eq!(fs::write(&bad_pr, r#"{"pull_request": {}}"#).ok(), Some(()));
    assert_err(base_revision_from_event(&bad_pr));

    let null_pr = dir.join("null_pr.json");
    assert_eq!(
        fs::write(&null_pr, r#"{"pull_request": null}"#).ok(),
        Some(())
    );
    assert_err(base_revision_from_event(&null_pr));

    let bad_before = dir.join("bad_before.json");
    assert_eq!(fs::write(&bad_before, r#"{"before": 123}"#).ok(), Some(()));
    assert_err(base_revision_from_event(&bad_before));

    let good_pr = dir.join("good_pr.json");
    assert_eq!(
        fs::write(
            &good_pr,
            r#"{"pull_request":{"base":{"sha":"abc123"}},"before":"def456"}"#
        )
        .ok(),
        Some(())
    );
    assert_eq!(
        base_revision_from_event(&good_pr).ok().as_deref(),
        Some("abc123")
    );

    let push = dir.join("push.json");
    assert_eq!(fs::write(&push, r#"{"before":"def456"}"#).ok(), Some(()));
    assert_eq!(
        base_revision_from_event(&push).ok().as_deref(),
        Some("def456")
    );

    let zero_push = dir.join("zero.json");
    assert_eq!(
        fs::write(&zero_push, r#"{"before":"0000000000000000"}"#).ok(),
        Some(())
    );
    assert_eq!(
        base_revision_from_event(&zero_push).ok().as_deref(),
        Some("HEAD^")
    );

    drop(fs::remove_dir_all(&dir));
}

#[test]
fn baseline_detects_erased_renamed_and_decoy_operator_captures_in_git_repo() {
    let repo = scratch_dir("baseline-git");
    let run_git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status();
        assert!(status.is_ok_and(|code| code.success()), "git {args:?}");
    };
    run_git(&["init", "-q"]);
    let op_fixture = repo.join("projects/ryo/crates/kernel/operators/tests/fixtures/select/small");
    assert_eq!(fs::create_dir_all(&op_fixture).ok(), Some(()));
    let manifest = op_fixture.join("case.toml");
    assert_eq!(
        fs::write(&manifest, "[operations]\nselect_rows = 1\n").ok(),
        Some(())
    );
    run_git(&["add", "."]);
    run_git(&["commit", "-q", "-m", "baseline"]);

    assert_ok(run_baseline(&repo, "HEAD"));

    assert_eq!(
        fs::write(&manifest, "[operations]\nselect_rows = true\n").ok(),
        Some(())
    );
    assert_err(run_baseline(&repo, "HEAD"));

    assert_eq!(
        fs::write(&manifest, "[operations]\n\"op.select_rows\" = 1\n").ok(),
        Some(())
    );
    assert_err(run_baseline(&repo, "HEAD"));

    assert_eq!(fs::remove_file(&manifest).ok(), Some(()));
    assert_err(run_baseline(&repo, "HEAD"));

    drop(fs::remove_dir_all(&repo));
}

#[test]
fn baseline_recognizes_and_enforces_dotted_operator_captures_in_git_repo() {
    let repo = scratch_dir("baseline-dotted-git");
    let run_git = |args: &[&str]| {
        let status = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .env("GIT_AUTHOR_NAME", "test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .status();
        assert!(status.is_ok_and(|code| code.success()), "git {args:?}");
    };
    run_git(&["init", "-q"]);
    let op_fixture =
        repo.join("projects/ryo/crates/kernel/operators/tests/fixtures/direct_match/projection");
    assert_eq!(fs::create_dir_all(&op_fixture).ok(), Some(()));
    let manifest = op_fixture.join("case.toml");
    let full =
        "[operations]\n\"operators.direct_match\" = 1\n\"operators.direct_match.matcher\" = 2\n";
    assert_eq!(fs::write(&manifest, full).ok(), Some(()));
    run_git(&["add", "."]);
    run_git(&["commit", "-q", "-m", "dotted baseline"]);

    assert_ok(run_baseline(&repo, "HEAD"));

    let missing_one = "[operations]\n\"operators.direct_match\" = 1\n";
    assert_eq!(fs::write(&manifest, missing_one).ok(), Some(()));
    assert_err(run_baseline(&repo, "HEAD"));

    drop(fs::remove_dir_all(&repo));
}

#[test]
fn tool_deps_validates_git_urls_and_cargo_config_overrides() {
    assert_eq!(
        normalize_git_url(
            "git+https://github.com/rust-lang/rust-clippy.git#0123456789abcdef0123456789abcdef01234567"
        )
        .ok()
        .as_deref(),
        Some("github.com/rust-lang/rust-clippy")
    );
    assert_eq!(
        normalize_git_url("git@github.com:Idiomatic-SH/Idiomatic.git")
            .ok()
            .as_deref(),
        Some("github.com/idiomatic-sh/idiomatic")
    );
    assert_err(normalize_git_url("http://github.com/rust-lang/rust-clippy"));
    assert_err(normalize_git_url(
        "https://github.com:443/rust-lang/rust-clippy",
    ));
    assert_eq!(
        normalize_git_url("git+https://example.org/github.com/rust-lang/rust-clippy")
            .ok()
            .as_deref(),
        Some("example.org/github.com/rust-lang/rust-clippy")
    );

    let bad_replace = parse_toml("[source.crates-io]\nreplace-with = \"vendored\"\n");
    assert_err(check_config_table(
        Path::new(".cargo/config.toml"),
        &bad_replace,
    ));
    let bad_patch = parse_toml("[patch.crates-io]\nserde = { path = \"../x\" }\n");
    assert_err(check_config_table(
        Path::new(".cargo/config.toml"),
        &bad_patch,
    ));
    let ok_cfg = parse_toml("[build]\njobs = 4\n");
    assert_ok(check_config_table(Path::new(".cargo/config.toml"), &ok_cfg));
}

/// Build a 2-package `cargo metadata` JSON fixture for `validate_graph` tests.
fn two_pkg_graph(
    tool_dir: &Path,
    tool_manifest: &Path,
    dep_name: &str,
    dep_source: Option<&str>,
    dep_manifest: &Path,
) -> serde_json::Value {
    json!({
        "workspace_root": tool_dir.to_string_lossy(),
        "workspace_members": ["demo 0.1.0"],
        "packages": [
            {
                "id": "demo 0.1.0",
                "name": "demo",
                "version": "0.1.0",
                "source": null,
                "manifest_path": tool_manifest.to_string_lossy()
            },
            {
                "id": format!("{dep_name} 0.1.0"),
                "name": dep_name,
                "version": "0.1.0",
                "source": dep_source,
                "manifest_path": dep_manifest.to_string_lossy()
            }
        ],
        "resolve": {
            "nodes": [
                { "id": "demo 0.1.0", "deps": [{ "name": dep_name, "pkg": format!("{dep_name} 0.1.0"), "dep_kinds": [] }] },
                { "id": format!("{dep_name} 0.1.0"), "deps": [] }
            ]
        }
    })
}

#[test]
fn tool_deps_validates_transitive_graph_provenance() {
    let root = scratch_dir("tool-deps");
    let tool_dir = root.join("tools/demo");
    let outside_dir = root.join("projects/ryo/crates/secret");
    assert_eq!(fs::create_dir_all(&tool_dir).ok(), Some(()));
    assert_eq!(fs::create_dir_all(&outside_dir).ok(), Some(()));
    let tool_manifest = tool_dir.join("Cargo.toml");
    let outside_manifest = outside_dir.join("Cargo.toml");
    assert_eq!(
        fs::write(&tool_manifest, "[package]\nname = \"demo\"\n").ok(),
        Some(())
    );
    assert_eq!(
        fs::write(&outside_manifest, "[package]\nname = \"secret\"\n").ok(),
        Some(())
    );
    let checksum = "a".repeat(64);
    let lock = format!(
        "[[package]]\nname = \"serde\"\nversion = \"0.1.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"{checksum}\"\n"
    );
    assert_eq!(fs::write(tool_dir.join("Cargo.lock"), lock).ok(), Some(()));
    let products = BTreeMap::from([(
        "idiomatic-sh-ryo-engine".to_owned(),
        "projects/ryo/Cargo.toml".to_owned(),
    )]);

    let empty = BTreeMap::new();
    let crates_io = Some("registry+https://github.com/rust-lang/crates.io-index");
    let check = |name, src, manifest: &Path| {
        let graph = two_pkg_graph(&tool_dir, &tool_manifest, name, src, manifest);
        validate_graph(&root, &graph, &products, &empty)
    };
    let good_git = format!(
        "git+https://github.com/rust-lang/rust-clippy#{}",
        "b".repeat(40)
    );
    let spoofed_git = format!(
        "git+https://example.org/github.com/rust-lang/rust-clippy#{}",
        "b".repeat(40)
    );

    assert_ok(check("serde", crates_io, &tool_manifest));
    assert_ok(check("clippy_utils", Some(&good_git), &tool_manifest));
    assert_err(check("secret", None, &outside_manifest));
    assert_err(check("evil", Some(&spoofed_git), &tool_manifest));
    assert_err(check(
        "clippy_utils",
        Some("git+https://github.com/rust-lang/rust-clippy#deadbeef"),
        &tool_manifest,
    ));
    assert_err(check("idiomatic-sh-ryo-engine", crates_io, &tool_manifest));

    drop(fs::remove_dir_all(&root));
}

#[test]
fn cli_and_inventory_validate_arguments_and_discover_component_manifests() {
    assert_err(run_cli([OsString::from("ryo-replay")]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("unknown"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("check"),
        OsString::from("--case"),
        OsString::from("probe"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("verify"),
        OsString::from("--case"),
        OsString::from("probe"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("verify"),
        OsString::from("--bogus"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("tool-deps"),
        OsString::from("--bogus"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("verify-report"),
        OsString::from("--directory"),
        OsString::from("."),
    ]));

    let root = scratch_dir("inventory-ok");
    let fixture_dir = root.join("tests/fixtures/sample");
    assert_eq!(fs::create_dir_all(&fixture_dir).ok(), Some(()));
    let manifest = r#"
[[files]]
path = "input.txt"
roles = ["input", "expected"]
sha256 = "abc"
[operations]
probe = 1
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
"#;
    assert_eq!(
        fs::write(fixture_dir.join("case.toml"), manifest).ok(),
        Some(())
    );
    let parsed = inventory(&root, Some("probe"));
    drop(fs::remove_dir_all(&root));
    assert!(parsed.is_ok(), "inventory failed: {parsed:?}");
    if let Ok(pkg_inv) = parsed {
        assert_eq!(pkg_inv.operations.len(), 1);
        assert_eq!(pkg_inv.workflows.len(), 0);
    }
}

#[test]
fn clock_tables_refuse_nontable_and_nonstring_entries() {
    let bad_entry = parse_toml(
        r#"
entry_clocks = "probe"
[operations]
probe = 1
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
"#,
    );
    assert_err(contract_for(Path::new("case.toml"), &bad_entry, "probe"));

    let bad_batch = parse_toml(
        r#"
batch_clocks = ["probe"]
[operations]
probe = 2
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 2
counts = {}
"#,
    );
    assert_err(contract_for(Path::new("case.toml"), &bad_batch, "probe"));

    let bad_clock_val = parse_toml(
        r#"
[operations]
probe = 1
[components]
probe = "src/probe/service.rs"
[entry_clocks]
probe = 42
[expected_outputs]
probe = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
"#,
    );
    assert_err(contract_for(
        Path::new("case.toml"),
        &bad_clock_val,
        "probe",
    ));
}

#[test]
fn manifest_git_pins_and_tool_symlinks_are_enforced() {
    let root = scratch_dir("git-pins-symlink");
    let tools = root.join("tools");
    let outside = root.join("projects/secret");
    assert_eq!(fs::create_dir_all(tools.join("demo")).ok(), Some(()));
    assert_eq!(fs::create_dir_all(&outside).ok(), Some(()));
    let manifest = tools.join("demo/Cargo.toml");

    let rev = "a".repeat(40);
    assert_eq!(
        fs::write(
            &manifest,
            format!(
                "[package]\nname = \"demo\"\n[dependencies]\nclippy_utils = {{ git = \"https://github.com/rust-lang/rust-clippy\", rev = \"{rev}\" }}\n"
            )
        )
        .ok(),
        Some(())
    );
    assert_ok(check_manifest_git_pins(&manifest));

    assert_eq!(
        fs::write(
            &manifest,
            "[package]\nname = \"demo\"\n[dependencies]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", branch = \"master\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_err(check_manifest_git_pins(&manifest));

    assert_eq!(
        fs::write(
            &manifest,
            "[package]\nname = \"demo\"\n[dependencies]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", tag = \"v1.0.0\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_err(check_manifest_git_pins(&manifest));

    assert_eq!(
        fs::write(
            &manifest,
            "[package]\nname = \"demo\"\n[dependencies]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", rev = \"deadbeef\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_err(check_manifest_git_pins(&manifest));

    #[cfg(unix)]
    {
        let canonical_tools = match fs::canonicalize(&tools) {
            Ok(dir) => dir,
            Err(error) => panic!("canonicalize tools: {error}"),
        };
        let inside_target = tools.join("demo/inside.txt");
        assert_eq!(fs::write(&inside_target, "ok").ok(), Some(()));
        let inside_link = tools.join("demo/inside-link.txt");
        assert_eq!(
            std::os::unix::fs::symlink(&inside_target, &inside_link).ok(),
            Some(())
        );
        assert_ok(check_tool_symlink(
            &canonical_tools,
            &inside_link,
            "tools/demo/inside-link.txt",
        ));

        let outside_target = outside.join("escape.txt");
        assert_eq!(fs::write(&outside_target, "secret").ok(), Some(()));
        let escape_link = tools.join("demo/escape-link.txt");
        assert_eq!(
            std::os::unix::fs::symlink(&outside_target, &escape_link).ok(),
            Some(())
        );
        assert_err(check_tool_symlink(
            &canonical_tools,
            &escape_link,
            "tools/demo/escape-link.txt",
        ));
    }

    drop(fs::remove_dir_all(&root));
}

#[test]
fn workspace_git_pins_and_patch_tables_are_enforced() {
    let root = scratch_dir("ws-git-pins");
    let member_dir = root.join("tools/demo");
    assert_eq!(fs::create_dir_all(&member_dir).ok(), Some(()));
    let manifest = member_dir.join("Cargo.toml");
    let ws_manifest = root.join("Cargo.toml");

    assert_eq!(
        fs::write(
            &manifest,
            "[package]\nname = \"demo\"\n[dependencies]\nclippy_utils = { workspace = true }\n"
        )
        .ok(),
        Some(())
    );
    assert_eq!(
        fs::write(
            &ws_manifest,
            "[workspace]\nmembers = [\"tools/demo\"]\n[workspace.dependencies]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", branch = \"main\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_err(check_workspace_git_pins(&root, &manifest));

    assert_eq!(
        fs::write(
            &ws_manifest,
            "[workspace]\nmembers = [\"tools/demo\"]\n[patch.crates-io]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", branch = \"main\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_err(check_workspace_git_pins(&root, &manifest));

    assert_eq!(
        fs::write(
            &ws_manifest,
            "[workspace]\nmembers = [\"tools/demo\"]\n[workspace.dependencies]\nclippy_utils = { git = \"https://github.com/rust-lang/rust-clippy\", rev = \"0123456789abcdef0123456789abcdef01234567\" }\n"
        )
        .ok(),
        Some(())
    );
    assert_ok(check_workspace_git_pins(&root, &manifest));

    drop(fs::remove_dir_all(&root));
}

#[test]
fn inventory_json_preserves_workload_identity_across_sibling_and_literal_path_edits() {
    let root = scratch_dir("inv-json");
    let fixture_dir = root.join("tests/fixtures/group/corpus");
    assert_eq!(fs::create_dir_all(&fixture_dir).ok(), Some(()));
    let manifest = fixture_dir.join("case.toml");
    let base = r#"[[files]]
path = "source/input.ts"
roles = ["input"]
sha256 = "source"
[[files]]
path = "expected.txt"
roles = ["expected"]
sha256 = "answer"
[components]
probe = "src/probe/service.rs"
[expected_outputs]
probe = ["value"]
sibling = ["value"]
[[points]]
operation = "probe"
point = "probe"
calls = 1
counts = {}
[operations]
probe = 1
"#;
    assert_eq!(fs::write(&manifest, base).ok(), Some(()));
    let first = match inventory_json(&root, Some("probe")) {
        Ok(val) => val,
        Err(error) => panic!("base inventory_json: {error}"),
    };
    let w1 = first["probe"]["group/corpus/case.toml"]["workload"]
        .as_str()
        .map(ToOwned::to_owned);
    let d1 = first["probe"]["group/corpus/case.toml"]["digest"]
        .as_str()
        .map(ToOwned::to_owned);

    let with_sibling = format!("{base}sibling = 2\n");
    assert_eq!(fs::write(&manifest, &with_sibling).ok(), Some(()));
    let second = match inventory_json(&root, Some("probe")) {
        Ok(val) => val,
        Err(error) => panic!("sibling inventory_json: {error}"),
    };
    assert_eq!(
        second["probe"]["group/corpus/case.toml"]["workload"].as_str(),
        w1.as_deref()
    );
    assert_ne!(
        second["probe"]["group/corpus/case.toml"]["digest"].as_str(),
        d1.as_deref()
    );

    let renamed = base.replace(
        "path = \"source/input.ts\"",
        "path = \"source/input.ts.capture\"\nliteral_path = \"source/input.ts\"",
    );
    assert_eq!(fs::write(&manifest, &renamed).ok(), Some(()));
    let third = match inventory_json(&root, Some("probe")) {
        Ok(val) => val,
        Err(error) => panic!("literal_path inventory_json: {error}"),
    };
    assert_eq!(
        third["probe"]["group/corpus/case.toml"]["workload"].as_str(),
        w1.as_deref()
    );
    assert!(
        third["probe"]["group/corpus/case.toml"]["stored_workload"]
            .as_str()
            .is_some()
    );

    drop(fs::remove_dir_all(&root));
}

#[test]
fn callgrind_summary_parser_extracts_exact_counters_and_estimated_cycles() {
    let sample = "\
# callgrind format
version: 1
creator: callgrind-3.24.0
events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw
summary: 50000000 12000000 9000000 1000 2000 3000 100 200 300
";
    let metrics = match parse_callgrind_summary(sample) {
        Ok(val) => val,
        Err(error) => panic!("expected valid callgrind summary: {error}"),
    };
    assert_eq!(
        metrics,
        CallgrindMetrics {
            instructions: 50_000_000,
            data_reads: 12_000_000,
            data_writes: 9_000_000,
            l1_misses: 6_000,
            ll_misses: 600,
            estimated_cycles: 50_120_000,
        }
    );
}

#[test]
fn callgrind_summary_parser_rejects_missing_or_zero_instructions() {
    assert_err(parse_callgrind_summary("events: Ir Dr Dw\n"));
    assert_err(parse_callgrind_summary("summary: 1 2 3\n"));
    assert_err(parse_callgrind_summary(
        "events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw\nsummary: 0 0 0 0 0 0 0 0 0\n",
    ));
    assert_err(parse_callgrind_summary(
        "events: Ir Dr\nsummary: 100 200 300\n",
    ));
    assert_err(parse_callgrind_summary(
        "events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw\nsummary: 10 2 3 4 5 6 7 8 nope\n",
    ));
}

#[test]
fn callgrind_bmf_formatter_emits_sorted_asymptote_bmf_json() {
    assert_err(format_callgrind_bmf(&BTreeMap::new()));
    let mut results = BTreeMap::new();
    let _prev: Option<CallgrindMetrics> = results.insert(
        "engine/execute".to_owned(),
        CallgrindMetrics {
            instructions: 1_000,
            data_reads: 200,
            data_writes: 100,
            l1_misses: 10,
            ll_misses: 2,
            estimated_cycles: 1_300,
        },
    );
    let rendered = match format_callgrind_bmf(&results) {
        Ok(val) => val,
        Err(error) => panic!("expected valid BMF JSON: {error}"),
    };
    let parsed: serde_json::Value = match serde_json::from_str(&rendered) {
        Ok(val) => val,
        Err(error) => panic!("expected parseable JSON: {error}"),
    };
    assert_eq!(
        parsed,
        json!({
            "engine/execute": {
                "estimated-cycles": { "value": 1_300_u64 },
                "instructions": { "value": 1_000_u64 },
                "l1-misses": { "value": 10_u64 },
                "ll-misses": { "value": 2_u64 }
            }
        })
    );
}

#[test]
fn callgrind_summary_parser_treats_omitted_trailing_zeros_as_zero() {
    let sample = "\
events: Ir Dr Dw I1mr D1mr D1mw ILmr DLmr DLmw
summary: 10000 3000 2000 50 40 10 5
";
    let metrics = match parse_callgrind_summary(sample) {
        Ok(val) => val,
        Err(error) => panic!("expected trailing-zero summary to parse: {error}"),
    };
    assert_eq!(
        metrics,
        CallgrindMetrics {
            instructions: 10_000,
            data_reads: 3_000,
            data_writes: 2_000,
            l1_misses: 100,
            ll_misses: 5,
            estimated_cycles: 11_500,
        }
    );
    assert_eq!(
        callgrind_benchmark_name("idiomatic-sh-ryo-ryoql", "ryoql.pattern"),
        "ryoql/pattern"
    );
    assert_eq!(
        callgrind_benchmark_name(
            "idiomatic-sh-ryo-operators",
            "operators.direct_match.evaluator"
        ),
        "operators/direct_match.evaluator"
    );
    assert_eq!(
        callgrind_benchmark_name("idiomatic-sh-ryo-query", "query"),
        "query/query"
    );
    assert_eq!(
        callgrind_benchmark_name("idiomatic-sh-ryo-engine", "custom.op"),
        "engine/custom.op"
    );
}

#[test]
fn default_callgrind_cases_exist_in_workspace_replay_inventory() {
    let ryo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../projects/ryo");
    let pkg_dirs = BTreeMap::from([
        (
            "idiomatic-sh-ryo-ryoql",
            ryo_root.join("crates/kernel/ryoql"),
        ),
        ("idiomatic-sh-ryo-plan", ryo_root.join("crates/kernel/plan")),
        (
            "idiomatic-sh-ryo-operators",
            ryo_root.join("crates/kernel/operators"),
        ),
        (
            "idiomatic-sh-ryo-query",
            ryo_root.join("crates/workflows/query"),
        ),
    ]);
    let mut inventories = BTreeMap::new();
    for (pkg, dir) in pkg_dirs {
        let pkg_inv = match inventory(&dir, None) {
            Ok(inv) => inv,
            Err(error) => panic!("failed to load inventory for {pkg}: {error}"),
        };
        let _prev = inventories.insert(pkg, pkg_inv);
    }

    let mut seen_benchmarks = BTreeSet::new();
    for (pkg, op, bench) in DEFAULT_CALLGRIND_CASES {
        let Some(pkg_inv) = inventories.get(pkg) else {
            panic!("unexpected default callgrind package: {pkg}");
        };
        let registered = pkg_inv.operations.contains_key(op) || pkg_inv.workflows.contains_key(op);
        assert!(
            registered,
            "default callgrind op {pkg}::{op} is not registered in replay inventory"
        );
        assert_eq!(callgrind_benchmark_name(pkg, op), bench);
        assert!(
            seen_benchmarks.insert(bench),
            "duplicate default callgrind benchmark name: {bench}"
        );
    }
}

#[test]
fn callgrind_cli_rejects_case_without_package_and_unknown_flags() {
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("callgrind"),
        OsString::from("--case"),
        OsString::from("engine.execute"),
    ]));
    assert_err(run_cli([
        OsString::from("ryo-replay"),
        OsString::from("callgrind"),
        OsString::from("--bogus"),
    ]));
}
