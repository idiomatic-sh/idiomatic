//! End-to-end replay tests for recursive/nested workspace `members` across 3-level hierarchies.
#![cfg(unix)]

use std::path::Path;

use super::ratchet::{CLEAN, FOUND, asymptote, git, init_repo, said};

/// Test result type for replay scenarios.
type ReplayResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Writes a SARIF tool manifest that logs each invocation to `log_file` and emits `out.sarif`.
fn sarif_tool(id: &str, group: &str, target: Option<&str>, log_file: &str) -> String {
    let target_line = target.map_or_else(String::new, |glob| format!("target = \"{glob}\"\n"));
    format!(
        "[[tools]]\nid = \"{id}\"\ngroups = [\"{group}\"]\n{target_line}output = \"sarif\"\nrun = [\"sh\", \"-c\", \"echo {id} >> {log_file} && cat out.sarif\"]\n"
    )
}

/// Builds a 3-level repository (`root` -> `projects/demo` -> `crates/alpha`, `crates/beta` + sibling `projects/other`).
fn three_level_repo() -> ReplayResult<tempfile::TempDir> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join(".gitignore"), ".asymptote/\nruns.log\n")?;
    let run_log = repo.join("runs.log").display().to_string();
    let root_manifest = format!(
        "members = [\"projects/*\"]\n[hooks]\npre-commit = [\"alpha-only\", \"lint\"]\n\n{}",
        sarif_tool("root-lint", "lint", Some("root.py"), &run_log)
    );
    std::fs::write(repo.join("asymptote.toml"), root_manifest)?;
    std::fs::write(repo.join("a.py"), "import os\n")?;
    std::fs::write(repo.join("root.py"), "x = 1\n")?;
    std::fs::write(repo.join("out.sarif"), FOUND)?;

    let demo = repo.join("projects/demo");
    std::fs::create_dir_all(&demo)?;
    std::fs::write(
        demo.join("asymptote.toml"),
        format!(
            "members = [\"crates/*\"]\n\n{}",
            sarif_tool("demo-lint", "lint", Some("demo.py"), &run_log)
        ),
    )?;
    std::fs::write(demo.join("a.py"), "import os\n")?;
    std::fs::write(demo.join("demo.py"), "x = 1\n")?;
    std::fs::write(demo.join("out.sarif"), FOUND)?;

    for (rel, id, group) in [
        ("projects/demo/crates/alpha", "alpha-lint", "alpha-only"),
        ("projects/demo/crates/beta", "beta-lint", "lint"),
        ("projects/other", "other-lint", "lint"),
    ] {
        let dir = repo.join(rel);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("asymptote.toml"),
            sarif_tool(id, group, Some("src.py"), &run_log),
        )?;
        std::fs::write(dir.join("a.py"), "import os\n")?;
        std::fs::write(dir.join("src.py"), "x = 1\n")?;
        std::fs::write(dir.join("out.sarif"), FOUND)?;
    }

    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "base"]);
    Ok(scene)
}

/// Resets and reads the shared invocation log after running `asymptote` in `cwd` with `args`.
fn run_logged(
    repo: &Path,
    cwd: &Path,
    args: &[&str],
) -> ReplayResult<(std::process::Output, Vec<String>)> {
    let log = repo.join("runs.log");
    std::fs::write(&log, "")?;
    let output = asymptote(cwd, args);
    let recorded = std::fs::read_to_string(&log)?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok((output, recorded))
}

