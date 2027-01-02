use super::compare::*;
use super::eval::*;
use super::oxlint::*;
use super::report::*;
use super::ruff::*;
use super::*;
use std::collections::BTreeSet;

#[test]
fn archived_selection_and_observers_cannot_shrink_workload() {
    let repo_root = locate_repo_root().expect("repo root");
    let pack = repo_root
        .join("projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff");
    let tmp = tempfile::tempdir().expect("tempdir");
    let archive = tmp.path().join("original.json");
    let original = serde_json::json!({
        "parser_configuration": "python-target=3.10",
        "rule_context": { "tables": {} },
        "selected_rules": ["RUF100"],
        "rule_observations": { "RUF100": [] },
        "query_modules": {},
        "rule_applicability": {},
    });
    fs::write(&archive, serde_json::to_string(&original).expect("json")).expect("write");
    let work = tmp.path().join("work");
    fs::create_dir_all(&work).expect("work");

    let cfg = TargetCorpus {
        lang: None,
        mode: String::from("python"),
        repo_rel: Some(String::from(".")),
        cache_repo_rel: None,
        repo_path_override: None,
        subdir: None,
        files_rel: None,
        request_rel: Some(String::from("original.json")),
        oracle_rel: None,
        unsorted_oracle_rel: None,
        sha256_unsorted: None,
        tastemaker_pack_rel: None,
        subset: None,
        use_python_pack: true,
        use_rust_pack: false,
        use_typescript_pack: false,
        native_oxlint_oracle: false,
        oxlint_input_errors: None,
        expected_rules: None,
        archived_findings: None,
        expected_findings: None,
        require_exact_oracle: true,
        max_oracle_missing: 0,
        max_oracle_extra: 0,
        dedup_compare: false,
        max_unknowns: 0,
        max_refused_files: 0,
    };
    let (args, _) = build_base_args(
        &cfg,
        Some(tmp.path()),
        tmp.path(),
        &pack,
        &pack,
        &pack,
        &work,
    )
    .expect("build_base_args");
    let req_pos = args
        .iter()
        .position(|a| a == "--request-json")
        .expect("--request-json");
    let effective: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&args[req_pos + 1]).expect("read")).expect("json");
    let manifest: toml::Table =
        toml::from_str(&fs::read_to_string(pack.join("benchmark.toml")).expect("toml"))
            .expect("parse");
    let expected_app =
        serde_json::to_value(manifest.get("rule-applicability").expect("app")).expect("value");
    assert_eq!(
        effective,
        serde_json::json!({
            "parser_configuration": "python-target=3.10",
            "rule_context": { "tables": {} },
            "rule_applicability": expected_app,
        })
    );
    assert!(args.iter().any(|a| a == "--include-ruf100"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&archive).expect("orig"))
            .expect("json"),
        original
    );

    let mut all_rules = BTreeSet::new();
    for key in ["defaults", "supporting-rules"] {
        for item in manifest[key].as_array().expect("arr") {
            all_rules.insert(item.as_str().expect("str").to_owned());
        }
    }
    let mut discovered = BTreeSet::new();
    for entry in fs::read_dir(pack.join("rules")).expect("rules") {
        let path = entry.expect("entry").path();
        if path.join("query.star").is_file() {
            discovered.insert(
                path.file_name()
                    .expect("name")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    assert_eq!(all_rules, discovered);

    let corpora: CorporaFile = toml::from_str(
        &fs::read_to_string(repo_root.join("tools/perf/e2e-gate/corpora.toml")).expect("corpora"),
    )
    .expect("parse corpora");
    for (name, target) in &corpora.targets {
        assert!(
            target.lang.as_deref().is_some_and(|l| !l.trim().is_empty()),
            "target {name} must declare a non-empty lang"
        );
        if target.mode == "python" {
            assert_eq!(target.expected_rules, Some(all_rules.len()));
        }
    }
}

#[test]
fn native_ruff_delta_preserves_adjudication_and_updates_dependent_rule() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let pack = tmp.path().join("pack");
    for rule in ["RUF100", "E501"] {
        let q = pack.join("rules").join(rule).join("query.star");
        fs::create_dir_all(q.parent().expect("parent")).expect("mkdir");
        fs::write(&q, "").expect("touch");
    }
    let binary = tmp.path().join("ruff");
    fs::write(&binary, b"fixture").expect("write");
    let sha = sha256_file_hex(&binary).expect("sha");
    fs::write(
        pack.join("benchmark.toml"),
        format!(
            "version = \"0.16.5\"\nsha256 = [\"{sha}\"]\ndefaults = [\"RUF100\"]\nsupporting-rules = [\"E501\"]\n"
        ),
    )
    .expect("manifest");
    let request = tmp.path().join("request.json");
    fs::write(
        &request,
        r#"{"parser_configuration":"python-target=3.10","selected_rules":["RUF100"]}"#,
    )
    .expect("req");
    let archive = tmp.path().join("archive");
    fs::write(&archive, "old-RUF100\nadjudicated\n").expect("archive");
    let result = tmp.path().join("result");

    let files_path = tmp.path().join("files");
    let inputs = RuffOracleInputs {
        pack: &pack,
        request_path: &request,
        root: tmp.path(),
        file_list: &files_path,
        legacy_path: &archive,
        output: &result,
        dedup: false,
    };
    let count = extend_ruff_oracle_with(&inputs, &binary, |_bin, _root, _files, rules, target| {
        assert_eq!(target, "py310");
        let mut map = BTreeMap::new();
        if rules.contains("E501") {
            map.insert(String::from("new-E501"), 2);
            map.insert(String::from("unchanged"), 1);
        } else {
            map.insert(String::from("old-RUF100"), 1);
            map.insert(String::from("unchanged"), 1);
        }
        Ok(map)
    })
    .expect("extend");
    assert_eq!(count, 2);
    let lines: Vec<String> = fs::read_to_string(&result)
        .expect("read")
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    assert_eq!(lines, vec!["adjudicated", "new-E501", "new-E501"]);

    fs::remove_file(pack.join("rules/E501/query.star")).expect("unlink");
    let err = extend_ruff_oracle_with(&inputs, &binary, |_bin, _root, _files, _rules, _target| {
        Ok(BTreeMap::new())
    })
    .expect_err("missing query");
    assert!(err.contains("E501"), "{err}");
}

#[test]
fn oxlint_first_label_is_anchor_even_when_context_comes_earlier() {
    let row = serde_json::json!({
        "filename": "src/main.ts",
        "code": "typescript(no-non-null-asserted-optional-chain)",
        "labels": [
            { "span": { "offset": 17, "length": 1 } },
            { "span": { "offset": 10, "length": 2 } }
        ]
    });
    let files = BTreeSet::from([String::from("src/main.ts")]);
    let rules = BTreeSet::from([String::from(
        "typescript.no-non-null-asserted-optional-chain",
    )]);
    assert_eq!(
        parse_oxlint_finding(&row, &files, &rules).expect("finding"),
        OracleFinding {
            rule: String::from("typescript.no-non-null-asserted-optional-chain"),
            file: String::from("src/main.ts"),
            start: 17,
            end: 18,
        }
    );
}

#[test]
fn oxlint_diagnostic_must_belong_to_selected_workload() {
    let row = serde_json::json!({
        "filename": "a.ts",
        "code": "eslint(example)",
        "labels": [{ "span": { "offset": 0, "length": 1 } }]
    });
    for (files, rules) in [
        (
            BTreeSet::from([String::from("other.ts")]),
            BTreeSet::from([String::from("eslint.example")]),
        ),
        (
            BTreeSet::from([String::from("a.ts")]),
            BTreeSet::from([String::from("eslint.other")]),
        ),
    ] {
        let err = parse_oxlint_finding(&row, &files, &rules).expect_err("outside");
        assert!(err.contains("outside the workload"), "{err}");
    }
}

#[test]
fn ruff_byte_offset_handles_utf8_crlf_cr_and_bom() {
    let data = b"\xef\xbb\xbf\xc3\xa9 = 1\r\nx = 2\ry = 3";
    let starts = compute_line_starts(data);
    assert_eq!(starts, vec![3, 11, 17]);
    assert_eq!(ruff_byte_offset(data, &starts, 1, 1).expect("r1c1"), 3);
    assert_eq!(ruff_byte_offset(data, &starts, 1, 2).expect("r1c2"), 5);
    assert_eq!(ruff_byte_offset(data, &starts, 2, 1).expect("r2c1"), 11);
    assert_eq!(ruff_byte_offset(data, &starts, 3, 1).expect("r3c1"), 17);
}

#[test]
fn vm_hwm_parser_extracts_peak_rss_mb() {
    let status = "Name:\te2e-shootout\nVmPeak:\t204800 kB\nVmHWM:\t  65536 kB\n";
    assert_eq!(parse_vm_hwm_mb(status), Some(64.0));
    assert_eq!(parse_vm_hwm_mb("Name:\tx\n"), None);
}

#[test]
fn write_reports_emits_report_json_markdown_and_bmf() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let rows = vec![GateRow {
        target: String::from("typescript"),
        pass: String::from("cold 10w"),
        files: 709,
        rules: 96,
        source_bytes: 53_477_376,
        parity: String::from("164/164"),
        wall_s: 5.1,
        cpu_s: 20.4,
        wall_mb_per_s: 10.0,
        cpu_mb_per_s: 2.5,
        process_wall_s: 5.3,
        process_cpu_s: 20.6,
        rss_mb: 3800.0,
        det: String::from("base"),
        effective_workers: Some(10),
        sha256_all: Some(String::from("deadbeef")),
        sha256_unsorted: String::from("abcd"),
        unknowns: Some(0),
        unread: Some(0),
        ok: true,
        oracle: Some(OracleComparison {
            oracle_count: 164,
            actual_count: 164,
            exact_match: true,
            missing: 0,
            extra: 0,
            missing_top: Vec::new(),
            extra_top: Vec::new(),
        }),
        inc_meta: None,
        refused_files: None,
        refused: None,
    }];
    let summary_file = tmp.path().join("step_summary.md");
    write_reports_with_summary(
        tmp.path(),
        "nightly",
        "hosted-public-ecosystem+torture",
        &rows,
        &[],
        5.3,
        Some(&summary_file),
    )
    .expect("write_reports");
    assert!(
        fs::read_to_string(&summary_file)
            .expect("step summary")
            .contains("164/164")
    );
    let report_json: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(tmp.path().join("report.json")).expect("report.json"),
    )
    .expect("json");
    assert_eq!(report_json["ok"], serde_json::json!(true));
    assert_eq!(
        report_json["rows"][0]["oracle"]["exact_match"],
        serde_json::json!(true)
    );
    let md = fs::read_to_string(tmp.path().join("report.md")).expect("report.md");
    assert!(md.contains("164/164"));
    assert!(md.contains("Wall MB/s"));
    assert!(md.contains("CPU MB/s"));
    assert!(md.contains("Diagnostic Oracle Parity"));
    let bmf: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(tmp.path().join("bmf.json")).expect("bmf.json"))
            .expect("bmf");
    assert_eq!(
        bmf["typescript/cold-10w"]["wall_s"]["value"],
        serde_json::json!(5.1)
    );
    assert_eq!(
        bmf["typescript/cold-10w"]["wall_mb_per_s"]["value"],
        serde_json::json!(10.0)
    );
    assert_eq!(
        bmf["typescript/cold-10w"]["cpu_mb_per_s"]["value"],
        serde_json::json!(2.5)
    );
}

