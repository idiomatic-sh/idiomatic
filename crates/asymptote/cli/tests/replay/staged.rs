//! A staged check executes the indexed tree through both public entry points.

use std::path::Path;
use std::process::Command;

/// Run one setup command against the test repository on every supported host.
fn git(repo: &Path, args: &[&str]) -> std::io::Result<()> {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()?;
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

/// Invoke the real CLI outside any enclosing test runner's commit hook.
fn cli(repo: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asymptote"));
    let _: &mut Command = command
        .current_dir(repo)
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE");
    command
}

/// Both staged entry points check the index, preserve the disk and emit a real tool result.
fn assert_result(
    repo: &Path,
    passes: bool,
    original_disk: &[u8],
    index: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let config = tempfile::NamedTempFile::new()?;
    std::fs::write(config.path(), "[clone]\n    defaultRemoteName = upstream\n")?;
    for mode in [
        &["--diff", "staged", "--groups", "commit"][..],
        &["--hook", "pre-commit"][..],
    ] {
        let args: Vec<_> = ["check", "--json"]
            .into_iter()
            .chain(mode.iter().copied())
            .collect();
        let checked = cli(repo)
            .env("GIT_CONFIG_GLOBAL", config.path())
            .args(args)
            .output()?;
        let json: serde_json::Value = serde_json::from_slice(&checked.stdout)?;
        assert_eq!(
            checked.status.success(),
            passes,
            "staged {mode:?}: {}",
            String::from_utf8_lossy(&checked.stderr)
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
    git(repo, &["init", "-q"])?;
    git(repo, &["config", "user.name", "Test"])?;
    git(repo, &["config", "user.email", "test@example.com"])?;
    git(repo, &["add", "."])?;
    git(repo, &["commit", "-qm", "baseline"])?;
    // A corrupt on-disk manifest would prevent either run if discovery consulted the working tree.
    std::fs::write(repo.join("member/asymptote.toml"), "invalid TOML!").expect("unstaged manifest");
    for (indexed, on_disk, passes) in [
        (&b"pass\n"[..], &b"fail\n"[..], true),
        (&b"fail\n"[..], &b"pass\n"[..], false),
    ] {
        std::fs::write(&value, indexed).expect("to stage");
        git(repo, &["add", "member/value"])?;
        std::fs::write(&value, on_disk).expect("later edit");
        let index = std::fs::read(repo.join(".git/index")).expect("index before check");
        assert_result(repo, passes, on_disk, &index)?;
    }
    Ok(())
}

#[test]
fn staged_cargo_builds_cannot_replace_a_working_tree_binary()
-> Result<(), Box<dyn std::error::Error>> {
    let scene = tempfile::tempdir()?;
    let repo = scene.path().join("repo");
    let shared = scene.path().join("shared-cargo-target");
    std::fs::create_dir_all(repo.join("src"))?;
    std::fs::create_dir_all(repo.join(".cargo"))?;
    std::fs::write(
        repo.join("Cargo.toml"),
        "[package]\nname='indexed-proof'\nversion='0.0.0'\nedition='2024'\n",
    )?;
    std::fs::write(
        repo.join("src/main.rs"),
        r#"fn main() { assert_eq!(include_str!("../value"), "good"); }"#,
    )?;
    std::fs::write(
        repo.join("asymptote.toml"),
        " [[tools]]\nid='cargo-proof'\ngroups=['local']\ntarget='value'\nrun=['cargo','run','--quiet','--offline']\n",
    )?;
    std::fs::write(
        repo.join(".cargo/config.toml"),
        format!(
            "[build]\ntarget-dir = {}\n",
            serde_json::to_string(&shared)?
        ),
    )?;
    std::fs::write(repo.join("value"), "baseline")?;
    git(&repo, &["init", "-q"])?;
    git(&repo, &["config", "user.name", "Test"])?;
    git(&repo, &["config", "user.email", "test@example.com"])?;
    git(&repo, &["add", "."])?;
    git(&repo, &["commit", "-qm", "baseline"])?;
    for (index, disk, staged_passes) in [("good", "bad", true), ("bad", "good", false)] {
        std::fs::write(repo.join("value"), index)?;
        git(&repo, &["add", "value"])?;
        std::fs::write(repo.join("value"), disk)?;
        for (scope, pass) in [("staged", staged_passes), ("working-tree", !staged_passes)] {
            let result = cli(&repo)
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("CARGO_BUILD_TARGET_DIR")
                .env_remove("CARGO_BUILD_BUILD_DIR")
                .args(["check", "--json", "--diff", scope])
                .output()?;
            assert_eq!(
                result.status.success(),
                pass,
                "{scope} must see its own Cargo artifacts, index={index}, disk={disk}: {}",
                String::from_utf8_lossy(&result.stdout)
            );
            assert!(
                String::from_utf8_lossy(&result.stdout).contains("cargo-proof"),
                "Cargo must run in both modes"
            );
        }
    }
    Ok(())
}

#[test]
fn staged_product_reports_the_original_git_path() -> Result<(), Box<dyn std::error::Error>> {
    use asymptote_core::outbound::repository::factory::StagedConnection;
    use asymptote_values::domain::manifest::types::ProductRoot;

    let scene = tempfile::tempdir()?;
    let repo = scene.path().join("repository with spaces");
    let member = repo.join("member");
    std::fs::create_dir_all(&member)?;
    std::fs::write(member.join("tracked"), "stage")?;
    git(&repo, &["init", "-q"])?;
    git(&repo, &["add", "member"])?;
    let top = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["rev-parse", "--show-toplevel"])
        .output()?;
    assert!(top.status.success());
    let expected = Path::new(std::str::from_utf8(&top.stdout)?.trim_end()).join("member");
    let snapshot = StagedConnection::open(&ProductRoot(member.to_string_lossy().into()), drop)?;
    assert_eq!(
        Path::new(&*snapshot.original(snapshot.start())?.0),
        expected,
        "report paths must use the original Git path including its native Windows prefix"
    );
    Ok(())
}

#[test]
fn a_staged_tool_can_only_configure_its_private_clone() -> Result<(), Box<dyn std::error::Error>> {
    let scene = tempfile::tempdir()?;
    let repo = scene.path();
    git(repo, &["init", "-q"])?;
    git(
        repo,
        &["config", "remote.origin.url", "file:///original-repository"],
    )?;
    std::fs::write(
        repo.join("asymptote.toml"),
        "[[tools]]\nid='configure-clone'\ngroups=['local']\ntarget='asymptote.toml'\nrun=['git','config','--local','stage.proof','executed']\n",
    )?;
    git(repo, &["add", "asymptote.toml"])?;
    let metadata = repo.join(".git");
    let config = std::fs::read(metadata.join("config"))?;
    let index = std::fs::read(metadata.join("index"))?;
    let run = cli(repo)
        .env("GIT_COMMON_DIR", &metadata)
        .args(["check", "--diff", "staged", "--json"])
        .output()?;
    assert_eq!(std::fs::read(metadata.join("config"))?, config);
    assert_eq!(std::fs::read(metadata.join("index"))?, index);
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(String::from_utf8_lossy(&run.stdout).contains("configure-clone"));
    Ok(())
}
