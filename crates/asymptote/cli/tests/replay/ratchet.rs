//! The ratchet of the built binary over a tool that lists no rules (as ruff's SARIF does): an accepted finding that is
//! fixed is resolved and drained, and brought back it is new and fails; a check that did not run a record's tool
//! resolves nothing of it.
#![cfg(unix)]
#![expect(
    clippy::expect_used,
    reason = "test support: a scene that cannot be set up is a broken test, and the message names which"
)]

use std::path::Path;
use std::process::{Command, Output};

/// A SARIF log that reports one `F401` in `a.py`.
const FOUND: &str = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"lint"}},"results":[{"ruleId":"F401","level":"error","message":{"text":"unused"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"a.py"},"region":{"startLine":1}}}]}]}]}"#;

/// A SARIF log that reports nothing.
const CLEAN: &str =
    r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"lint"}},"results":[]}]}"#;

/// Two tools, each in its own group, each printing the log in its own file.
const MANIFEST: &str = "[[tools]]\nid = \"one\"\ngroups = [\"a\"]\nrun = [\"cat\", \"one.sarif\"]\noutput = \"sarif\"\n\n[[tools]]\nid = \"two\"\ngroups = [\"b\"]\nrun = [\"cat\", \"two.sarif\"]\noutput = \"sarif\"\n";

/// Runs git in `path`.
fn git(path: &Path, arguments: &[&str]) {
    let status = Command::new("git")
        .args(arguments)
        .current_dir(path)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .status()
        .expect("git runs");
    assert!(status.success(), "git {arguments:?}");
}

/// Runs asymptote in `path`.
fn asymptote(path: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asymptote"))
        .args(arguments)
        .current_dir(path)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("asymptote runs")
}