#[test]
fn torture_fixture_generators_create_expected_files() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (specs, gen_ms) = torture::generate_all_torture_fixtures(tmp.path()).expect("gen");
    assert!(gen_ms >= 0.0);
    assert_eq!(specs.len(), 4);
    assert!(
        specs["torture-python"]
            .repo_dir
            .join("minified_1mb.py")
            .is_file()
    );
    assert!(
        specs["torture-rust"]
            .repo_dir
            .join("match_200.rs")
            .is_file()
    );
    assert!(
        specs["torture-typescript"]
            .repo_dir
            .join("regex_516.ts")
            .is_file()
    );
    assert!(
        specs["torture-tastemaker"]
            .tastemaker_pack
            .as_ref()
            .expect("pack")
            .is_file()
    );
}

#[test]
fn nightly_summary_only_claims_worker_counts_compared() {
    assert_eq!(nightly_determinism(1), "cold 1w==warm 1w");
    assert_eq!(nightly_determinism(4), "1w==4w==warm");
}

#[test]
fn clamped_worker_pool_does_not_claim_unverified_parallel_determinism() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = Some(format!("{:x}", Sha256::digest(PUBLICATION)));
    let run = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 10,
        include_1w: true,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: dir,
    };
    let child = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut summary = child_summary_for_pass(PUBLICATION, is_warm);
        summary["effective_workers"] = 1.into();
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: summary.to_string(),
        })
    };
    let (rows, failures) = evaluate_target("polars", &cfg, &run, child).unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(rows[2].det, "1w==1w (clamped)");
    assert_eq!(
        nightly_determinism(nightly_effective_workers(&rows, 10)),
        "cold 1w==warm 1w"
    );
}

const PUBLICATION: &str = "1\n2\n";
const REORDERED: &str = "2\n1\n";

fn child_summary_for_pass(stream: &str, warm: bool) -> serde_json::Value {
    let one = crate::sha256_sorted_paths(["src/a.rs"]);
    let empty = crate::sha256_sorted_paths(std::iter::empty::<&str>());
    serde_json::json!({
        "effective_workers": 10,
        "rules_loaded": 1,
        "files_listed": 1,
        "files_selected": 1,
        "source_bytes": 1_048_576,
        "selected_paths_sha256": one,
        "live_paths_sha256": if warm { empty.clone() } else { one.clone() },
        "replayed_paths_sha256": if warm { one } else { empty },
        "rows_emitted": 2,
        "wall_ms": 1.0,
        "cpu_ms": 1.0,
        "wall_mb_per_s": 1000.0,
        "cpu_mb_per_s": 1000.0,
        "proc_wall_s": 0.001,
        "proc_cpu_s": 0.001,
        "peak_rss_mb": 1.0,
        "unknowns": 0,
        "unread": 0,
        "tally_reads": if warm { 0 } else { 1 },
        "tally_files": if warm { 0 } else { 1 },
        "tally_evaluated": if warm { 0 } else { 1 },
        "cache_replayed": if warm { 1 } else { 0 },
        "warm_cache_loaded": if warm { 1 } else { 0 },
        "warm_cache_created": if warm { 0 } else { 1 },
        "tally_refused_files": 0,
        "tally_refused": 0,
        "refused_files": [],
        "sha256_all": format!("{:x}", Sha256::digest(PUBLICATION)),
        "sha256_dedup": format!("{:x}", Sha256::digest(PUBLICATION)),
        "sha256_unsorted": format!("{:x}", Sha256::digest(stream)),
    })
}

