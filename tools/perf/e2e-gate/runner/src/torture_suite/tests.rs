//! Exercise the generated inputs and safety thresholds.
use super::fixtures::gen_ts_wide_obj;
use super::scaling::{generate_high_hit_python_corpus, generate_mixed_parallel_python_corpus};
use std::collections::BTreeSet;

use super::*;

#[test]
fn every_canonical_pack_has_a_stress_case_and_a_fourfold_pair() {
    let stress: BTreeSet<_> = SYNTH_CASES.iter().map(|case| case.mode).collect();
    let paired: BTreeSet<_> = LINEARITY_SPECS.iter().map(|spec| spec.mode).collect();
    let expected: BTreeSet<_> = crate::pack_hygiene::canonical_modes().collect();
    assert_eq!(stress, expected);
    assert_eq!(paired, expected);
    let shapes: BTreeSet<_> = LINEARITY_SPECS.iter().map(|spec| spec.shape).collect();
    assert_eq!(shapes.len(), LINEARITY_SPECS.len());
    for spec in LINEARITY_SPECS {
        assert_eq!(spec.n_large, 4 * spec.n_small, "{}", spec.shape);
    }
}

#[test]
fn sorted_mapping_keys_increase_across_decimal_boundaries() {
    for name in ["yaml_sorted_mapping", "yaml_sorted_nested"] {
        let spec = LINEARITY_SPECS
            .iter()
            .find(|spec| spec.shape == name)
            .expect("sorted-key pair");
        let input = (spec.generator)(spec.n_large);
        let keys = input
            .lines()
            .filter_map(|line| line.split_once(": ").map(|(key, _)| key));
        assert_eq!(keys.clone().count(), spec.n_large);
        assert!(keys.is_sorted_by(|a, b| a < b));
        if name == "yaml_sorted_nested" {
            assert_eq!(input.matches("{a: 1, b: 2}").count(), spec.n_large * 10);
        }
    }
}

#[test]
fn reference_pairs_require_the_exact_missing_keys() {
    for name in [
        "json_reference_lookups",
        "yaml_reference_lookups",
        "json_swagger_security",
        "yaml_swagger_security",
    ] {
        let spec = LINEARITY_SPECS
            .iter()
            .find(|spec| spec.shape == name)
            .expect("lookup pair");
        for n in [spec.n_small, spec.n_large] {
            let input = (spec.generator)(n);
            assert!(spec.expected_references(n).is_some());
            assert_eq!(input.matches("missing").count(), n * spec.references.len());
            assert!(
                fixtures::verify_references(&input, std::io::empty(), spec.references, n).is_err()
            );
        }
    }
    let refset = &fixtures::REFERENCES[1..];
    let keys = "missingTag0 missingOp0 missingAuth0";
    let correct = r#"{"rule":"operation-tag-defined","start":0,"end":11}
{"rule":"oas3-document-relationships","start":12,"end":22}
{"rule":"oas3-operation-security-defined","start":23,"end":35}"#;
    assert!(fixtures::verify_references(keys, correct.as_bytes(), refset, 1).is_ok());
    assert!(
        fixtures::verify_references(keys, correct.replace("22", "21").as_bytes(), refset, 1)
            .is_err()
    );
    assert!(
        fixtures::verify_references(keys, format!("{correct}\n{correct}").as_bytes(), refset, 1)
            .is_err()
    );
}

