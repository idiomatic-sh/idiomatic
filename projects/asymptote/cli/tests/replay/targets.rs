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

/// IDs of commands that really executed, including in a disposable staged checkout.
fn reported(output: &std::process::Output) -> Vec<String> {
    assert!(output.status.success(), "{}", said(output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON report");
    json.get("tools")
        .expect("tools")
        .as_array()
        .expect("reported checks")
        .iter()
        .map(|tool| {
            tool.get("id")
                .expect("id")
                .as_str()
                .expect("tool id")
                .to_owned()
        })
        .collect()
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
    let changed = ["check", "--groups", "local,test", "--diff", "base"];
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
        reported(&asymptote(
            &product,
            &["check", "--hook", "pre-commit", "--json"]
        )),
        ["shared", "shared-test"],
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
        invoked(&product, &["check", "--diff", "HEAD", "--groups", "test"]),
        Vec::<String>::new(),
        "an empty commit diff launches no targeted tools"
    );
    assert_eq!(
        invoked(&product, &["check", "--groups", "test"]),
        ["table", "symbols", "shared-test"],
        "plain checks run the whole group"
    );
    assert!(
        !asymptote(&product, &["check", "--diff", "missing-revision"])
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
    git(repo, &["add", "asymptote.toml"]);
    let index = repo.join(".git/alternate-index");
    let staged = Command::new("git")
        .args(["add", "src/input", "asymptote.toml"])
        .current_dir(repo)
        .env("GIT_INDEX_FILE", &index)
        .status()
        .expect("stage only in alternate index");
    assert!(staged.success(), "Git populated the hook index");
    let plain = reported(&asymptote(
        repo,
        &["check", "--hook", "pre-commit", "--json"],
    ));
    assert!(plain.is_empty(), "{plain:?}");
    let caller = scene.path().join("caller");
    std::fs::create_dir_all(&caller).expect("a separate invoking directory");
    let relative = Path::new("../.git/alternate-index");
    for index_name in [index.as_path(), relative] {
        let alternate = Command::new(env!("CARGO_BIN_EXE_asymptote"))
            .arg("--root")
            .arg(repo)
            .args(["check", "--hook", "pre-commit", "--json"])
            .current_dir(&caller)
            .env("GIT_INDEX_FILE", index_name)
            .output()
            .expect("run pre-commit hook");
        assert!(alternate.status.success(), "{}", said(&alternate));
        assert_eq!(
            reported(&alternate),
            ["test"],
            "from {caller:?} using {index_name:?}"
        );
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
    git(repo, &["add", "shared/x.rs", "member/asymptote.toml"]);
    for variable in [
        "GIT_LITERAL_PATHSPECS",
        "GIT_GLOB_PATHSPECS",
        "GIT_NOGLOB_PATHSPECS",
        "GIT_ICASE_PATHSPECS",
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_asymptote"))
            .args(["check", "--hook", "pre-commit", "--json"])
            .current_dir(&member)
            .env(variable, "1")
            .output()
            .expect("run hook under caller defaults");
        assert!(result.status.success(), "{variable}: {}", said(&result));
        assert_eq!(
            reported(&result),
            ["shared"],
            "{variable}: shared path matched"
        );
    }
}

/// A member with independently targeted commands and a committed literal bracket filename.
fn editor_project() -> tempfile::TempDir {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    let member = repo.join("member");
    std::fs::create_dir_all(member.join("src")).expect("source");
    for directory in ["tests", "ignored"] {
        std::fs::create_dir_all(member.join(directory)).expect("directories");
    }
    let manifest = "[[tools]]\nid='source'\ngroups=['edit']\ntarget='src/**'\nrun=['git','--version']\n[[tools]]\nid='tests'\ngroups=['edit']\ntarget='tests/**'\nrun=['git','--version']\n[[tools]]\nid='always'\ngroups=['edit']\nrun=['git','--version']";
    std::fs::write(member.join("asymptote.toml"), manifest).expect("tool manifest");
    std::fs::write(repo.join("asymptote.toml"), "members=['member']").expect("root manifest");
    std::fs::write(repo.join(".gitignore"), ".asymptote/\n*.ignored\n").expect("ignores");
    std::fs::write(member.join("src/data"), "base").expect("write source");
    std::fs::write(member.join("src/kept.ignored"), "base").expect("ignored but tracked at HEAD");
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    git(repo, &["add", "--force", "member/src/kept.ignored"]);
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "initial"]);
    std::fs::write(member.join("tests/test"), "branch edit").expect("earlier developed test");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "second"]);
    std::fs::write(member.join("src/[id].rs"), "route").expect("bracket filename");
    git(repo, &["--literal-pathspecs", "add", "member/src/[id].rs"]);
    git(repo, &["commit", "-qm", "bracket file"]);
    git(repo, &["tag", "last-tests-change", "HEAD~2"]);
    scene
}