fn set_pass_paths(s: &mut serde_json::Value, paths: &[&str], warm: bool) {
    let sha = crate::sha256_sorted_paths(paths.iter().copied());
    let empty = crate::sha256_sorted_paths(std::iter::empty::<&str>());
    s["selected_paths_sha256"] = sha.clone().into();
    s["live_paths_sha256"] = if warm { empty.clone() } else { sha.clone() }.into();
    s["replayed_paths_sha256"] = if warm { sha } else { empty }.into();
}

fn child_summary(stream: &str) -> serde_json::Value {
    child_summary_for_pass(stream, false)
}

#[test]
fn summary_rejects_missing_counters_and_refusal_accounting() {
    for required in [
        "files_selected",
        "selected_paths_sha256",
        "live_paths_sha256",
        "replayed_paths_sha256",
        "sha256_dedup",
        "unknowns",
        "unread",
        "tally_reads",
        "tally_files",
        "tally_evaluated",
        "cache_replayed",
        "tally_refused_files",
        "tally_refused",
        "refused_files",
        "proc_wall_s",
        "proc_cpu_s",
        "peak_rss_mb",
    ] {
        let mut summary = child_summary(PUBLICATION);
        summary.as_object_mut().unwrap().remove(required);
        let err = parse_summary(&summary.to_string(), "cold")
            .expect_err(&format!("missing {required} must fail parse_summary"));
        assert!(err.contains(required), "{required}: {err}");
    }

    let mut bad_refused = child_summary(PUBLICATION);
    bad_refused["tally_refused_files"] = 2.into();
    bad_refused["tally_refused"] = 2.into();
    bad_refused["refused_files"] = serde_json::json!(["a.py", "b.py"]);
    assert!(
        parse_summary(&bad_refused.to_string(), "cold").is_err(),
        "tally_refused_files > files_selected must fail"
    );

    let mut mismatch_refused_paths = child_summary(PUBLICATION);
    mismatch_refused_paths["tally_refused_files"] = 1.into();
    mismatch_refused_paths["tally_refused"] = 1.into();
    mismatch_refused_paths["refused_files"] = serde_json::json!([]);
    assert!(
        parse_summary(&mismatch_refused_paths.to_string(), "cold").is_err(),
        "refused_files len mismatch must fail"
    );
}

#[test]
fn summary_requires_a_valid_publication_hash() {
    let mut summary = child_summary(PUBLICATION);
    parse_summary(&summary.to_string(), "cold").expect("valid summary");
    summary.as_object_mut().unwrap().remove("sha256_unsorted");
    for invalid in [
        None,
        Some("a".repeat(63)),
        Some("z".repeat(64)),
        Some("A".repeat(64)),
    ] {
        if let Some(hash) = invalid {
            summary["sha256_unsorted"] = hash.into();
        }
        let err = parse_summary(&summary.to_string(), "cold").unwrap_err();
        assert!(err.contains("sha256_unsorted"), "{err}");
    }
}

#[test]
fn corpora_reject_invalid_publication_pins() {
    let corpora = fs::read_to_string("../corpora.toml").unwrap();
    let config: CorporaFile = toml::from_str(&corpora).expect("valid corpora");
    let pin = config.targets["polars"].sha256_unsorted.as_ref().unwrap();
    for invalid in [
        "a".repeat(63),
        "a".repeat(65),
        "A".repeat(64),
        "g".repeat(64),
    ] {
        let err = toml::from_str::<CorporaFile>(&corpora.replace(pin, &invalid))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("sha256_unsorted") && err.contains("64 lowercase hex"),
            "{err}"
        );
    }
}

#[test]
fn corpora_rejects_hand_maintained_wall_and_rss_ceilings_and_bmf_is_sole_perf_ratchet() {
    let corpora = fs::read_to_string("../corpora.toml").unwrap();
    for forbidden in [
        "max_cold_10w_wall_s = 1.0",
        "max_cold_10w_rss_mb = 100.0",
        "max_warm_10w_wall_s = 1.0",
        "max_warm_10w_rss_mb = 100.0",
        "max_cold_1w_wall_s = 1.0",
        "max_cold_1w_rss_mb = 100.0",
        "max_inc_1f_wall_s = 1.0",
        "max_inc_full_rss_mb = 100.0",
    ] {
        let poisoned = format!("{corpora}\n{forbidden}\n");
        let err = toml::from_str::<CorporaFile>(&poisoned)
            .expect_err(&format!("corpora.toml must reject `{forbidden}`"))
            .to_string();
        assert!(
            err.contains("unknown field"),
            "expected deny_unknown_fields rejection for `{forbidden}`, got: {err}"
        );
    }

    let parsed = parse_gate_cli(vec![
        String::from("--nightly"),
        String::from("--bmf"),
        String::from("--corpora"),
        String::from("tools/perf/e2e-gate/corpora.toml"),
    ])
    .expect("valid --nightly --bmf --corpora CLI");
    assert!(parsed.nightly);
    assert!(parsed.bmf);
    assert_eq!(
        parsed.corpora.as_deref(),
        Some(Path::new("tools/perf/e2e-gate/corpora.toml"))
    );
    let legacy_err = parse_gate_cli(vec![String::from("--budgets"), String::from("old.toml")])
        .expect_err("--budgets must be rejected");
    assert!(legacy_err.contains("unknown gate argument"), "{legacy_err}");

    // High wall time and Peak RSS do NOT fail corpus evaluation (Asymptote BMF owns perf ratchets),
    // while exact measurements flow directly into format_bmf with all 5 Asymptote BMF measures.
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
    let mut cfg = toml::from_str::<CorporaFile>(&corpora)
        .unwrap()
        .targets
        .remove("polars")
        .unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = Some(format!("{:x}", Sha256::digest(PUBLICATION)));
    let run = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 10,
        include_1w: true,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: dir,
    };
    let child = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(PUBLICATION, is_warm);
        if args.windows(2).any(|pair| pair == ["--workers", "1"]) {
            s["effective_workers"] = 1.into();
        }
        // Deliberately far above legacy wall/RSS ceilings; parity/determinism are clean.
        s["source_bytes"] = (10 * 1_048_576_u64).into();
        s["wall_ms"] = 999_000.0.into();
        s["cpu_ms"] = 1_234_500.0.into();
        s["wall_mb_per_s"] = 12.3456.into();
        s["cpu_mb_per_s"] = 4.5678.into();
        s["proc_wall_s"] = 1_000.5.into();
        s["proc_cpu_s"] = 1_235.25.into();
        s["peak_rss_mb"] = 99_999.5.into();
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 1_000.5,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows, failures) = evaluate_target("polars", &cfg, &run, child).unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| r.ok));
    let bmf = format_bmf(&rows);
    for bench in ["polars/cold-10w", "polars/warm-10w", "polars/cold-1w"] {
        assert_eq!(bmf[bench]["wall_s"]["value"], serde_json::json!(999.0));
        assert_eq!(bmf[bench]["cpu_s"]["value"], serde_json::json!(1234.5));
        assert_eq!(
            bmf[bench]["wall_mb_per_s"]["value"],
            serde_json::json!(12.346)
        );
        assert_eq!(
            bmf[bench]["cpu_mb_per_s"]["value"],
            serde_json::json!(4.568)
        );
        assert_eq!(
            bmf[bench]["process_wall_s"]["value"],
            serde_json::json!(1000.5)
        );
        assert_eq!(
            bmf[bench]["process_cpu_s"]["value"],
            serde_json::json!(1235.25)
        );
        assert_eq!(
            bmf[bench]["peak_rss_mb"]["value"],
            serde_json::json!(99999.5)
        );
    }
}