#[test]
fn generates_every_torture_file_and_linearity_pair() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
    generate_synthetic_torture_fixtures(dir.path(), 0.01)?;

    assert_eq!(SYNTH_CASES.len(), 41);
    assert_eq!(REAL_CASES.len(), 16);
    assert_eq!(LINEARITY_SPECS.len(), 25);

    for case in &SYNTH_CASES {
        let p = dir.path().join(case.rel_file);
        assert!(p.is_file(), "missing synthetic fixture {}", case.rel_file);
        assert!(
            fs::metadata(&p).map_err(|error| error.to_string())?.len() > 0,
            "empty synthetic fixture {}",
            case.rel_file
        );
    }
    for (label, start, end) in [
        ("synth/bash-deep-250", "if true; then\n", "fi\n"),
        ("synth/elixir-deep-250", "if x do\n", "end\n"),
        ("synth/haskell-deep-250", "if True then (", ") else 0"),
    ] {
        let case = SYNTH_CASES
            .iter()
            .find(|case| case.label == label)
            .ok_or(label)?;
        let input = fs::read_to_string(dir.path().join(case.rel_file))
            .map_err(|error| error.to_string())?;
        assert_eq!(input.matches(start).count(), 250, "{label}");
        assert_eq!(
            input.matches(end).count(),
            if label.contains("elixir") { 252 } else { 250 },
            "{label}"
        );
    }
    for spec in &LINEARITY_SPECS {
        for suffix in ["1x", "4x"] {
            let rel = format!("linearity/{}_{suffix}.{}", spec.shape, spec.ext);
            let p = dir.path().join(&rel);
            assert!(p.is_file(), "missing linearity fixture {rel}");
            assert!(
                fs::metadata(&p).map_err(|error| error.to_string())?.len() > 0,
                "empty {rel}"
            );
        }
    }
    Ok(())
}

#[test]
fn metrics_run_ms_and_other_ms_clamp_cleanly() {
    let m = TortureChildMetrics {
        rules_loaded: 10,
        tally_evaluated: 1,
        canonical_dedup_findings: 0,
        tally_refused_files: 0,
        refused_error: None,
        sha256_dedup: String::from("abc123"),
        cache_replayed: 0,
        total_alloc_count: 120,
        total_alloc_bytes: 24_576,
        peak_rss_mb: 32.0,
        wall_ms: 100.0,
        proc_wall_s: 0.1,
        bind_ms: 10.0,
        compile_ms: 20.0,
        parse_ms: 15.0,
        projection_ms: 10.0,
        semantic_ms: 5.0,
        screen_ms: 5.0,
        match_ms: 20.0,
        publish_ms: 5.0,
        flow_ms: 2.0,
    };
    assert!((m.run_ms() - 70.0).abs() < 1e-6);
    assert!((m.other_ms() - 8.0).abs() < 1e-6);
}

