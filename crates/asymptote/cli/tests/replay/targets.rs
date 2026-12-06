//! Changed-path selection as observed through the installed command, a real Git repository and its index.
#![cfg(unix)]
#![expect(
    clippy::expect_used,
    reason = "a broken Git scene should identify the setup operation that failed"
)]

use super::ratchet::{asymptote, git, said};
use std::path::Path;
use std::process::Command;

/// Run the binary and return the literal ids its commands appended, including repeats.
fn invoked(product: &Path, arguments: &[&str]) -> Vec<String> {
    let trace = product.join("calls.log");
    std::fs::write(&trace, "").expect("reset calls");
    let output = asymptote(product, arguments);
    assert!(output.status.success(), "{}", said(&output));
    let calls = std::fs::read_to_string(&trace).expect("read calls");
    std::fs::write(trace, "").expect("reset calls");
    calls.lines().map(str::to_owned).collect()
}

#[test]
fn committed_and_staged_targets_select_once_at_the_product_root() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    let product = repo.join("member");
    for directory in [
        "member/table",
        "member/symbols",
        "member/other",
        "member/shared",
        "member/table-neighbor",
    ] {
        std::fs::create_dir_all(repo.join(directory)).expect("test directories");
    }
    let mut config = String::new();
    for (id, groups, target) in [
        ("table", "[\"local\",\"test\"]", Some("table/**")),
        ("symbols", "[\"test\"]", Some("symbols/**")),
        ("shared", "[\"local\"]", Some("shared/**")),
        ("shared-test", "[\"test\"]", Some("shared/**")),
        ("always", "[\"local\"]", None),
        ("other-group", "[\"extra\"]", Some("table/**")),
    ] {
        use std::fmt::Write as _;
        writeln!(config, "[[tools]]\nid = \"{id}\"\ngroups = {groups}\nrun = ['sh', '-c', 'echo {id} >> calls.log']").expect("format tool");
        if let Some(target) = target {
            writeln!(config, "target = \"{target}\"").expect("format target");
        }
    }
    std::fs::write(product.join("asymptote.toml"), config).expect("member manifest");
    std::fs::write(
        repo.join("asymptote.toml"),
        "members = [\"member\"]\n[hooks]\npre-commit = [\"local\", \"test\"]\n",
    )
    .expect("workspace manifest");
    std::fs::write(repo.join(".gitignore"), ".asymptote/\ncalls.log\n")
        .expect("ignore check artifacts");
    std::fs::write(product.join("table/old"), "original").expect("tracked");
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    git(repo, &["switch", "-qc", "base"]);
    std::fs::write(product.join("shared/base-only"), "upstream").expect("upstream change");
    git(repo, &["add", "member/shared/base-only"]);
    git(repo, &["commit", "-qm", "upstream only"]);
    git(repo, &["switch", "-q", "-"]);
    std::fs::rename(product.join("table/old"), product.join("symbols/new"))
        .expect("cross-target rename");
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", "move"]);
    let changed = ["check", "--groups", "local,test", "--since", "base"];
    // This checkout has never run Asymptote. The removed and added names match different tools.
    for _ in 0_u8..2 {
        assert_eq!(
            invoked(&product, &changed),
            ["table", "symbols", "always"],
            "each affected group runs once on cold and warm checks"
        );
    }
    std::fs::create_dir_all(product.join("shared")).expect("shared directory");
    std::fs::write(product.join("shared/a"), "shared").expect("shared path");
    std::fs::write(product.join("table-neighbor/new"), "neighbor").expect("sibling");
    git(repo, &["add", "member/shared", "member/table-neighbor"]);
    std::fs::write(product.join("table/unstaged"), "local").expect("untracked");
    std::fs::write(product.join("symbols/new"), "local").expect("unstaged");
    assert_eq!(
        invoked(&product, &["check", "--hook", "pre-commit"]),
        ["shared", "shared-test", "always"],
        "the staged shared file selects both owners"
    );
    // The same Git paths are interpreted relative to the member even when the check starts at the workspace.
    let from_root = asymptote(repo, &changed);
    assert!(from_root.status.success(), "{}", said(&from_root));
    assert_eq!(
        std::fs::read_to_string(product.join("calls.log")).expect("trace"),
        "table\nsymbols\nalways\n",
        "a workspace check scopes the member identically"
    );
    std::fs::write(product.join("calls.log"), "").expect("reset trace");
    assert_eq!(
        invoked(&product, &["check", "--since", "HEAD", "--groups", "test"]),
        Vec::<String>::new(),
        "an empty commit diff launches no targeted tools"
    );
    assert_eq!(
        invoked(&product, &["check", "--groups", "test"]),
        ["table", "symbols", "shared-test"],
        "plain checks run the whole group"
    );
    assert!(
        !asymptote(&product, &["check", "--since", "missing-revision"])
            .status
            .success(),
        "an unknown revision must fail"
    );
}