// Keep sorted results and timing fixed while varying the publication evidence.
fn publication_gate(
    pin: Option<&str>,
    oracle: Option<&str>,
    evidence: bool,
    summaries: [&str; 3],
) -> (Vec<GateRow>, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = pin.map(|data| format!("{:x}", Sha256::digest(data)));
    cfg.unsorted_oracle_rel = oracle.map(|data| {
        fs::write(dir.join("oracle"), data).unwrap();
        "oracle".to_owned()
    });
    let run = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: evidence.then_some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 10,
        include_1w: true,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: dir,
    };
    let mut streams = summaries.into_iter();
    let child = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut summary = child_summary_for_pass(streams.next().unwrap(), is_warm);
        if args.windows(2).any(|pair| pair == ["--workers", "1"]) {
            summary["effective_workers"] = 1.into();
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: summary.to_string(),
        })
    };
    evaluate_target("test", &cfg, &run, child).expect("keep target rows")
}

#[test]
fn publication_pins_are_independent() {
    for (pin, oracle) in [
        (Some(PUBLICATION), None),
        (None, Some(PUBLICATION)),
        (Some(PUBLICATION), Some(PUBLICATION)),
    ] {
        let (rows, failures) = publication_gate(pin, oracle, true, [PUBLICATION; 3]);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.ok));
    }
    for (pin, oracle, evidence, reason) in [
        (
            REORDERED,
            PUBLICATION,
            true,
            "unsorted oracle SHA-256 mismatch",
        ),
        (
            PUBLICATION,
            REORDERED,
            true,
            "publication mismatch at index 0",
        ),
        (PUBLICATION, PUBLICATION, false, "evidence root missing"),
    ] {
        let (rows, failures) =
            publication_gate(Some(pin), Some(oracle), evidence, [PUBLICATION; 3]);
        assert_eq!(rows.len(), 3);
        assert!(!rows[0].ok && rows[1].ok && rows[2].ok);
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains(reason), "{failures:?}");
    }
}

#[test]
fn publication_hash_mismatch_fails_the_affected_pass() {
    for (index, reason) in [(0, "cold 10w"), (1, "warm 10w"), (2, "cold 1w")] {
        let mut summaries = [PUBLICATION; 3];
        summaries[index] = REORDERED;
        let (rows, failures) = publication_gate(Some(PUBLICATION), None, true, summaries);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains(reason) && failures[0].contains("SHA-256 mismatch"),
            "{failures:?}"
        );
        assert!(!rows[index].ok);
        if index != 1 {
            assert_eq!(
                rows[index].sha256_unsorted,
                format!("{:x}", Sha256::digest(PUBLICATION))
            );
        }
        assert_eq!(rows.iter().filter(|row| !row.ok).count(), 1);
    }
}

#[test]
fn identical_publications_pass_including_empty_and_repeated_rows() {
    for stream in ["", "a\nb\na\n"] {
        assert_eq!(compare_publications(stream, stream), Ok(()));
    }
}

#[test]
fn reordered_multiset_passes_sorted_parity_but_fails_at_first_publication_difference() {
    let a = r#"{"rule":"a","file":"lib.rs","start":1,"end":2}"#;
    let b = r#"{"rule":"b","file":"lib.rs","start":3,"end":4}"#;
    let actual = [a, b, a].map(str::to_owned);
    let oracle = [a, a, b].map(str::to_owned);
    assert!(compare_finding_lines(&actual, &oracle, false).exact_match);
    assert!(!compare_finding_lines(&actual[..2], &oracle, false).exact_match);
    let err = compare_publications(&format!("{a}\n{b}\n{a}\n"), &format!("{a}\n{a}\n{b}\n"))
        .expect_err("reordered publication");
    assert_eq!(
        err,
        format!("unsorted publication mismatch at index 1 (zero-based): actual={b} expected={a}")
    );
}

#[test]
fn publication_compares_exact_bytes_and_reports_the_first_missing_row() {
    let err = compare_publications("a\n", "a\na\n").expect_err("short stream");
    assert!(err.contains("index 1"));
    assert!(err.contains("actual=<end of stream> expected=a"));
    assert!(compare_publications("a\na\n", "a\n").is_err());
    assert!(compare_publications("a", "a\n").is_err());
    assert!(compare_publications("a\r\n", "a\n").is_err());
}

#[test]
fn compare_finding_lines_counts_missing_extra_and_dedup() {
    let a = vec![
        String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
        String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
        String::from(r#"{"rule":"B","file":"f.py","start":2,"end":3}"#),
    ];
    let o = vec![
        String::from(r#"{"rule":"A","file":"f.py","start":0,"end":1}"#),
        String::from(r#"{"rule":"C","file":"f.py","start":4,"end":5}"#),
    ];
    let exact = compare_finding_lines(&a, &o, false);
    assert!(!exact.exact_match);
    assert_eq!((exact.missing, exact.extra), (1, 2));
    let dedup = compare_finding_lines(&a, &o, true);
    assert_eq!((dedup.missing, dedup.extra), (1, 1));
}

#[test]
fn warm_replay_fails_when_zero_hit_file_is_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.join("src/b.rs"), "fn b() {}\n").unwrap();
    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = None;
    cfg.unsorted_oracle_rel = None;
    let run = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 2,
        include_1w: false,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: dir,
    };
    let child = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut summary = child_summary_for_pass(PUBLICATION, is_warm);
        if !is_warm {
            // Cold processed 2 files (1 hit-producing + 1 zero-hit).
            summary["files_listed"] = 2.into();
            summary["files_selected"] = 2.into();
            set_pass_paths(&mut summary, &["src/a.rs", "src/b.rs"], false);
            summary["tally_reads"] = 2.into();
            summary["tally_files"] = 2.into();
            summary["tally_evaluated"] = 2.into();
        } else {
            // Warm silently dropped the zero-hit file: files_listed=1, cache_replayed=1.
            summary["files_listed"] = 1.into();
            summary["files_selected"] = 1.into();
            set_pass_paths(&mut summary, &["src/a.rs"], true);
            summary["cache_replayed"] = 1.into();
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: summary.to_string(),
        })
    };
    let (rows, failures) = evaluate_target("drop-zero-hit", &cfg, &run, child).unwrap();
    assert!(!rows[1].ok, "warm pass dropping a zero-hit file must fail");
    assert!(
        failures
            .iter()
            .any(|f| f.contains("warm") && (f.contains("determinism") || f.contains("cache miss"))),
        "expected warm failure when zero-hit file is dropped, got {failures:?}"
    );
}