/// What `output` printed to stdout and stderr.
fn said(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A repository whose two tools both report the finding, accepted.
fn accepted() -> tempfile::TempDir {
    let product = tempfile::tempdir().expect("a temporary directory");
    let path = product.path();
    git(path, &["init", "-q"]);
    git(path, &["config", "user.email", "t@example.com"]);
    git(path, &["config", "user.name", "t"]);
    std::fs::write(path.join("asymptote.toml"), MANIFEST).expect("the manifest");
    std::fs::write(path.join("a.py"), "import os\n").expect("the source");
    for log in ["one.sarif", "two.sarif"] {
        std::fs::write(path.join(log), FOUND).expect("the log");
    }
    git(path, &["add", "-A"]);
    git(path, &["commit", "-q", "-m", "init"]);
    let first = asymptote(path, &["check"]);
    assert!(
        !first.status.success(),
        "the findings are new: {}",
        said(&first)
    );
    let up = asymptote(path, &["up", "--reason", "backlog"]);
    assert!(up.status.success(), "up accepts: {}", said(&up));
    product
}

#[test]
fn a_fixed_finding_of_a_tool_that_lists_no_rules_is_resolved_and_drained() {
    let product = accepted();
    let path = product.path();
    std::fs::write(path.join("one.sarif"), CLEAN).expect("the log");
    std::fs::write(path.join("two.sarif"), CLEAN).expect("the log");
    let fixed = asymptote(path, &["check"]);
    let text = said(&fixed);
    assert!(text.contains("2 resolved"), "resolved: {text}");
    assert!(!text.contains("unjudged"), "judged: {text}");
    let down = asymptote(path, &["down"]);
    assert!(down.status.success(), "down: {}", said(&down));
    assert!(said(&down).contains("2 drained"), "{}", said(&down));
    // Brought back, the finding is new: the lock no longer holds it.
    std::fs::write(path.join("one.sarif"), FOUND).expect("the log");
    let back = asymptote(path, &["check"]);
    assert!(
        !back.status.success(),
        "a returned finding fails: {}",
        said(&back)
    );
    assert!(said(&back).contains("1 new"), "{}", said(&back));
}

#[test]
fn a_check_that_did_not_run_a_tool_resolves_nothing_of_its_records() {
    let product = accepted();
    let path = product.path();
    std::fs::write(path.join("one.sarif"), CLEAN).expect("the log");
    std::fs::write(path.join("two.sarif"), CLEAN).expect("the log");
    let narrowed = asymptote(path, &["check", "--groups", "a"]);
    let text = said(&narrowed);
    assert!(text.contains("1 resolved"), "only group a resolves: {text}");
    let down = asymptote(path, &["down"]);
    assert!(said(&down).contains("1 drained"), "{}", said(&down));
    // The tool of group b never ran: its record stands in the lock, and the finding is still accepted.
    std::fs::write(path.join("two.sarif"), FOUND).expect("the log");
    let later = asymptote(path, &["check", "--groups", "b"]);
    assert!(
        later.status.success(),
        "group b's record stands: {}",
        said(&later)
    );
}

#[test]
fn overlapping_groups_select_each_tool_once_for_cli_and_hook() {
    let manifest = r#"
[hooks]
pre-commit = ["local", "test"]

[[tools]]
id = "unit"
groups = ["local", "test"]
run = ["sh", "-c", "echo unit >> launched"]

[[tools]]
id = "slow"
groups = ["slow"]
run = ["sh", "-c", "echo slow >> launched"]
"#;
    for args in [
        ["--groups", "test"],
        ["--groups", "local,test"],
        ["--hook", "pre-commit"],
    ] {
        let product = tempfile::tempdir().expect("create product");
        let path = product.path();
        git(path, &["init", "-q"]);
        std::fs::write(path.join("asymptote.toml"), manifest).expect("write tool memberships");
        git(path, &["add", "asymptote.toml"]);
        let result = asymptote(path, &["check", args[0], args[1]]);
        assert!(result.status.success(), "{args:?}: {}", said(&result));
        assert_eq!(
            std::fs::read_to_string(path.join("launched")).expect("read launches"),
            "unit\n"
        );
    }
}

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
fn a_staged_check_cannot_drain_an_excluded_tools_earlier_result() {
    let product = accepted();
    let path = product.path();
    let config = MANIFEST
        .replace("id = \"one\"", "id = \"one\"\ntarget = \"one.sarif\"")
        .replace("id = \"two\"", "id = \"two\"\ntarget = \"two.sarif\"");
    std::fs::write(
        path.join("asymptote.toml"),
        format!("[hooks]\npre-commit = ['a','b']\n{config}"),
    )
    .expect("targeted tools");
    for log in ["one.sarif", "two.sarif"] {
        std::fs::write(path.join(log), CLEAN).expect("the log");
    }
    let all = asymptote(path, &["check"]);
    assert!(said(&all).contains("2 resolved"), "{}", said(&all));
    git(path, &["add", "one.sarif"]);
    let scoped = asymptote(path, &["check", "--hook", "pre-commit"]);
    assert!(said(&scoped).contains("1 resolved"), "{}", said(&scoped));
    let down = asymptote(path, &["down"]);
    assert!(said(&down).contains("1 drained"), "{}", said(&down));
    std::fs::write(path.join("two.sarif"), FOUND).expect("restore other finding");
    let other = asymptote(path, &["check", "--groups", "b"]);
    assert!(other.status.success(), "{}", said(&other));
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
    let alternate = Command::new(env!("CARGO_BIN_EXE_asymptote"))
        .args(["check", "--hook", "pre-commit"])
        .current_dir(repo)
        .env("GIT_INDEX_FILE", &index)
        .output()
        .expect("run pre-commit hook");
    assert!(alternate.status.success(), "{}", said(&alternate));
    assert_eq!(
        std::fs::read_to_string(repo.join("calls.log")).expect("read trace"),
        "test\n",
        "the staged alternate index selected the target"
    );
}

#[test]
fn a_staged_fix_runs_only_the_targeted_command_and_preserves_the_other_performance_record() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    let mut config = String::from("[hooks]\npre-commit = ['local']\n");
    for id in ["table", "symbols"] {
        use std::fmt::Write as _;
        writeln!(config,"[[tools]]\nid = '{id}'\ngroups = ['local']\ntarget = '{id}.bmf'\noutput = 'bmf'\nrun = ['cat','{id}.bmf']\nfix = ['sh','-c','echo {id} >> fixed']").expect("tool");
        std::fs::write(
            repo.join(format!("{id}.bmf")),
            r#"{"bench":{"time":{"value":10},"space":{"value":10}}}"#,
        )
        .expect("initial measures");
    }
    std::fs::write(repo.join("asymptote.toml"), config).expect("manifest");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "base"]);
    let first = asymptote(repo, &["check"]);
    assert!(said(&first).contains("4 unseeded"), "{}", said(&first));
    for id in ["table", "symbols"] {
        let seed = asymptote(repo, &["up", "--reason", "initial", "--tool", id]);
        assert!(seed.status.success(), "{}", said(&seed));
        std::fs::write(
            repo.join(format!("{id}.bmf")),
            r#"{"bench":{"time":{"value":10}}}"#,
        )
        .expect("remove one measure");
    }
    git(repo, &["add", "table.bmf"]);
    let fixed = asymptote(repo, &["check", "--fix", "--hook", "pre-commit"]);
    assert!(said(&fixed).contains("1 resolved"), "{}", said(&fixed));
    assert_eq!(
        std::fs::read_to_string(repo.join("fixed")).expect("fixes"),
        "table\n",
        "only table was fixed"
    );
    let down = asymptote(repo, &["down"]);
    assert!(down.status.success(), "{}", said(&down));
    let remaining = asymptote(repo, &["check"]);
    assert!(
        said(&remaining).contains("1 resolved"),
        "{}",
        said(&remaining)
    );
    assert!(
        said(&remaining).contains("no longer reported by symbols"),
        "{}",
        said(&remaining)
    );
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
