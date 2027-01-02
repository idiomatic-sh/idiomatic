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

/// Writes one SARIF product directory with `manifest`, `a.py`, optional `targeted`, and `out.sarif`.
fn write_product(dir: &Path, manifest: &str, targeted: Option<&str>, sarif: &str) -> ReplayResult {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join("asymptote.toml"), manifest)?;
    std::fs::write(dir.join("a.py"), "import os\n")?;
    if let Some(name) = targeted {
        std::fs::write(dir.join(name), "x = 1\n")?;
    }
    std::fs::write(dir.join("out.sarif"), sarif)?;
    Ok(())
}

/// Builds a 3-level repository (`root` -> `projects/demo` -> `crates/alpha`, `crates/beta` + sibling `projects/other`).
fn three_level_repo() -> ReplayResult<tempfile::TempDir> {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join(".gitignore"), ".asymptote/\nruns.log\n")?;
    let log = repo.join("runs.log").display().to_string();
    write_product(
        repo,
        &format!(
            "members = [\"projects/*\"]\n[hooks]\npre-commit = [\"alpha-only\", \"lint\"]\n\n{}",
            sarif_tool("root-lint", "lint", Some("root.py"), &log)
        ),
        Some("root.py"),
        FOUND,
    )?;
    write_product(
        &repo.join("projects/demo"),
        &format!(
            "members = [\"crates/*\"]\n\n{}",
            sarif_tool("demo-lint", "lint", Some("demo.py"), &log)
        ),
        Some("demo.py"),
        FOUND,
    )?;
    for (rel, id, group) in [
        ("projects/demo/crates/alpha", "alpha-lint", "alpha-only"),
        ("projects/demo/crates/beta", "beta-lint", "lint"),
        ("projects/other", "other-lint", "lint"),
    ] {
        write_product(
            &repo.join(rel),
            &sarif_tool(id, group, Some("src.py"), &log),
            Some("src.py"),
            FOUND,
        )?;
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

/// Asserts that `asymptote` invoked in `cwd` with `args` fails and prints both `member` and `reason`.
fn assert_refused(cwd: &Path, args: &[&str], member: &str, reason: &str) {
    let refused = asymptote(cwd, args);
    assert!(!refused.status.success(), "must fail: {args:?}");
    let text = said(&refused);
    assert!(
        text.contains(member) && text.contains(reason),
        "{args:?}: {text}"
    );
}

#[test]
fn three_level_hierarchy_checks_and_ratchets_at_each_level() -> ReplayResult {
    let scene = three_level_repo()?;
    let repo = scene.path();
    let demo = repo.join("projects/demo");
    let alpha = demo.join("crates/alpha");
    let all = [
        "root-lint",
        "demo-lint",
        "alpha-lint",
        "beta-lint",
        "other-lint",
    ];

    let (at_root, root_ran) = run_logged(repo, repo, &["check"])?;
    assert!(!at_root.status.success(), "{}", said(&at_root));
    assert_eq!(
        root_ran, all,
        "deterministic sorted order with no duplicates"
    );
    let text = said(&at_root);
    for prefix in [
        ".: ",
        "projects/demo: ",
        "projects/demo/crates/alpha: ",
        "projects/demo/crates/beta: ",
        "projects/other: ",
    ] {
        assert!(text.contains(prefix), "missing `{prefix}` in:\n{text}");
    }

    let up_root = asymptote(repo, &["up", "--reason", "seed all"]);
    assert!(up_root.status.success(), "{}", said(&up_root));
    for rel in [
        ".",
        "projects/demo",
        "projects/demo/crates/alpha",
        "projects/demo/crates/beta",
        "projects/other",
    ] {
        let count = std::fs::read_dir(repo.join(rel).join(".asymptote/operations"))?.count();
        assert_eq!(count, 1, "{rel} owns its own lock operation");
    }

    let (clean_root, clean_ran) = run_logged(repo, repo, &["check"])?;
    assert!(clean_root.status.success(), "{}", said(&clean_root));
    assert_eq!(clean_ran, all);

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

    let (via_flag, flag_ran) = run_logged(repo, repo, &["--root", "projects/demo", "check"])?;
    assert!(via_flag.status.success(), "{}", said(&via_flag));
    assert_eq!(flag_ran, ["demo-lint", "alpha-lint", "beta-lint"]);

    let (at_alpha, alpha_ran) = run_logged(repo, &alpha, &["check"])?;
    assert!(at_alpha.status.success(), "{}", said(&at_alpha));
    assert_eq!(alpha_ran, ["alpha-lint"]);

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
    assert!(!asymptote(repo, &["check"]).status.success());
    let seed_up = asymptote(repo, &["up", "--reason", "seed"]);
    assert!(seed_up.status.success(), "{}", said(&seed_up));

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
fn hooks_and_pins_read_from_topmost_and_nested_declarations_fail_loudly() -> ReplayResult {
    let scene = three_level_repo()?;
    let repo = scene.path();
    let demo = repo.join("projects/demo");
    let alpha = demo.join("crates/alpha");

    // Stage an edit in alpha so `--hook pre-commit` from inside alpha selects alpha-lint via root `[hooks]`.
    std::fs::write(alpha.join("src.py"), "x = 2\n")?;
    git(repo, &["add", "projects/demo/crates/alpha/src.py"]);
    let hook_text = said(&asymptote(
        &alpha,
        &["check", "--hook", "pre-commit", "--json"],
    ));
    assert!(
        hook_text.contains("alpha-lint") && !hook_text.contains("root-lint"),
        "hook inside alpha reads topmost [hooks] and checks alpha alone: {hook_text}"
    );

    // Intermediate member declaring `[hooks]` is refused on `up` and `down` as well as `check`.
    let demo_path = demo.join("asymptote.toml");
    let demo_original = std::fs::read_to_string(&demo_path)?;
    std::fs::write(
        &demo_path,
        format!("{demo_original}\n[hooks]\npre-commit = [\"lint\"]\n"),
    )?;
    for args in [
        &["--root", "projects/demo", "up", "--reason", "r"][..],
        &["--root", "projects/demo", "down"][..],
    ] {
        assert_refused(repo, args, "projects/demo", "declares `hooks`");
    }
    std::fs::write(&demo_path, &demo_original)?;

    // Leaf member declaring `[hooks]` fails across check, up, and down from root, demo, and alpha.
    let alpha_path = alpha.join("asymptote.toml");
    let original = std::fs::read_to_string(&alpha_path)?;
    std::fs::write(
        &alpha_path,
        format!("[hooks]\npre-commit = [\"alpha-only\"]\n\n{original}"),
    )?;
    for (cwd, args) in [
        (repo, &["check"][..]),
        (demo.as_path(), &["check"][..]),
        (alpha.as_path(), &["check"][..]),
        (
            repo,
            &["--root", "projects/demo", "up", "--reason", "r"][..],
        ),
        (
            repo,
            &[
                "--root",
                "projects/demo/crates/alpha",
                "up",
                "--reason",
                "r",
            ][..],
        ),
        (repo, &["--root", "projects/demo", "down"][..]),
        (repo, &["--root", "projects/demo/crates/alpha", "down"][..]),
    ] {
        assert_refused(cwd, args, "alpha", "declares `hooks`");
    }

    // Nested `asymptote` version pin also fails loudly across check, up, and down.
    std::fs::write(
        &alpha_path,
        format!(
            "asymptote = \"{}\"\n\n{original}",
            env!("CARGO_PKG_VERSION")
        ),
    )?;
    for args in [
        &["check"][..],
        &["--root", "projects/demo", "check"][..],
        &["--root", "projects/demo/crates/alpha", "check"][..],
        &["--root", "projects/demo", "up", "--reason", "r"][..],
        &["--root", "projects/demo/crates/alpha", "down"][..],
    ] {
        assert_refused(repo, args, "alpha", "declares `asymptote`");
    }
    Ok(())
}

#[test]
fn pure_aggregator_intermediate_runs_only_its_nested_members() -> ReplayResult {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join(".gitignore"), ".asymptote/\nruns.log\n")?;
    let log = repo.join("runs.log").display().to_string();
    std::fs::write(repo.join("asymptote.toml"), "members = [\"projects/*\"]\n")?;
    let group = repo.join("projects/group");
    std::fs::create_dir_all(&group)?;
    std::fs::write(group.join("asymptote.toml"), "members = [\"crates/*\"]\n")?;
    for (name, id) in [("gamma", "gamma-lint"), ("delta", "delta-lint")] {
        write_product(
            &group.join("crates").join(name),
            &sarif_tool(id, "lint", None, &log),
            None,
            FOUND,
        )?;
    }
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "base"]);

    let (checked, ran) = run_logged(repo, repo, &["--root", "projects/group", "check"])?;
    assert!(!checked.status.success(), "{}", said(&checked));
    assert_eq!(ran, ["delta-lint", "gamma-lint"]);
    assert!(
        !group.join(".asymptote").exists(),
        "aggregator has no cache"
    );
    let up = asymptote(
        repo,
        &["--root", "projects/group", "up", "--reason", "seed"],
    );
    assert!(up.status.success(), "{}", said(&up));
    assert!(!group.join(".asymptote").exists(), "aggregator has no lock");

    std::fs::write(group.join("crates/gamma/out.sarif"), CLEAN)?;
    let (after_fix, _) = run_logged(repo, repo, &["--root", "projects/group", "check"])?;
    assert!(!after_fix.status.success(), "{}", said(&after_fix));
    let down = asymptote(repo, &["--root", "projects/group", "down"]);
    assert!(down.status.success(), "{}", said(&down));
    let down_text = said(&down);
    assert!(
        down_text.contains("crates/gamma: 1 drained") && !down_text.contains(".: "),
        "{down_text}"
    );
    Ok(())
}

#[test]
fn duplicate_paths_and_self_cycles_run_each_nested_member_once() -> ReplayResult {
    let scene = init_repo();
    let repo = scene.path();
    std::fs::write(repo.join(".gitignore"), ".asymptote/\nruns.log\n")?;
    let log = repo.join("runs.log").display().to_string();
    write_product(
        repo,
        &format!(
            "members = [\".\", \"projects/*\", \"projects/demo/crates/alpha\"]\n\n{}",
            sarif_tool("root-lint", "lint", None, &log)
        ),
        None,
        CLEAN,
    )?;
    let demo = repo.join("projects/demo");
    write_product(
        &demo,
        &format!(
            "members = [\".\", \"self-link\", \"crates/*\"]\n\n{}",
            sarif_tool("demo-lint", "lint", None, &log)
        ),
        None,
        CLEAN,
    )?;
    write_product(
        &demo.join("crates/alpha"),
        &sarif_tool("alpha-lint", "lint", None, &log),
        None,
        CLEAN,
    )?;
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
    assert_eq!(ran, ["root-lint", "demo-lint", "alpha-lint"]);
    Ok(())
}