#[test]
fn oxlint_refusal_fixture_still_enforces_ceiling_on_unexpected_refusals() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(
        dir.join("expected-errors.jsonl"),
        "{\"file\":\"bad.js\",\"message\":\"syntax error\",\"spans\":[]}\n",
    )
    .unwrap();
    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = None;
    cfg.unsorted_oracle_rel = None;
    cfg.oxlint_input_errors = Some(String::from("expected-errors.jsonl"));
    cfg.max_refused_files = 0;
    let run = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 2,
        include_1w: false,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: dir,
    };

    let repo_two = dir.join("repo_two");
    fs::create_dir_all(&repo_two).unwrap();
    fs::write(repo_two.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(repo_two.join("b.rs"), "fn b() {}\n").unwrap();
    cfg.repo_path_override = Some(repo_two);

    // 1. Only the expected Oxlint refusal -> PASSES.
    let child_expected = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(PUBLICATION, is_warm);
        s["files_listed"] = 2.into();
        s["files_selected"] = 2.into();
        set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
        if is_warm {
            s["cache_replayed"] = 2.into();
        } else {
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 1.into();
        }
        s["tally_refused_files"] = 1.into();
        s["tally_refused"] = 1.into();
        s["refused_files"] = serde_json::json!(["bad.js"]);
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows_ok, failures_ok) =
        evaluate_target("oxlint-expected", &cfg, &run, child_expected).unwrap();
    assert!(failures_ok.is_empty(), "{failures_ok:?}");
    assert!(rows_ok.iter().all(|r| r.ok));

    let repo_three = dir.join("repo_three");
    fs::create_dir_all(&repo_three).unwrap();
    fs::write(repo_three.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(repo_three.join("b.rs"), "fn b() {}\n").unwrap();
    fs::write(repo_three.join("c.rs"), "fn c() {}\n").unwrap();
    cfg.repo_path_override = Some(repo_three);

    // 2. Expected refusal PLUS an unexpected refusal on a clean zero-hit file -> FAILS!
    let child_unexpected = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(PUBLICATION, is_warm);
        s["files_listed"] = 3.into();
        s["files_selected"] = 3.into();
        set_pass_paths(&mut s, &["a.rs", "b.rs", "c.rs"], is_warm);
        if is_warm {
            s["cache_replayed"] = 3.into();
        } else {
            s["tally_reads"] = 3.into();
            s["tally_files"] = 3.into();
            s["tally_evaluated"] = 1.into();
        }
        s["tally_refused_files"] = 2.into();
        s["tally_refused"] = 2.into();
        s["refused_files"] = serde_json::json!(["bad.js", "clean_zero_hit.js"]);
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows_bad, failures_bad) =
        evaluate_target("oxlint-unexpected", &cfg, &run, child_unexpected).unwrap();
    assert!(!rows_bad[0].ok);
    assert!(
        failures_bad
            .iter()
            .any(|f| f.contains("unexpected refusals") && f.contains("clean_zero_hit.js")),
        "expected unexpected refusal failure, got {failures_bad:?}"
    );
}

#[test]
fn incremental_file_and_repo_scopes_pass_on_two_file_corpus_with_unchanged_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).unwrap();
    // Genuine 2-file Python corpus: 1 clean file with an F401 finding + 1 unchanged refused file.
    fs::write(repo_dir.join("clean.py"), "import os\nx = 1\n").unwrap();
    fs::write(repo_dir.join("broken.py"), "def broken(:\n").unwrap();

    let pack_root = locate_repo_root()
        .unwrap()
        .join("projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff");
    let req_path = tmp.path().join("request.json");
    fs::write(
        &req_path,
        serde_json::json!({
            "selected_rules": ["F401"],
            "parser_configuration": "3.12",
            "files": ["clean.py", "broken.py"]
        })
        .to_string(),
    )
    .unwrap();

    let base_cfg = TargetCorpus {
        lang: None,
        mode: String::from("python"),
        repo_rel: None,
        cache_repo_rel: None,
        repo_path_override: Some(repo_dir.clone()),
        subdir: None,
        files_rel: None,
        request_rel: Some(String::from("request.json")),
        oracle_rel: None,
        unsorted_oracle_rel: None,
        sha256_unsorted: None,
        tastemaker_pack_rel: None,
        subset: None,
        use_python_pack: true,
        use_rust_pack: false,
        use_typescript_pack: false,
        native_oxlint_oracle: false,
        oxlint_input_errors: None,
        expected_rules: Some(418),
        archived_findings: None,
        expected_findings: None,
        require_exact_oracle: false,
        max_oracle_missing: 0,
        max_oracle_extra: 0,
        dedup_compare: false,
        max_unknowns: 0,
        max_refused_files: 1,
    };

    let real_runner = |_: &Path, args: &[String]| match crate::run_cli_args_to_json(args) {
        Ok(lines) => Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stdout: format!("{}\n", lines.join("\n")),
            stderr: String::new(),
        }),
        Err(err) => Ok(ChildRun {
            rc: 1,
            proc_wall_s: 0.0,
            stdout: String::new(),
            stderr: err,
        }),
    };

    // 1. Exercise BOTH `file` (`inc-1f`) and `full` (`inc-full` repo-wide) scopes through `evaluate_target`.
    for scope in ["file", "full"] {
        let work = tmp.path().join(format!("work_{scope}"));
        fs::create_dir_all(&work).unwrap();
        let run = GateRun {
            binary: tmp.path(),
            gate_dir: tmp.path(),
            evidence_root: Some(tmp.path()),
            targets_cache: tmp.path(),
            py_pack: &pack_root,
            rs_pack: &pack_root,
            ts_pack: &pack_root,
            workers: 2,
            include_1w: false,
            include_incremental: true,
            incremental_scope: scope,
            work_dir: &work,
        };
        let (rows, failures) =
            evaluate_target(&format!("py2f-{scope}"), &base_cfg, &run, real_runner).unwrap();
        assert!(
            failures.is_empty(),
            "scope={scope} unexpected failures: {failures:?}"
        );
        assert_eq!(rows.len(), 3, "expected cold + warm + inc rows for {scope}");
        assert!(
            rows.iter().all(|r| r.ok),
            "all rows must pass for scope={scope}: {rows:?}"
        );
        let inc_meta = rows[2].inc_meta.as_ref().expect("inc_meta present");
        assert!(
            inc_meta.warm_cache_reused,
            "warm_cache_reused must be true for {scope}"
        );
        assert_eq!(inc_meta.warm_cache_loaded, 1);
        assert_eq!(inc_meta.warm_cache_created, 0);
        assert_eq!(inc_meta.files_listed, 2);
        if scope == "file" {
            assert_eq!(inc_meta.tally_files, 1);
            assert_eq!(rows[2].refused_files, Some(0));
        } else {
            assert_eq!(rows[2].refused_files, Some(1));
        }
    }

    // 2. Verify profiling parity from TWO IDENTICAL CLONED COPIES of the cold `.ryocache`
    //    directory so neither run contaminates the other's cache state.
    let cold_cache_dir = tmp.path().join("profile_parity_cold_cache");
    let copy_cache_dir = |src: &Path, dst: &Path| {
        fs::create_dir_all(dst).unwrap();
        for entry in fs::read_dir(src).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                fs::copy(entry.path(), dst.join(entry.file_name())).unwrap();
            }
        }
    };
    let make_args = |cache_dir: &Path, extra: &[&str]| -> Vec<String> {
        let mut args = vec![
            String::from("--mode"),
            String::from("python"),
            String::from("--repo-root"),
            repo_dir.display().to_string(),
            String::from("--python-pack"),
            pack_root.display().to_string(),
            String::from("--request-json"),
            req_path.display().to_string(),
            String::from("--cache-dir"),
            cache_dir.display().to_string(),
            String::from("--workers"),
            String::from("1"),
        ];
        for e in extra {
            args.push((*e).to_owned());
        }
        args
    };
    let cold_json = crate::run_cli_args_to_json(&make_args(&cold_cache_dir, &[])).unwrap();
    let cold_sum = parse_summary(&cold_json[0], "cold-parity").unwrap();
    assert_eq!(cold_sum.warm_cache_loaded, Some(0));
    assert_eq!(cold_sum.warm_cache_created, Some(1));

    for scope in ["file", "full"] {
        let cache_off = tmp.path().join(format!("profile_parity_{scope}_off"));
        let cache_on = tmp.path().join(format!("profile_parity_{scope}_on"));
        copy_cache_dir(&cold_cache_dir, &cache_off);
        copy_cache_dir(&cold_cache_dir, &cache_on);

        let inc_off_json = crate::run_cli_args_to_json(&make_args(
            &cache_off,
            &[
                "--incremental-edit-one-file",
                "--incremental-scope",
                scope,
                "--incremental-file",
                "clean.py",
            ],
        ))
        .unwrap();
        let inc_off = parse_summary(&inc_off_json[0], &format!("inc-{scope}-off")).unwrap();

        let inc_on_json = crate::run_cli_args_to_json(&make_args(
            &cache_on,
            &[
                "--incremental-edit-one-file",
                "--incremental-scope",
                scope,
                "--incremental-file",
                "clean.py",
                "--profile-stages",
            ],
        ))
        .unwrap();
        let inc_on = parse_summary(&inc_on_json[0], &format!("inc-{scope}-on")).unwrap();

        assert_eq!(inc_off.warm_cache_loaded, Some(1));
        assert_eq!(inc_off.warm_cache_created, Some(0));
        assert_eq!(inc_on.warm_cache_loaded, Some(1));
        assert_eq!(inc_on.warm_cache_created, Some(0));
        assert_eq!(inc_off.tally_evaluated, inc_on.tally_evaluated);
        assert_eq!(inc_off.cache_replayed, inc_on.cache_replayed);
        assert_eq!(inc_off.files_selected, inc_on.files_selected);
        assert_eq!(inc_off.selected_paths_sha256, inc_on.selected_paths_sha256);
        assert_eq!(inc_off.sha256_dedup, inc_on.sha256_dedup);
        if scope == "file" {
            assert_eq!(inc_off.files_selected, 1);
            assert_eq!(inc_off.tally_evaluated, 1);
        } else {
            assert_eq!(inc_off.files_selected, 2);
            assert_eq!(inc_off.tally_evaluated, 1);
        }
    }
}

