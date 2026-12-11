//! `--diff <ref>` lock-judgement and working-tree lockfile change detection over the built binary.
#![cfg(unix)]

use super::ratchet::{CLEAN, FOUND, asymptote, git, init_repo, said};

/// A repository with two targeted SARIF tools (`one` on `one/**`, `two` on `two/**`), committed clean on `main`.
fn two_targeted_repo() -> std::io::Result<tempfile::TempDir> {
    let scene = init_repo();
    let repo = scene.path();
    let config = "[[tools]]\nid=\"one\"\ngroups=[\"a\"]\ntarget=\"one/**\"\nrun=[\"cat\",\"one/log.sarif\"]\noutput=\"sarif\"\n[[tools]]\nid=\"two\"\ngroups=[\"a\"]\ntarget=\"two/**\"\nrun=[\"cat\",\"two/log.sarif\"]\noutput=\"sarif\"\n";
    for dir in ["one", "two"] {
        std::fs::create_dir_all(repo.join(dir))?;
        std::fs::write(repo.join(dir).join("log.sarif"), CLEAN)?;
    }
    std::fs::write(repo.join("asymptote.toml"), config)?;
    std::fs::write(repo.join("a.py"), "import os\n")?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    Ok(scene)
}

/// First operation file in `dir` whose text contains `needle`.
fn find_operation(
    dir: &std::path::Path,
    needle: &str,
) -> std::io::Result<(std::ffi::OsString, Vec<u8>)> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let bytes = std::fs::read(entry.path())?;
        if String::from_utf8_lossy(&bytes).contains(needle) {
            return Ok((entry.file_name(), bytes));
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!("no lock operation matching {needle:?}"),
    ))
}

#[test]
fn diff_ref_respects_working_tree_ratchets_and_triggers_on_lock_only_changes() -> std::io::Result<()>
{
    let scene = two_targeted_repo()?;
    let repo = scene.path();
    git(repo, &["switch", "-qc", "pr"]);
    let commit = |path: &str, msg: &str| {
        git(repo, &["add", path]);
        git(repo, &["commit", "-qm", msg]);
    };
    std::fs::write(repo.join("one/log.sarif"), FOUND)?;
    commit("one/log.sarif", "introduce");
    let unratcheted = asymptote(repo, &["check", "--diff", "main"]);
    assert!(!unratcheted.status.success() && said(&unratcheted).contains("1 introduced"));
    assert!(
        asymptote(repo, &["up", "--reason", "accepted"])
            .status
            .success()
    );
    commit(".asymptote/operations", "ratchet up");
    let up_ok = asymptote(repo, &["check", "--diff", "main", "--json"]);
    let up_text = said(&up_ok);
    assert!(
        up_ok.status.success()
            && up_text.contains("\"id\":\"one\"")
            && !up_text.contains("\"id\":\"two\"")
    );
    std::fs::write(repo.join("one/log.sarif"), CLEAN)?;
    commit("one/log.sarif", "fix");
    let stale = asymptote(repo, &["check", "--diff", "main"]);
    assert!(!stale.status.success() && said(&stale).contains("1 resolved"));
    assert!(asymptote(repo, &["down"]).status.success());
    commit(".asymptote/operations", "ratchet down");
    assert!(
        asymptote(repo, &["check", "--diff", "main"])
            .status
            .success()
    );
    let (op_name, op_bytes) = find_operation(&repo.join(".asymptote/operations"), "accepted")?;
    git(repo, &["switch", "-q", "main"]);
    git(repo, &["switch", "-qc", "lock-only"]);
    std::fs::create_dir_all(repo.join(".asymptote/operations"))?;
    std::fs::write(repo.join(".asymptote/operations").join(op_name), op_bytes)?;
    commit(".asymptote/operations", "lock only");
    let lock_only = asymptote(repo, &["check", "--diff", "main", "--json"]);
    let out = said(&lock_only);
    assert!(
        !lock_only.status.success()
            && out.contains("\"id\":\"one\"")
            && !out.contains("\"id\":\"two\"")
            && out.contains("\"resolved\":1"),
        "{out}"
    );
    Ok(())
}

#[test]
fn diff_ref_detects_untracked_and_uncommitted_deleted_lockfiles() -> std::io::Result<()> {
    let scene = two_targeted_repo()?;
    let repo = scene.path();
    std::fs::write(repo.join("one/log.sarif"), FOUND)?;
    assert!(!asymptote(repo, &["check"]).status.success());
    assert!(
        asymptote(repo, &["up", "--reason", "baseline"])
            .status
            .success()
    );
    let ops = repo.join(".asymptote/operations");
    let (op_name, op_bytes) = find_operation(&ops, "baseline")?;
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "accepted on main"]);
    // Uncommitted deletion of a tracked lockfile with zero committed changes since main.
    std::fs::remove_file(ops.join(&op_name))?;
    let deleted = asymptote(repo, &["check", "--diff", "main", "--json"]);
    let del_out = said(&deleted);
    assert!(
        !deleted.status.success()
            && del_out.contains("\"id\":\"one\"")
            && !del_out.contains("\"id\":\"two\"")
            && del_out.contains("\"new\":1"),
        "{del_out}"
    );
    // Reset main to clean with no lockfile, then drop an untracked lockfile on disk.
    std::fs::write(repo.join("one/log.sarif"), CLEAN)?;
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "clean main"]);
    std::fs::create_dir_all(&ops)?;
    std::fs::write(ops.join(&op_name), op_bytes)?;
    let untracked = asymptote(repo, &["check", "--diff", "main", "--json"]);
    let unt_out = said(&untracked);
    assert!(
        !untracked.status.success()
            && unt_out.contains("\"id\":\"one\"")
            && !unt_out.contains("\"id\":\"two\"")
            && unt_out.contains("\"resolved\":1"),
        "{unt_out}"
    );
    Ok(())
}