#[test]
fn pre_commit_uses_the_hooks_actual_index_even_before_the_first_commit() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    git(repo, &["init", "-q"]);
    let config = "[hooks]\npre-commit = ['local']\n[[tools]]\nid = 'test'\ngroups = ['local']\ntarget = 'src/**'\nrun = ['sh','-c','echo test >> calls.log']\n";
    std::fs::write(repo.join("asymptote.toml"), config).expect("manifest");
    std::fs::create_dir_all(repo.join("src")).expect("source dir");
    std::fs::write(repo.join("src/input"), "input").expect("source");
    let index = repo.join(".git/alternate-index");
    let staged = Command::new("git")
        .args(["add", "src/input"])
        .current_dir(repo)
        .env("GIT_INDEX_FILE", &index)
        .status()
        .expect("stage only in alternate index");
    assert!(staged.success(), "Git populated the hook index");
    let plain = invoked(repo, &["check", "--hook", "pre-commit"]);
    assert!(plain.is_empty(), "{plain:?}");
    let caller = scene.path().join("caller");
    std::fs::create_dir_all(&caller).expect("a separate invoking directory");
    let relative = Path::new("../.git/alternate-index");
    for index_name in [index.as_path(), relative] {
        let alternate = Command::new(env!("CARGO_BIN_EXE_asymptote"))
            .arg("--root")
            .arg(repo)
            .args(["check", "--hook", "pre-commit"])
            .current_dir(&caller)
            .env("GIT_INDEX_FILE", index_name)
            .output()
            .expect("run pre-commit hook");
        assert!(alternate.status.success(), "{}", said(&alternate));
        let trace = repo.join("calls.log");
        assert_eq!(
            std::fs::read_to_string(&trace).expect("read trace"),
            "test\n",
            "from {caller:?}, index {index_name:?} selected the target"
        );
        std::fs::remove_file(trace).expect("reset trace");
    }
}

#[test]
fn a_member_matches_its_shared_target_independently_of_local_git_settings() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    let member = repo.join("member");
    std::fs::create_dir_all(&member).expect("member");
    std::fs::create_dir_all(repo.join("shared")).expect("shared");
    std::fs::write(repo.join("shared/x.rs"), "shared change").expect("change");
    std::fs::write(member.join("asymptote.toml"), "[hooks]\npre-commit = ['local']\n[[tools]]\nid = 'shared'\ngroups = ['local']\ntarget = '../shared/*.rs'\nrun = ['sh', '-c', 'echo shared >> calls.log']\n").expect("manifest");
    git(repo, &["init", "-q"]);
    git(repo, &["config", "diff.relative", "true"]);
    git(repo, &["add", "shared/x.rs"]);
    for variable in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_asymptote"))
            .args(["check", "--hook", "pre-commit"])
            .current_dir(&member)
            .env(variable, "1")
            .output()
            .expect("run hook under caller defaults");
        assert!(result.status.success(), "{variable}: {}", said(&result));
        let trace = member.join("calls.log");
        assert_eq!(
            std::fs::read_to_string(&trace).expect("read trace"),
            "shared\n",
            "{variable}: shared path matched"
        );
        std::fs::remove_file(trace).expect("reset trace");
    }
}