#[test]
fn gate_rejects_warm_path_swap_unpinned_edit_missing_dump_and_disappeared_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(dir.join("b.rs"), "fn b() {}\n").unwrap();
    fs::write(
        dir.join("expected-errors.jsonl"),
        "{\"file\":\"bad.js\",\"message\":\"syntax error\",\"spans\":[]}\n",
    )
    .unwrap();

    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(dir.to_owned());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = None;
    cfg.unsorted_oracle_rel = None;

    // 1. Warm replay replacing zero-hit file `b.rs` with duplicate `a.rs` fails via `selected_paths_sha256`.
    let work1 = dir.join("work_warm_swap");
    fs::create_dir_all(&work1).unwrap();
    let run1 = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 2,
        include_1w: false,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: &work1,
    };
    let child_swap = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(PUBLICATION, is_warm);
        s["files_listed"] = 2.into();
        s["files_selected"] = 2.into();
        if is_warm {
            s["cache_replayed"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "a.rs"], true);
        } else {
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows1, failures1) = evaluate_target("warm-swap", &cfg, &run1, child_swap).unwrap();
    assert!(!rows1[1].ok);
    assert!(
        failures1
            .iter()
            .any(|f| f.contains("selected_paths_sha256 mismatch")),
        "expected selected_paths_sha256 mismatch, got {failures1:?}"
    );

    // 2. Oxlint refusal fixture fails closed when an expected refusal silently disappears.
    let mut cfg_ref = cfg.clone();
    cfg_ref.oxlint_input_errors = Some(String::from("expected-errors.jsonl"));
    cfg_ref.max_refused_files = 0;
    let work2 = dir.join("work_missing_ref");
    fs::create_dir_all(&work2).unwrap();
    let run2 = GateRun {
        work_dir: &work2,
        ..run1
    };
    let child_no_refusal = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], PUBLICATION).unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(PUBLICATION, is_warm);
        s["files_listed"] = 2.into();
        s["files_selected"] = 2.into();
        set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
        if is_warm {
            s["cache_replayed"] = 2.into();
        } else {
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 2.into();
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows2, failures2) =
        evaluate_target("missing-refusal", &cfg_ref, &run2, child_no_refusal).unwrap();
    assert!(!rows2[0].ok);
    assert!(
        failures2
            .iter()
            .any(|f| f.contains("missing expected oxlint refusals") && f.contains("bad.js")),
        "expected missing oxlint refusal failure, got {failures2:?}"
    );

    // 3. Incremental 1f child that substitutes an unpinned `edited_file` AND omits dump file fails closed.
    let work3 = dir.join("work_inc_pin");
    fs::create_dir_all(&work3).unwrap();
    let run3 = GateRun {
        include_incremental: true,
        incremental_scope: "file",
        work_dir: &work3,
        ..run1
    };
    let single_hit_a = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
    let child_inc_cheat = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], single_hit_a).unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
            fs::create_dir_all(&pair[1]).unwrap();
            fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
        }
        let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
        if !is_inc && let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
            fs::write(&pair[1], single_hit_a).unwrap();
        }
        let is_warm = !is_inc
            && args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(single_hit_a, is_warm);
        s["rows_emitted"] = 1.into();
        s["sha256_all"] = format!("{:x}", Sha256::digest(single_hit_a)).into();
        s["sha256_dedup"] = format!("{:x}", Sha256::digest(single_hit_a)).into();
        s["files_listed"] = 2.into();
        if is_inc {
            // Cheat: ignore caller's `--incremental-file a.rs`, report `b.rs`, and skip writing `--dump-jsonl`!
            s["files_selected"] = 1.into();
            s["edited_file"] = "b.rs".into();
            set_pass_paths(&mut s, &["b.rs"], false);
            s["warm_cache_loaded"] = 1.into();
            s["warm_cache_created"] = 0.into();
        } else {
            s["files_selected"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 2.into();
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows3, failures3) = evaluate_target("inc-cheat", &cfg, &run3, child_inc_cheat).unwrap();
    assert!(!rows3[2].ok);
    assert!(
        failures3
            .iter()
            .any(|f| f.contains("edited_file mismatch") && f.contains("a.rs")),
        "expected pinned edited_file mismatch, got {failures3:?}"
    );
    assert!(
        failures3
            .iter()
            .any(|f| f.contains("selected_paths_sha256 mismatch")),
        "expected selected_paths_sha256 mismatch, got {failures3:?}"
    );
    assert!(
        failures3
            .iter()
            .any(|f| f.contains("failed to read incremental dump")),
        "expected missing incremental dump failure, got {failures3:?}"
    );
}