#[test]
fn three_level_hierarchy_checks_and_ratchets_at_each_level() -> ReplayResult {
    let scene = three_level_repo()?;
    let repo = scene.path();
    let demo = repo.join("projects/demo");
    let alpha = demo.join("crates/alpha");

    // 1. Check at root runs root + projects/demo + alpha + beta + other in sorted order, no duplicates.
    let (at_root, root_ran) = run_logged(repo, repo, &["check"])?;
    assert!(
        !at_root.status.success(),
        "new findings fail: {}",
        said(&at_root)
    );
    assert_eq!(
        root_ran,
        [
            "root-lint",
            "demo-lint",
            "alpha-lint",
            "beta-lint",
            "other-lint"
        ],
        "deterministic sorted order with zero duplicates"
    );
    let text = said(&at_root);
    for prefix in [
        ".: ",
        "projects/demo: ",
        "projects/demo/crates/alpha: ",
        "projects/demo/crates/beta: ",
        "projects/other: ",
    ] {
        assert!(
            text.contains(prefix),
            "missing prefix `{prefix}` in:\n{text}"
        );
    }

    // `up` at root writes each product's own lockfile independently.
    let up_root = asymptote(repo, &["up", "--reason", "seed all"]);
    assert!(up_root.status.success(), "{}", said(&up_root));
    for rel in [
        ".",
        "projects/demo",
        "projects/demo/crates/alpha",
        "projects/demo/crates/beta",
        "projects/other",
    ] {
        let ops = std::fs::read_dir(repo.join(rel).join(".asymptote/operations"))?.count();
        assert_eq!(ops, 1, "{rel} owns its own lock operation");
    }

    // Plain check at root is now clean.
    let (clean_root, clean_ran) = run_logged(repo, repo, &["check"])?;
    assert!(clean_root.status.success(), "{}", said(&clean_root));
    assert_eq!(
        clean_ran,
        [
            "root-lint",
            "demo-lint",
            "alpha-lint",
            "beta-lint",
            "other-lint"
        ]
    );

    // 2. Check at `projects/demo` runs demo + alpha + beta ONLY (never root or sibling projects/other).
    let (at_demo, demo_ran) = run_logged(repo, &demo, &["check"])?;
    assert!(at_demo.status.success(), "{}", said(&at_demo));
    assert_eq!(demo_ran, ["demo-lint", "alpha-lint", "beta-lint"]);
    let demo_out = said(&at_demo);
    assert!(
        demo_out.contains(".: 0 new, 0 resolved")
            && demo_out.contains("crates/alpha: 0 new, 0 resolved")
            && demo_out.contains("crates/beta: 0 new, 0 resolved")
            && !demo_out.contains("other"),
        "{demo_out}"
    );

    // Same via `--root projects/demo` from repo root.
    let (via_flag, flag_ran) = run_logged(repo, repo, &["--root", "projects/demo", "check"])?;
    assert!(via_flag.status.success(), "{}", said(&via_flag));
    assert_eq!(flag_ran, ["demo-lint", "alpha-lint", "beta-lint"]);

    // 3. Check at `projects/demo/crates/alpha` runs ONLY alpha.
    let (at_alpha, alpha_ran) = run_logged(repo, &alpha, &["check"])?;
    assert!(at_alpha.status.success(), "{}", said(&at_alpha));
    assert_eq!(alpha_ran, ["alpha-lint"]);

    // 4. Fix alpha's finding, check + down at `projects/demo` drains alpha's lockfile alone.
    std::fs::write(alpha.join("out.sarif"), CLEAN)?;
    let (fixed_demo, _) = run_logged(repo, &demo, &["check"])?;
    assert!(!fixed_demo.status.success(), "1 resolved in alpha");
    assert!(
        said(&fixed_demo).contains("crates/alpha: 0 new, 1 resolved"),
        "{}",
        said(&fixed_demo)
    );
    let down_demo = asymptote(&demo, &["down"]);
    assert!(down_demo.status.success(), "{}", said(&down_demo));
    assert!(
        said(&down_demo).contains("crates/alpha: 1 drained"),
        "{}",
        said(&down_demo)
    );
    Ok(())
}

#[test]
fn three_level_hierarchy_supports_plan_groups_and_diff() -> ReplayResult {
    let scene = three_level_repo()?;
    let repo = scene.path();
    let seed_check = asymptote(repo, &["check"]);
    assert!(!seed_check.status.success(), "initial findings unaccepted");
    let seed_up = asymptote(repo, &["up", "--reason", "seed"]);
    assert!(seed_up.status.success(), "{}", said(&seed_up));

    // `--plan` with `--groups` resolves across nested members without running any tool.
    let (plan_out, plan_ran) =
        run_logged(repo, repo, &["check", "--plan", "--groups", "alpha-only"])?;
    assert!(plan_out.status.success(), "{}", said(&plan_out));
    assert!(plan_ran.is_empty(), "--plan executes no tools");
    let plan_text = said(&plan_out);
    assert!(
        plan_text.contains("projects/demo/crates/alpha: RUN  alpha-lint")
            && plan_text.contains("projects/demo: SKIP demo-lint (outside --groups)"),
        "{plan_text}"
    );

    // Commit an edit in beta only and verify `--diff main` runs beta alone.
    git(repo, &["switch", "-qc", "feature"]);
    std::fs::write(repo.join("projects/demo/crates/beta/src.py"), "x = 2\n")?;
    git(repo, &["add", "projects/demo/crates/beta/src.py"]);
    git(repo, &["commit", "-qm", "touch beta"]);
    let (diff_out, diff_ran) = run_logged(repo, repo, &["check", "--diff", "main"])?;
    assert!(diff_out.status.success(), "{}", said(&diff_out));
    assert_eq!(diff_ran, ["beta-lint"], "only changed nested crate ran");
    Ok(())
}