#[test]
fn editor_paths_and_working_tree_use_the_actual_product_root_and_net_bytes_on_disk() {
    let scene = editor_project();
    let repo = scene.path();
    let member = repo.join("member");
    let dirty = [
        "check",
        "--groups",
        "edit",
        "--diff",
        "working-tree",
        "--json",
    ];
    assert_eq!(reported(&asymptote(&member, &dirty)), Vec::<String>::new());
    std::fs::write(member.join("src/data"), "staged").expect("stage modified file");
    git(repo, &["add", "member/src/data"]);
    std::fs::write(member.join("src/data"), "base").expect("restore HEAD on disk");
    std::fs::write(member.join("tests/x.ignored"), "ignore").expect("ignored untracked file");
    assert_eq!(reported(&asymptote(&member, &dirty)), Vec::<String>::new());
    git(repo, &["rm", "--cached", "member/src/kept.ignored"]);
    assert_eq!(reported(&asymptote(&member, &dirty)), Vec::<String>::new());
    let path = "src/new [1].rs";
    std::fs::write(member.join(path), "new").expect("untracked");
    std::fs::remove_file(member.join("tests/test")).expect("unstaged deletion");
    assert_eq!(reported(&asymptote(&member, &dirty)), ["source", "tests"]);
    assert_eq!(
        reported(&asymptote(
            &member,
            &[
                "check",
                "--groups",
                "edit",
                path,
                path,
                "src/deleted name",
                "--json"
            ]
        )),
        ["source"]
    );
    assert_eq!(
        reported(&asymptote(
            repo,
            &["--root", "member", "check", "member/tests/test", "--json"]
        )),
        ["tests"]
    );
    assert_eq!(
        reported(&asymptote(&member, &["check", "tests/x.ignored", "--json"])),
        ["tests"]
    );
    assert_eq!(
        reported(&asymptote(
            &member,
            &["check", "src/*.rs", "src/*", "tests/*.missing", "--json"]
        )),
        ["source"]
    );
    assert_eq!(
        reported(&asymptote(&member, &["check", "tests/*.ignored", "--json"])),
        Vec::<String>::new()
    );
    std::fs::remove_file(member.join("src/[id].rs")).expect("delete tracked bracket file");
    assert_eq!(
        reported(&asymptote(&member, &["check", "src/[id].rs", "--json"])),
        ["source"]
    );
    assert_eq!(
        reported(&asymptote(&member, &["check", "src", "--json"])),
        ["source"]
    );
    let outside = tempfile::tempdir().expect("sibling directory");
    let alias = outside.path().join("same-repository");
    std::os::unix::fs::symlink(repo, &alias).expect("symlink to repo");
    let explicit = alias.join("member/src/data");
    assert_eq!(
        reported(&asymptote(
            &member,
            &["check", explicit.to_str().expect("path"), "--json"]
        )),
        ["source"]
    );
    assert_eq!(
        reported(&asymptote(&member, &["check", "README", "--json"])),
        Vec::<String>::new()
    );
    assert_eq!(
        reported(&asymptote(
            &member,
            &["check", "--diff", "last-tests-change", "--json"]
        )),
        ["source", "tests", "always"]
    );
    assert_eq!(
        reported(&asymptote(&member, &["check", "--json"])),
        ["source", "tests", "always"]
    );
    assert!(
        asymptote(&member, &["check", "src/data", "--diff", "working-tree"])
            .status
            .code()
            .is_some_and(|code| code != 0_i32)
    );
}

#[test]
fn directory_selection_survives_deletion_and_includes_the_root() {
    let scene = editor_project();
    let repo = scene.path();
    let member = repo.join("member");
    let route = member.join("src/[route]");
    std::fs::create_dir_all(&route).expect("route");
    std::fs::write(route.join("page.rs"), "page").expect("route source");
    git(
        repo,
        &["--literal-pathspecs", "add", "member/src/[route]/page.rs"],
    );
    git(repo, &["commit", "-qm", "route"]);
    std::fs::remove_dir_all(route).expect("deleted route");
    for input in ["src/[route]", "tests"] {
        let expected = if input == "tests" { "tests" } else { "source" };
        assert_eq!(
            reported(&asymptote(&member, &["check", input, "--json"])),
            [expected]
        );
    }
    assert_eq!(
        reported(&asymptote(
            repo,
            &["--root", "member", "check", ".", "--json"]
        )),
        ["source", "tests"]
    );
}