#[test]
fn gate_enforces_independent_cold_inventory_unconditional_zero_hit_edit_and_full_dump_parity() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let repo = dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(repo.join("b.rs"), "fn b() {}\n").unwrap();

    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(repo.clone());
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = None;
    cfg.unsorted_oracle_rel = None;

    // 1. R5.05 A: Consistent selection bug across BOTH cold and warm (selecting `a.rs` twice
    //    instead of `a.rs` + `b.rs`) fails closed against parent gate's independent inventory.
    let work_a = dir.join("work_r505a");
    fs::create_dir_all(&work_a).unwrap();
    let run_a = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 2,
        include_1w: false,
        include_incremental: false,
        incremental_scope: "file",
        work_dir: &work_a,
    };
    let child_consistent_dup = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], "").unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
            fs::write(&pair[1], "").unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass("", is_warm);
        s["rows_emitted"] = 0.into();
        s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
        s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
        s["files_listed"] = 2.into();
        s["files_selected"] = 2.into();
        // Both cold and warm consistently report [a.rs, a.rs] instead of [a.rs, b.rs]!
        set_pass_paths(&mut s, &["a.rs", "a.rs"], is_warm);
        if is_warm {
            s["cache_replayed"] = 2.into();
        } else {
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 2.into();
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows_a, failures_a) =
        evaluate_target("r505a-dup", &cfg, &run_a, child_consistent_dup).unwrap();
    assert!(
        !rows_a[0].ok,
        "cold pass must fail against parent inventory"
    );
    assert!(
        failures_a
            .iter()
            .any(|f| f.contains("cold") && f.contains("workload selection mismatch")),
        "expected cold workload selection mismatch, got {failures_a:?}"
    );

    // 2. R5.05 B (zero-finding workload): Parent unconditionally pins the first deterministic
    //    eligible file (`a.rs`) via `--incremental-file` even when cold emitted 0 findings,
    //    and fails closed if child reports a different `edited_file`.
    let work_b = dir.join("work_r505b");
    fs::create_dir_all(&work_b).unwrap();
    let run_b = GateRun {
        include_incremental: true,
        incremental_scope: "file",
        work_dir: &work_b,
        ..run_a
    };
    let mut saw_pinned_arg: Option<String> = None;
    let child_zero_findings = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], "").unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
            fs::write(&pair[1], "").unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
            fs::create_dir_all(&pair[1]).unwrap();
            fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
        }
        let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
        if is_inc {
            saw_pinned_arg = args
                .windows(2)
                .find(|pair| pair[0] == "--incremental-file")
                .map(|pair| pair[1].clone());
        }
        let is_warm = !is_inc
            && args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass("", is_warm);
        s["rows_emitted"] = 0.into();
        s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
        s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
        s["files_listed"] = 2.into();
        if is_inc {
            s["files_selected"] = 1.into();
            s["edited_file"] = "b.rs".into(); // violates parent's pinned `a.rs`
            set_pass_paths(&mut s, &["b.rs"], false);
            s["warm_cache_loaded"] = 1.into();
            s["warm_cache_created"] = 0.into();
        } else {
            s["files_selected"] = 2.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], is_warm);
            if is_warm {
                s["cache_replayed"] = 2.into();
            } else {
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows_b, failures_b) =
        evaluate_target("r505b-zero", &cfg, &run_b, child_zero_findings).unwrap();
    assert_eq!(
        saw_pinned_arg.as_deref(),
        Some("a.rs"),
        "parent must unconditionally pass --incremental-file on zero-finding workloads"
    );
    assert!(!rows_b[2].ok);
    assert!(
        failures_b
            .iter()
            .any(|f| f.contains("edited_file mismatch") && f.contains("a.rs")),
        "expected edited_file mismatch on zero-finding workload, got {failures_b:?}"
    );

    // 2b. R5.05 B (no eligible file): A zero-finding workload with zero comment-safe files
    //     must fail closed in the parent gate WITHOUT invoking the incremental child!
    let empty_repo = dir.join("empty_repo");
    fs::create_dir_all(&empty_repo).unwrap();
    let mut cfg_empty = cfg.clone();
    cfg_empty.repo_path_override = Some(empty_repo);
    let work_b2 = dir.join("work_r505b_none");
    fs::create_dir_all(&work_b2).unwrap();
    let run_b2 = GateRun {
        work_dir: &work_b2,
        ..run_b
    };
    let mut inc_invoked = false;
    let child_empty = |_: &Path, args: &[String]| {
        if args.iter().any(|a| a == "--incremental-edit-one-file") {
            inc_invoked = true;
        }
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], "").unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
            fs::write(&pair[1], "").unwrap();
        }
        let is_warm = args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass("", is_warm);
        s["rows_emitted"] = 0.into();
        s["sha256_all"] = format!("{:x}", Sha256::digest(b"")).into();
        s["sha256_dedup"] = format!("{:x}", Sha256::digest(b"")).into();
        s["files_listed"] = 0.into();
        s["files_selected"] = 0.into();
        set_pass_paths(&mut s, &[], is_warm);
        s["tally_reads"] = 0.into();
        s["tally_files"] = 0.into();
        s["tally_evaluated"] = 0.into();
        s["cache_replayed"] = 0.into();
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows_b2, failures_b2) =
        evaluate_target("r505b-none", &cfg_empty, &run_b2, child_empty).unwrap();
    assert!(
        !inc_invoked,
        "parent must not invoke incremental child when no eligible file exists"
    );
    assert!(!rows_b2[2].ok);
    assert!(
        failures_b2
            .iter()
            .any(|f| f.contains("could not select an eligible comment-safe file")),
        "expected no-eligible-file failure, got {failures_b2:?}"
    );

    // 3. R5.05 C: Full-scope incremental run fails closed when dump is missing OR when dump
    //    contents diverge from cold dump even if summary counts/hashes claim parity!
    let cold_hit = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
    let spoofed_inc_hit = "{\"rule\":\"R\",\"file\":\"b.rs\",\"start\":0,\"end\":2}\n";
    for (case_name, write_inc_dump, expected_err) in [
        ("r505c-missing", None, "failed to read incremental dump"),
        (
            "r505c-mismatch",
            Some(spoofed_inc_hit),
            "canonical dump line-for-line mismatch",
        ),
    ] {
        let work_c = dir.join(format!("work_{case_name}"));
        fs::create_dir_all(&work_c).unwrap();
        let run_c = GateRun {
            include_incremental: true,
            incremental_scope: "full",
            work_dir: &work_c,
            ..run_a
        };
        let child_full_cheat = |_: &Path, args: &[String]| {
            if let Some(pair) = args
                .windows(2)
                .find(|pair| pair[0] == "--dump-unsorted-jsonl")
            {
                fs::write(&pair[1], cold_hit).unwrap();
            }
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
                fs::create_dir_all(&pair[1]).unwrap();
                fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
            }
            let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
            if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
                if !is_inc {
                    fs::write(&pair[1], cold_hit).unwrap();
                } else if let Some(contents) = write_inc_dump {
                    fs::write(&pair[1], contents).unwrap();
                }
            }
            let is_warm = !is_inc
                && args.iter().any(|a| a == "--cache-dir")
                && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
            let mut s = child_summary_for_pass(cold_hit, is_warm);
            s["rows_emitted"] = 1.into();
            s["sha256_all"] = format!("{:x}", Sha256::digest(cold_hit)).into();
            s["sha256_dedup"] = format!("{:x}", Sha256::digest(cold_hit)).into();
            s["files_listed"] = 2.into();
            s["files_selected"] = 2.into();
            if is_inc {
                s["edited_file"] = "a.rs".into();
                s["selected_paths_sha256"] = crate::sha256_sorted_paths(["a.rs", "b.rs"]).into();
                s["live_paths_sha256"] = crate::sha256_sorted_paths(["a.rs"]).into();
                s["replayed_paths_sha256"] = crate::sha256_sorted_paths(["b.rs"]).into();
                s["tally_reads"] = 1.into();
                s["tally_files"] = 1.into();
                s["tally_evaluated"] = 1.into();
                s["cache_replayed"] = 1.into();
                s["warm_cache_loaded"] = 1.into();
                s["warm_cache_created"] = 0.into();
            } else if is_warm {
                set_pass_paths(&mut s, &["a.rs", "b.rs"], true);
                s["cache_replayed"] = 2.into();
            } else {
                set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
                s["tally_reads"] = 2.into();
                s["tally_files"] = 2.into();
                s["tally_evaluated"] = 2.into();
            }
            Ok(ChildRun {
                rc: 0,
                proc_wall_s: 0.0,
                stderr: String::new(),
                stdout: s.to_string(),
            })
        };
        let (rows_c, failures_c) =
            evaluate_target(case_name, &cfg, &run_c, child_full_cheat).unwrap();
        assert!(!rows_c[2].ok, "{case_name} inc full must fail");
        assert!(
            failures_c.iter().any(|f| f.contains(expected_err)),
            "{case_name}: expected `{expected_err}`, got {failures_c:?}"
        );
    }
}

