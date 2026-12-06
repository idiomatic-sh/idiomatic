//! A staged check executes the indexed tree through both public entry points.

use super::ratchet::{asymptote, git, said};
use std::path::Path;

/// Both staged entry points check the index, preserve the disk and emit a real tool result.
fn assert_result(
    repo: &Path,
    passes: bool,
    original_disk: &[u8],
    index: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    for mode in [
        &["--diff", "staged", "--groups", "commit"][..],
        &["--hook", "pre-commit"][..],
    ] {
        let args: Vec<_> = ["check", "--json"]
            .into_iter()
            .chain(mode.iter().copied())
            .collect();
        let checked = asymptote(repo, &args);
        let json: serde_json::Value = serde_json::from_slice(&checked.stdout)?;
        assert_eq!(
            checked.status.success(),
            passes,
            "staged {mode:?}: {}",
            said(&checked)
        );
        assert!(
            json.to_string().contains("assert-index"),
            "the selected staged check must actually run: {json}"
        );
        assert_eq!(
            std::fs::read(repo.join("member/value"))?,
            original_disk,
            "the working file must stay untouched"
        );
        assert_eq!(
            std::fs::read(repo.join(".git/index"))?,
            index,
            "the real Git index must stay byte-identical"
        );
        assert!(
            !repo.join("member/.asymptote").exists(),
            "a staged report or perf lock must not replace the working-tree baseline"
        );
    }
    Ok(())
}

#[test]
fn staged_flag_and_hook_check_only_the_index_in_both_directions()
-> Result<(), Box<dyn std::error::Error>> {
    let temporary = tempfile::tempdir().expect("repository");
    let repo = temporary.path();
    std::fs::create_dir_all(repo.join("member")).expect("member");
    std::fs::write(
        repo.join("asymptote.toml"),
        "members = [\"member\"]\n[hooks]\npre-commit = [\"commit\"]\n",
    )
    .expect("workspace");
    std::fs::write(
        repo.join("member/asymptote.toml"),
        r#"
[[tools]]
id = "assert-index"
groups = ["commit"]
target = "value"
run = ["git", "diff", "--no-index", "--quiet", "--", "expected", "value"]
"#,
    )
    .expect("member manifest");
    let value = repo.join("member/value");
    std::fs::write(&value, b"base\n").expect("baseline");
    std::fs::write(repo.join("member/expected"), b"pass\n").expect("expected");
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "Test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "baseline"]);
    // A corrupt on-disk manifest would prevent either run if discovery consulted the working tree.
    std::fs::write(repo.join("member/asymptote.toml"), "invalid TOML!").expect("unstaged manifest");
    for (indexed, on_disk, passes) in [
        (&b"pass\n"[..], &b"fail\n"[..], true),
        (&b"fail\n"[..], &b"pass\n"[..], false),
    ] {
        std::fs::write(&value, indexed).expect("to stage");
        git(repo, &["add", "member/value"]);
        std::fs::write(&value, on_disk).expect("later edit");
        let index = std::fs::read(repo.join(".git/index")).expect("index before check");
        assert_result(repo, passes, on_disk, &index)?;
    }
    Ok(())
}