#[test]
fn parse_child_metrics_rejects_empty_and_incomplete_json() {
    assert!(parse_child_metrics("{}").is_err());
    assert!(parse_child_metrics(r#"{"rules_loaded": 5}"#).is_err());
    let missing_replay = r#"{"rules_loaded":5,"tally_evaluated":1,"canonical_dedup_findings":2,"tally_refused_files":0,"sha256_dedup":"abc","peak_rss_mb":42.5,"wall_ms":12.0,"proc_wall_s":0.02}"#;
    assert!(
        parse_child_metrics(missing_replay).is_err(),
        "missing cache_replayed must fail"
    );
    let valid = r#"{"rules_loaded":5,"tally_evaluated":1,"canonical_dedup_findings":2,"tally_refused_files":0,"sha256_dedup":"abc","cache_replayed":0,"peak_rss_mb":42.5,"wall_ms":12.0,"proc_wall_s":0.02}"#;
    let parsed = parse_child_metrics(valid).expect("valid summary json");
    assert_eq!(parsed.rules_loaded, 5);
    assert_eq!(parsed.tally_evaluated, 1);
    assert_eq!(parsed.canonical_dedup_findings, 2);
    assert_eq!(parsed.tally_refused_files, 0);
    assert_eq!(parsed.cache_replayed, 0);
}

#[test]
fn ts_wide_obj_exercises_functions_and_returns_for_edge_pack() {
    let ts = gen_ts_wide_obj(64);
    assert!(ts.contains("export function fn_0("));
    assert!(ts.contains("return "));
}

#[test]
fn parse_torture_cli_handles_all_flags() {
    let args: Vec<String> = [
        "--enforce",
        "--skip-linearity",
        "--skip-real",
        "--with-edge-gate",
        "--corpora",
        "/tmp/custom-corpora",
        "--scale",
        "0.25",
        "--timeout",
        "15",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let cli = parse_torture_cli(&args).unwrap();
    assert!(cli.enforce);
    assert!(cli.skip_linearity);
    assert!(cli.skip_real);
    assert!(cli.with_edge_gate);
    assert_eq!(cli.corpora, PathBuf::from("/tmp/custom-corpora"));
    assert!((cli.scale - 0.25).abs() < 1e-9);
    assert_eq!(cli.timeout_secs, 15);
}

#[test]
fn generates_mixed_parallel_and_high_hit_warm_cache_corpora() {
    let dir = tempfile::tempdir().unwrap();
    let par_dir = dir.path().join("parallel");
    let par_files = generate_mixed_parallel_python_corpus(&par_dir, 1.0).unwrap();
    assert_eq!(par_files.len(), 64);
    let large_bytes = fs::metadata(par_dir.join("large_0.py")).unwrap().len();
    let small_bytes = fs::metadata(par_dir.join("small_00.py")).unwrap().len();
    assert!(
        large_bytes >= 150_000,
        "expected ~200 KB large file, got {large_bytes} bytes"
    );
    assert!(
        small_bytes >= 3_000,
        "expected ~5 KB small file, got {small_bytes} bytes"
    );

    let warm_dir = dir.path().join("warm");
    let (warm_files, expected_hits) = generate_high_hit_python_corpus(&warm_dir, 1.0).unwrap();
    assert_eq!(warm_files.len(), 25);
    assert_eq!(expected_hits, 50_000);
    for f in &warm_files {
        assert!(warm_dir.join(f).is_file());
    }
}

#[test]
fn alloc_thrash_ceiling_rejects_excessive_alloc_ratio_and_allows_normal_runs() {
    let source_bytes = 300 * 1024_u64; // 300 KiB >= 256 KiB threshold
    // Normal 1,500x allocation ratio passes cleanly.
    assert_eq!(
        check_synth_alloc_thrash(
            "synth/py_deep",
            "python",
            source_bytes,
            source_bytes * 1_500
        ),
        None
    );
    // Exact boundary 5,000x passes cleanly.
    assert_eq!(
        check_synth_alloc_thrash(
            "synth/py_deep",
            "python",
            source_bytes,
            source_bytes * 5_000
        ),
        None
    );
    // Caught 29,000x thrash fails closed with ALLOC_THRASH.
    let thrash = check_synth_alloc_thrash(
        "synth/py_deep",
        "python",
        source_bytes,
        source_bytes * 29_000,
    )
    .expect("29,000x ratio must trigger ALLOC_THRASH");
    assert!(thrash.contains("ALLOC_THRASH"), "{thrash}");
    // Files below 256 KiB threshold are exempt from the ratio ceiling.
    assert_eq!(
        check_synth_alloc_thrash("synth/tiny", "python", 4 * 1024, 4 * 1024 * 50_000),
        None
    );
    // Real corpora are exempt from the synthetic alloc_bytes/source_bytes ratio ceiling.
    assert_eq!(
        check_synth_alloc_thrash("real/django", "python", source_bytes, source_bytes * 10_000),
        None
    );
}

#[test]
fn torture_pack_specs_pin_only_deterministic_counts() {
    assert_eq!(crate::torture::TORTURE_PACKS.len(), 4);
    for spec in &crate::torture::TORTURE_PACKS {
        assert!(spec.expected_files > 0, "{}", spec.name);
        assert!(spec.expected_rules > 0, "{}", spec.name);
        assert!(spec.min_rows > 0, "{}", spec.name);
    }
}
