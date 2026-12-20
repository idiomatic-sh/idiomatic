//! Replay tests for uniform `--tool` and `--plan` across `check`, `up`, and `down`.
#![cfg(unix)]

use super::ratchet::{CLEAN, FOUND, asymptote, git, init_repo, said};

#[test]
fn check_and_down_tool_flags_scope_execution_judgement_and_draining()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::create_dir_all(repo.join("src"))?;
    std::fs::write(repo.join("src/a.rs"), "fn alpha() {}\nfn beta() {}\n")?;
    let alpha_found = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"alpha","rules":[{"id":"r1"}]}},"results":[{"ruleId":"r1","level":"warning","message":{"text":"alpha issue"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.rs"},"region":{"startLine":1}}}]}]}]}"#;
    let beta_found = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"beta","rules":[{"id":"r2"}]}},"results":[{"ruleId":"r2","level":"warning","message":{"text":"beta issue"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.rs"},"region":{"startLine":2}}}]}]}]}"#;
    std::fs::write(repo.join("alpha.sarif"), alpha_found)?;
    std::fs::write(repo.join("beta.sarif"), beta_found)?;
    std::fs::write(repo.join("gamma.sarif"), CLEAN)?;
    std::fs::write(
        repo.join("asymptote.toml"),
        "[[tools]]\nid = \"alpha\"\ngroups = [\"lint\"]\noutput = \"sarif\"\nrun = [\"sh\", \"-c\", \"touch ran-alpha && cat alpha.sarif\"]\n\n[[tools]]\nid = \"beta\"\ngroups = [\"lint\"]\noutput = \"sarif\"\nrun = [\"sh\", \"-c\", \"touch ran-beta && cat beta.sarif\"]\n\n[[tools]]\nid = \"gamma\"\ngroups = [\"perf\"]\noutput = \"sarif\"\nrun = [\"sh\", \"-c\", \"touch ran-gamma && cat gamma.sarif\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);

    // Unknown --tool fails clearly without running any tools.
    let unknown = asymptote(repo, &["check", "--tool", "nonexistent"]);
    assert!(!unknown.status.success(), "unknown tool must fail");
    assert!(
        said(&unknown).contains("nonexistent"),
        "error names unknown tool: {}",
        said(&unknown)
    );
    assert!(!repo.join("ran-alpha").exists(), "alpha not run");
    assert!(!repo.join("ran-beta").exists(), "beta not run");
    assert!(!repo.join("ran-gamma").exists(), "gamma not run");

    // Single --tool runs only that tool.
    let only_alpha = asymptote(repo, &["check", "--tool", "alpha"]);
    assert!(!only_alpha.status.success(), "alpha has 1 new finding");
    assert!(
        said(&only_alpha).contains("alpha/r1") && !said(&only_alpha).contains("beta/r2"),
        "{}",
        said(&only_alpha)
    );
    assert!(repo.join("ran-alpha").exists(), "alpha ran");
    assert!(!repo.join("ran-beta").exists(), "beta still not run");
    assert!(!repo.join("ran-gamma").exists(), "gamma still not run");

    // Empty intersection with --groups runs nothing and passes.
    let empty_intersection = asymptote(repo, &["check", "--groups", "lint", "--tool", "gamma"]);
    assert!(
        empty_intersection.status.success(),
        "empty intersection passes: {}",
        said(&empty_intersection)
    );
    assert!(!repo.join("ran-gamma").exists(), "gamma not run");

    // Repeatable --tool runs all named tools.
    let both = asymptote(repo, &["check", "--tool", "alpha", "--tool", "beta"]);
    assert!(!both.status.success(), "both findings fail");
    assert!(said(&both).contains("2 new, 0 resolved"), "{}", said(&both));
    assert!(repo.join("ran-beta").exists(), "beta ran");
    assert!(!repo.join("ran-gamma").exists(), "gamma still not run");

    // Accept both, fix both, re-check, then drain only `alpha` via `down --tool alpha`.
    let up = asymptote(repo, &["up", "--reason", "seed"]);
    assert!(up.status.success(), "{}", said(&up));
    std::fs::write(repo.join("alpha.sarif"), CLEAN)?;
    std::fs::write(repo.join("beta.sarif"), CLEAN)?;
    let after_fix = asymptote(repo, &["check", "--tool", "alpha", "--tool", "beta"]);
    assert!(
        said(&after_fix).contains("0 new, 2 resolved"),
        "{}",
        said(&after_fix)
    );

    // `check --tool alpha` does not judge `beta`'s resolved record.
    let alpha_only_resolved = asymptote(repo, &["check", "--tool", "alpha"]);
    assert!(
        said(&alpha_only_resolved).contains("0 new, 1 resolved"),
        "{}",
        said(&alpha_only_resolved)
    );

    // Re-check both so both are fresh, then drain only `alpha`.
    let _both_fixed = asymptote(repo, &["check"]);
    let down_alpha = asymptote(repo, &["down", "--tool", "alpha"]);
    assert!(down_alpha.status.success(), "{}", said(&down_alpha));
    assert!(
        said(&down_alpha).contains("1 drained") && said(&down_alpha).contains("alpha/r1"),
        "{}",
        said(&down_alpha)
    );

    // `beta`'s resolved record remains untouched until `down --tool beta` drains it.
    let still_beta = asymptote(repo, &["check"]);
    assert!(
        said(&still_beta).contains("0 new, 1 resolved") && said(&still_beta).contains("beta/r2"),
        "{}",
        said(&still_beta)
    );
    let down_beta = asymptote(repo, &["down", "--tool", "beta"]);
    assert!(down_beta.status.success(), "{}", said(&down_beta));
    let clean = asymptote(repo, &["check"]);
    assert!(clean.status.success(), "{}", said(&clean));
    Ok(())
}

#[test]
fn check_plan_previews_without_executing_tools() -> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::create_dir_all(repo.join("crates/a/src"))?;
    std::fs::create_dir_all(repo.join("e2e"))?;
    std::fs::create_dir_all(repo.join("mem"))?;
    std::fs::write(repo.join("crates/a/src/lib.rs"), "pub fn a() {}\n")?;
    std::fs::write(repo.join("e2e/run.txt"), "ok\n")?;
    std::fs::write(repo.join("mem/run.txt"), "ok\n")?;
    std::fs::write(
        repo.join("asymptote.toml"),
        "[[tools]]\nid = \"cargo-clippy\"\ngroups = [\"lint\"]\nrun = [\"sh\", \"-c\", \"touch tool-executed\"]\n\n[[tools]]\nid = \"test-affected\"\ngroups = [\"lint\"]\ntarget = \"crates/a/**\"\nrun = [\"sh\", \"-c\", \"touch tool-executed\"]\n\n[[tools]]\nid = \"check-e2e-gate\"\ngroups = [\"lint\"]\ntarget = \"e2e/**\"\nrun = [\"sh\", \"-c\", \"touch tool-executed\"]\n\n[[tools]]\nid = \"memory\"\ngroups = [\"perf\"]\ntarget = \"mem/**\"\nrun = [\"sh\", \"-c\", \"touch tool-executed\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    git(repo, &["switch", "-qc", "pr"]);
    std::fs::write(
        repo.join("crates/a/src/lib.rs"),
        "pub fn a() -> u32 { 1 }\n",
    )?;
    git(repo, &["add", "crates/a/src/lib.rs"]);
    git(repo, &["commit", "-qm", "touch crates/a"]);

    let diff_plan = asymptote(
        repo,
        &["check", "--plan", "--groups", "lint", "--diff", "main"],
    );
    assert!(diff_plan.status.success(), "{}", said(&diff_plan));
    let stdout = String::from_utf8_lossy(&diff_plan.stdout);
    assert_eq!(
        stdout,
        "RUN  cargo-clippy (untargeted)\nRUN  test-affected (matched crates/a/src/lib.rs)\nSKIP check-e2e-gate (no files matched targets)\nSKIP memory (outside --groups)\n2 to run, 2 skipped\n",
        "terminal plan lines"
    );

    let json_plan = asymptote(
        repo,
        &[
            "check",
            "--plan",
            "--format",
            "json",
            "--groups",
            "lint",
            "--tool",
            "test-affected",
            "--diff",
            "main",
        ],
    );
    assert!(json_plan.status.success(), "{}", said(&json_plan));
    let parsed: serde_json::Value = serde_json::from_slice(&json_plan.stdout)?;
    let tools = parsed
        .get("tools")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing tools array")?;
    assert_eq!(tools.len(), 4, "four tools in manifest order");
    assert_eq!(
        tools.first().and_then(|item| item.get("id")),
        Some(&serde_json::json!("cargo-clippy")),
        "first tool id"
    );
    assert_eq!(
        tools.first().and_then(|item| item.get("reason")),
        Some(&serde_json::json!("outside --tool")),
        "first tool skip reason"
    );
    assert_eq!(
        tools.get(1).and_then(|item| item.get("matched_path")),
        Some(&serde_json::json!("crates/a/src/lib.rs")),
        "second tool matched path"
    );
    assert_eq!(
        tools.get(3).and_then(|item| item.get("reason")),
        Some(&serde_json::json!("outside --groups / --tool")),
        "fourth tool combined skip reason"
    );
    assert_eq!(
        parsed.get("summary"),
        Some(&serde_json::json!({ "to_run": 1_i32, "skipped": 3_i32 })),
        "json plan summary counts"
    );

    let path_plan = asymptote(repo, &["check", "--plan", "crates/a/src/lib.rs"]);
    assert!(path_plan.status.success(), "{}", said(&path_plan));
    assert!(
        String::from_utf8_lossy(&path_plan.stdout).contains(
            "SKIP cargo-clippy (untargeted)\nRUN  test-affected (matched crates/a/src/lib.rs)\n"
        ),
        "positional path plan: {}",
        said(&path_plan)
    );
    for format in ["markdown", "github", "sarif"] {
        let formatted = asymptote(repo, &["check", "--plan", "--format", format]);
        assert!(formatted.status.success(), "{format}: {}", said(&formatted));
        assert!(
            String::from_utf8_lossy(&formatted.stdout).contains("RUN  cargo-clippy (untargeted)"),
            "{format}: {}",
            said(&formatted)
        );
    }
    assert!(
        !repo.join("tool-executed").exists(),
        "check --plan must never execute any tools"
    );
    Ok(())
}

#[test]
fn up_and_down_plan_preview_without_writing_locks() -> Result<(), Box<dyn std::error::Error>> {
    let lock_count = |root: &std::path::Path| -> usize {
        std::fs::read_dir(root.join(".asymptote/operations")).map_or(0, Iterator::count)
    };
    let ratchet_scene = init_repo();
    let ratchet_root = ratchet_scene.path();
    std::fs::write(ratchet_root.join("a.py"), "import os\n")?;
    std::fs::write(ratchet_root.join("lint.sarif"), FOUND)?;
    std::fs::write(
        ratchet_root.join("asymptote.toml"),
        "[[tools]]\nid = \"lint\"\ngroups = [\"lint\"]\noutput = \"sarif\"\nrun = [\"cat\", \"lint.sarif\"]\n",
    )?;
    git(ratchet_root, &["add", "."]);
    git(ratchet_root, &["commit", "-qm", "init"]);
    let _checked = asymptote(ratchet_root, &["check"]);

    let up_plan_text = asymptote(ratchet_root, &["up", "--plan"]);
    assert!(up_plan_text.status.success(), "{}", said(&up_plan_text));
    assert!(
        String::from_utf8_lossy(&up_plan_text.stdout).contains("would record a.py: lint/F401 (1)"),
        "up --plan prints to stdout: {}",
        said(&up_plan_text)
    );
    let up_plan_json = asymptote(ratchet_root, &["up", "--plan", "--format", "json"]);
    assert!(up_plan_json.status.success(), "{}", said(&up_plan_json));
    let up_json: serde_json::Value = serde_json::from_slice(&up_plan_json.stdout)?;
    assert_eq!(
        up_json.get("written"),
        Some(&serde_json::json!(false)),
        "up --plan does not write"
    );
    assert_eq!(
        up_json
            .get("recorded")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(1),
        "up --plan lists 1 planned record"
    );
    assert_eq!(
        lock_count(ratchet_root),
        0,
        "up --plan writes zero lockfiles"
    );

    let up_real = asymptote(ratchet_root, &["up", "--reason", "baseline"]);
    assert!(up_real.status.success(), "{}", said(&up_real));
    assert_eq!(lock_count(ratchet_root), 1, "real up writes 1 lockfile");
    std::fs::write(ratchet_root.join("lint.sarif"), CLEAN)?;
    let _fixed = asymptote(ratchet_root, &["check"]);

    let down_plan_text = asymptote(ratchet_root, &["down", "--plan"]);
    assert!(down_plan_text.status.success(), "{}", said(&down_plan_text));
    assert!(
        String::from_utf8_lossy(&down_plan_text.stdout).contains("would drain a.py: lint/F401"),
        "down --plan prints to stdout: {}",
        said(&down_plan_text)
    );
    let down_plan_json = asymptote(ratchet_root, &["down", "--plan", "--format", "json"]);
    assert!(down_plan_json.status.success(), "{}", said(&down_plan_json));
    let down_json: serde_json::Value = serde_json::from_slice(&down_plan_json.stdout)?;
    assert_eq!(
        down_json.get("written"),
        Some(&serde_json::json!(false)),
        "down --plan does not write"
    );
    assert_eq!(
        down_json
            .get("drained")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(1),
        "down --plan lists 1 planned drain"
    );
    assert_eq!(
        lock_count(ratchet_root),
        1,
        "down --plan writes zero new lockfiles"
    );

    let down_dry = asymptote(ratchet_root, &["down", "-n"]);
    assert!(down_dry.status.success(), "{}", said(&down_dry));
    assert_eq!(
        lock_count(ratchet_root),
        1,
        "down -n writes zero new lockfiles"
    );
    Ok(())
}

#[test]
fn check_plan_staged_reads_staged_manifest_and_index_without_executing_tools()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::create_dir_all(repo.join("crates/a/src"))?;
    std::fs::write(repo.join("crates/a/src/lib.rs"), "pub fn a() {}\n")?;
    std::fs::write(
        repo.join("asymptote.toml"),
        "[hooks]\npre-commit = [\"lint\"]\n\n[[tools]]\nid = \"affected\"\ngroups = [\"lint\"]\ntarget = \"crates/a/**\"\nrun = [\"sh\", \"-c\", \"touch tool-executed\"]\n",
    )?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);

    // Stage a change under crates/a/**, then corrupt the unstaged working-tree asymptote.toml.
    std::fs::write(
        repo.join("crates/a/src/lib.rs"),
        "pub fn a() -> u32 { 1 }\n",
    )?;
    git(repo, &["add", "crates/a/src/lib.rs"]);
    std::fs::write(repo.join("asymptote.toml"), "not valid toml {{{{")?;

    let staged_plan = asymptote(repo, &["check", "--plan", "--hook", "pre-commit"]);
    assert!(
        staged_plan.status.success(),
        "plan reads staged manifest: {}",
        said(&staged_plan)
    );
    assert_eq!(
        String::from_utf8_lossy(&staged_plan.stdout),
        "RUN  affected (matched crates/a/src/lib.rs)\n1 to run, 0 skipped\n",
        "staged plan matches staged index"
    );
    assert!(
        !repo.join("tool-executed").exists(),
        "check --plan --hook pre-commit must never execute tools"
    );
    Ok(())
}