#[test]
fn hooks_read_from_topmost_and_nested_hooks_fail_loudly() -> ReplayResult {
    let scene = three_level_repo()?;
    let repo = scene.path();
    let demo = repo.join("projects/demo");
    let alpha = demo.join("crates/alpha");

    // Stage an edit in alpha so `--hook pre-commit` from inside alpha selects alpha-lint via root `[hooks]`.
    std::fs::write(alpha.join("src.py"), "x = 2\n")?;
    git(repo, &["add", "projects/demo/crates/alpha/src.py"]);
    let hook_out = asymptote(&alpha, &["check", "--hook", "pre-commit", "--json"]);
    let hook_text = said(&hook_out);
    assert!(
        hook_text.contains("alpha-lint") && !hook_text.contains("root-lint"),
        "hook inside alpha reads topmost [hooks] and checks alpha alone: {hook_text}"
    );

    // Adding `[hooks]` to a nested member fails loudly whether invoked from root, demo, or alpha.
    let alpha_path = alpha.join("asymptote.toml");
    let original = std::fs::read_to_string(&alpha_path)?;
    std::fs::write(
        &alpha_path,
        format!("[hooks]\npre-commit = [\"alpha-only\"]\n\n{original}"),
    )?;
    for cwd in [repo, demo.as_path(), alpha.as_path()] {
        let refused = asymptote(cwd, &["check"]);
        assert!(!refused.status.success(), "nested [hooks] must fail");
        let text = said(&refused);
        assert!(
            text.contains("projects/demo/crates/alpha") && text.contains("declares `hooks`"),
            "from {}: {text}",
            cwd.display()
        );
    }
    Ok(())
}

#[test]
fn duplicate_paths_and_self_cycles_run_each_nested_member_once() -> ReplayResult {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join(".gitignore"), ".asymptote/\nruns.log\n")?;
    let run_log = repo.join("runs.log").display().to_string();

    // Root lists `.`, `projects/*`, AND directly `projects/demo/crates/alpha`.
    std::fs::write(
        repo.join("asymptote.toml"),
        format!(
            "members = [\".\", \"projects/*\", \"projects/demo/crates/alpha\"]\n\n{}",
            sarif_tool("root-lint", "lint", None, &run_log)
        ),
    )?;
    std::fs::write(repo.join("out.sarif"), CLEAN)?;

    let demo = repo.join("projects/demo");
    let alpha = demo.join("crates/alpha");
    std::fs::create_dir_all(&alpha)?;
    std::fs::write(
        demo.join("asymptote.toml"),
        format!(
            "members = [\".\", \"self-link\", \"crates/*\"]\n\n{}",
            sarif_tool("demo-lint", "lint", None, &run_log)
        ),
    )?;
    std::fs::write(demo.join("out.sarif"), CLEAN)?;

    std::fs::write(
        alpha.join("asymptote.toml"),
        sarif_tool("alpha-lint", "lint", None, &run_log),
    )?;
    std::fs::write(alpha.join("out.sarif"), CLEAN)?;
    std::os::unix::fs::symlink(".", demo.join("self-link"))?;
    std::os::unix::fs::symlink("alpha", demo.join("crates/alpha-link"))?;

    git(
        repo,
        &[
            "add",
            "asymptote.toml",
            "out.sarif",
            "projects/demo/asymptote.toml",
            "projects/demo/out.sarif",
            "projects/demo/crates/alpha",
        ],
    );
    git(repo, &["commit", "-qm", "base"]);

    let (checked, ran) = run_logged(repo, repo, &["check"])?;
    assert!(checked.status.success(), "{}", said(&checked));
    assert_eq!(
        ran,
        ["root-lint", "demo-lint", "alpha-lint"],
        "each member runs exactly once with zero infinite loops"
    );
    Ok(())
}