#[test]
fn r6_26_rejects_wrong_live_file_in_inc_full_non_unit_1w_workers_and_zero_rss() {
    // 1. parse_summary rejects peak_rss_mb == 0.0 as invalid measurement telemetry.
    let mut zero_rss = child_summary(PUBLICATION);
    zero_rss["peak_rss_mb"] = 0.0.into();
    let err_rss = parse_summary(&zero_rss.to_string(), "zero-rss")
        .expect_err("peak_rss_mb == 0.0 must be rejected");
    assert!(err_rss.contains("peak_rss_mb"), "{err_rss}");

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let repo = dir.join("repo");
    fs::create_dir_all(&repo).unwrap();
    fs::write(repo.join("a.rs"), "fn a() {}\n").unwrap();
    fs::write(repo.join("b.rs"), "fn b() {}\n").unwrap();

    let mut corpora: CorporaFile =
        toml::from_str(&fs::read_to_string("../corpora.toml").unwrap()).unwrap();
    let mut cfg = corpora.targets.remove("polars").unwrap();
    cfg.repo_path_override = Some(repo);
    cfg.expected_rules = Some(1);
    cfg.sha256_unsorted = None;
    cfg.unsorted_oracle_rel = None;

    // 2. Full incremental pass with tally_files=1 & cache_replayed=1 that ran the WRONG file
    //    live (`b.rs` live and `a.rs` replayed instead of edited `a.rs` live and `b.rs` replayed)
    //    must fail closed via independent `live_paths_sha256` and `replayed_paths_sha256`!
    let work_inc = dir.join("work_wrong_live");
    fs::create_dir_all(&work_inc).unwrap();
    let run_inc = GateRun {
        binary: dir,
        gate_dir: dir,
        evidence_root: Some(dir),
        targets_cache: dir,
        py_pack: dir,
        rs_pack: dir,
        ts_pack: dir,
        workers: 2,
        include_1w: true,
        include_incremental: true,
        incremental_scope: "full",
        work_dir: &work_inc,
    };
    let cold_hit = "{\"rule\":\"R\",\"file\":\"a.rs\",\"start\":0,\"end\":2}\n";
    let child_wrong_live_and_wrong_1w = |_: &Path, args: &[String]| {
        if let Some(pair) = args
            .windows(2)
            .find(|pair| pair[0] == "--dump-unsorted-jsonl")
        {
            fs::write(&pair[1], cold_hit).unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--dump-jsonl") {
            fs::write(&pair[1], cold_hit).unwrap();
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--cache-dir") {
            fs::create_dir_all(&pair[1]).unwrap();
            fs::write(Path::new(&pair[1]).join("fp.ryocache"), b"stub").unwrap();
        }
        let is_inc = args.iter().any(|a| a == "--incremental-edit-one-file");
        let is_1w = args
            .windows(2)
            .any(|pair| pair[0] == "--workers" && pair[1] == "1");
        let is_warm = !is_inc
            && !is_1w
            && args.iter().any(|a| a == "--cache-dir")
            && !args.iter().any(|a| a == "--dump-unsorted-jsonl");
        let mut s = child_summary_for_pass(cold_hit, is_warm);
        s["rows_emitted"] = 1.into();
        s["sha256_all"] = format!("{:x}", Sha256::digest(cold_hit)).into();
        s["sha256_dedup"] = format!("{:x}", Sha256::digest(cold_hit)).into();
        s["files_listed"] = 2.into();
        s["files_selected"] = 2.into();
        if is_inc {
            // Swap live vs replayed! Claims edited_file="a.rs", tally_files=1, cache_replayed=1,
            // but actually ran `b.rs` live and replayed `a.rs`!
            s["edited_file"] = "a.rs".into();
            s["selected_paths_sha256"] = crate::sha256_sorted_paths(["a.rs", "b.rs"]).into();
            s["live_paths_sha256"] = crate::sha256_sorted_paths(["b.rs"]).into();
            s["replayed_paths_sha256"] = crate::sha256_sorted_paths(["a.rs"]).into();
            s["tally_reads"] = 1.into();
            s["tally_files"] = 1.into();
            s["tally_evaluated"] = 1.into();
            s["cache_replayed"] = 1.into();
            s["warm_cache_loaded"] = 1.into();
            s["warm_cache_created"] = 0.into();
        } else if is_1w {
            // Cheat: 1w determinism pass reports effective_workers=4 instead of 1!
            s["effective_workers"] = 4.into();
            set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 2.into();
        } else if is_warm {
            set_pass_paths(&mut s, &["a.rs", "b.rs"], true);
            s["cache_replayed"] = 2.into();
        } else {
            set_pass_paths(&mut s, &["a.rs", "b.rs"], false);
            s["tally_reads"] = 2.into();
            s["tally_files"] = 2.into();
            s["tally_evaluated"] = 2.into();
        }
        Ok(ChildRun {
            rc: 0,
            proc_wall_s: 0.0,
            stderr: String::new(),
            stdout: s.to_string(),
        })
    };
    let (rows, failures) =
        evaluate_target("r6-26", &cfg, &run_inc, child_wrong_live_and_wrong_1w).unwrap();
    assert!(!rows[2].ok, "inc full with swapped live/replayed must fail");
    assert!(!rows[3].ok, "cold 1w with effective_workers != 1 must fail");
    assert!(
        failures
            .iter()
            .any(|f| f.contains("live_paths_sha256 mismatch")),
        "expected live_paths_sha256 mismatch, got {failures:?}"
    );
    assert!(
        failures
            .iter()
            .any(|f| f.contains("replayed_paths_sha256 mismatch")),
        "expected replayed_paths_sha256 mismatch, got {failures:?}"
    );
    assert!(
        failures
            .iter()
            .any(|f| f.contains("effective_workers=4 (expected exact 1)")),
        "expected effective_workers == 1 check failure, got {failures:?}"
    );
}
