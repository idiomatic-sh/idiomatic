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
pub(super) fn git(path: &Path, arguments: &[&str]) {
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
pub(super) fn asymptote(path: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asymptote"))
        .args(arguments)
        .current_dir(path)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("asymptote runs")
}

/// What `output` printed to stdout and stderr.
pub(super) fn said(output: &Output) -> String {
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
pre-push = ["local", "test"]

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
        ["--hook", "pre-push"],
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

#[test]
fn an_editor_check_cannot_drain_an_excluded_tools_earlier_result() {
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
    let scoped = asymptote(path, &["check", "one.sarif"]);
    assert!(said(&scoped).contains("1 resolved"), "{}", said(&scoped));
    let down = asymptote(path, &["down"]);
    assert!(said(&down).contains("1 drained"), "{}", said(&down));
    std::fs::write(path.join("two.sarif"), FOUND).expect("restore other finding");
    let other = asymptote(path, &["check", "--groups", "b"]);
    assert!(other.status.success(), "{}", said(&other));
}

#[test]
fn an_editor_fix_runs_only_the_targeted_command_and_preserves_the_other_performance_record() {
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
    }
    for id in ["table", "symbols"] {
        std::fs::write(
            repo.join(format!("{id}.bmf")),
            r#"{"bench":{"time":{"value":10}}}"#,
        )
        .expect("remove one measure");
    }
    git(repo, &["add", "table.bmf"]);
    let staged_fix = asymptote(repo, &["check", "--fix", "--hook", "pre-commit"]);
    assert!(!staged_fix.status.success());
    assert!(!repo.join("fixed").exists());
    let fixed = asymptote(repo, &["check", "--fix", "table.bmf"]);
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
fn narrowed_performance_comparisons_report_improvements_without_rewriting_the_lock() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "test"]);
    git(repo, &["config", "user.email", "test@example.com"]);
    let manifest = "[[tools]]\nid='bench'\ngroups=['perf']\ntarget='result.bmf'\noutput='bmf'\nrun=['cat','result.bmf']";
    std::fs::write(repo.join("asymptote.toml"), manifest).expect("manifest");
    let data = repo.join("result.bmf");
    std::fs::write(&data, r#"{"bench":{"time":{"value":10}}}"#).expect("baseline");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "baseline"]);
    let initial = asymptote(repo, &["check"]);
    assert!(said(&initial).contains("1 unseeded"), "{}", said(&initial));
    let seed = asymptote(repo, &["up", "--reason", "fixture"]);
    assert!(seed.status.success(), "{}", said(&seed));
    let operations = repo.join(".asymptote/operations");
    let count = || operations.read_dir().expect("lock").count();
    let previous = count();
    std::fs::write(&data, r#"{"bench":{"time":{"value":4,"upper_value":5}}}"#)
        .expect("better measurement");
    for args in [
        &["check", "--diff", "working-tree"][..],
        &["check", "result.bmf"][..],
    ] {
        let narrowed = asymptote(repo, args);
        assert!(
            said(&narrowed).contains("1 improved"),
            "{}",
            said(&narrowed)
        );
        assert_eq!(count(), previous);
    }
    let full = asymptote(repo, &["check"]);
    assert!(full.status.success(), "{}", said(&full));
    assert!(count() > previous);
}

#[test]
fn a_moved_products_comparison_uses_its_historical_lock() {
    let repository = tempfile::tempdir().expect("the repository");
    let repo = repository.path();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.email", "t@example.com"]);
    git(repo, &["config", "user.name", "t"]);
    let product = repo.join("before/nested");
    std::fs::create_dir_all(&product).expect("nested project");
    std::fs::write(product.join("asymptote.toml"), MANIFEST).expect("manifest");
    std::fs::write(product.join("a.py"), "import os\n").expect("source file");
    std::fs::write(product.join("one.sarif"), FOUND).expect("known finding");
    std::fs::write(product.join("two.sarif"), CLEAN).expect("clean tool");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-qm", "project"]);
    assert!(!asymptote(&product, &["check"]).status.success());
    assert!(
        asymptote(&product, &["up", "--reason", "backlog"])
            .status
            .success()
    );
    git(repo, &["add", "before/nested/.asymptote/operations"]);
    git(repo, &["commit", "-qm", "accepted"]);
    git(repo, &["mv", "before", "after"]);
    git(repo, &["commit", "-qm", "relocate"]);
    let moved = repo.join("after/nested");
    let check = || asymptote(&moved, &["check", "--diff", "HEAD~1"]);
    let known = check();
    assert!(known.status.success(), "{}", said(&known));
    assert!(said(&known).contains("0 introduced"));
    std::fs::write(moved.join("two.sarif"), FOUND).expect("new finding");
    let new = check();
    assert!(!new.status.success());
    assert!(said(&new).contains("1 introduced"), "{}", said(&new));
}

#[test]
fn diff_ref_respects_working_tree_ratchets_and_triggers_on_lock_only_changes() {
    let scene = tempfile::tempdir().expect("scene");
    let repo = scene.path();
    let config = "[[tools]]\nid=\"one\"\ngroups=[\"a\"]\ntarget=\"one/**\"\nrun=[\"cat\",\"one/log.sarif\"]\noutput=\"sarif\"\n[[tools]]\nid=\"two\"\ngroups=[\"a\"]\ntarget=\"two/**\"\nrun=[\"cat\",\"two/log.sarif\"]\noutput=\"sarif\"\n";
    for dir in ["one", "two"] {
        std::fs::create_dir_all(repo.join(dir)).expect("dir");
        std::fs::write(repo.join(dir).join("log.sarif"), CLEAN).expect("log");
    }
    std::fs::write(repo.join("asymptote.toml"), config).expect("manifest");
    std::fs::write(repo.join("a.py"), "import os\n").expect("source");
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "t@example.com"],
        &["config", "user.name", "t"],
        &["add", "."],
        &["commit", "-qm", "base"],
        &["switch", "-qc", "pr"],
    ] {
        git(repo, args);
    }
    let commit = |path: &str, msg: &str| {
        git(repo, &["add", path]);
        git(repo, &["commit", "-qm", msg]);
    };
    std::fs::write(repo.join("one/log.sarif"), FOUND).expect("one finding");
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
    std::fs::write(repo.join("one/log.sarif"), CLEAN).expect("fix");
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
    let lock_op = std::fs::read_dir(repo.join(".asymptote/operations"))
        .expect("ops")
        .filter_map(Result::ok)
        .map(|entry| (entry.file_name(), std::fs::read(entry.path()).expect("op")))
        .find(|(_, bytes)| String::from_utf8_lossy(bytes).contains("accepted"))
        .expect("up operation");
    git(repo, &["switch", "-q", "main"]);
    git(repo, &["switch", "-qc", "lock-only"]);
    std::fs::create_dir_all(repo.join(".asymptote/operations")).expect("ops dir");
    std::fs::write(
        repo.join(".asymptote/operations").join(lock_op.0),
        lock_op.1,
    )
    .expect("op");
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
}
