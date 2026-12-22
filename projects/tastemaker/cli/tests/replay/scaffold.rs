//! `tm scaffold` over real workspaces and samples: nested items, conditional interfaces, composed crates, and sample templates.

use std::path::Path;
use std::process::Command;

use crate::fixes::root;
use crate::languages::{
    TEMPLATE, created, given_content, initialized, over_samples, ran, reported,
};

/// Copies a tree, leaving out every `target` directory, each workspace file pinned to the built `tm`.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "target" {
            continue;
        }
        let (source, target) = (entry.path(), to.join(&name));
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            crate::fixes::link(&source, &target)?;
        } else if kind.is_dir() {
            copy(&source, &target)?;
        } else {
            let _: u64 = std::fs::copy(&source, &target)?;
            if name == crate::fixes::WORKSPACE_FILE {
                crate::pinned::pinned(&target)?;
            }
        }
    }
    Ok(())
}

/// Runs a command in `directory`, failing the test with its output when the command fails.
#[expect(
    clippy::expect_used,
    reason = "test support: a scene that cannot be written or a run that cannot start is a broken test, and the message names which"
)]
fn run(command: &mut Command, directory: &Path) {
    let output = command
        .current_dir(directory)
        .output()
        .expect("the command starts");
    assert!(
        output.status.success(),
        "{command:?} failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Runs `tm check` with `arguments` in `directory` and answers what it printed, failing the test when the check did not
/// run: it ends 0 when it finds nothing and 1 when it finds something.
#[expect(
    clippy::expect_used,
    reason = "test support: a check that cannot start is a broken test, and the message says so"
)]
fn checked(tastemaker: &str, arguments: &[&str], directory: &Path) -> Vec<u8> {
    let output = Command::new(tastemaker)
        .args(arguments)
        .current_dir(directory)
        .output()
        .expect("tm check starts");
    let code = output.status.code();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        code.is_some_and(|code| code <= 1_i32),
        "{arguments:?} failed: {said}"
    );
    output.stdout
}

/// A report the scaffold rows read is `tm check`'s whole report: findings, each with its rule, path and message.
#[test]
fn a_report_without_its_findings_is_no_report() {
    let _empty: serde_json::Error = serde_json::from_slice::<crate::fixes::Report>(b"{}")
        .expect_err("an object without findings is no report");
    let bare = br#"{"findings": [{"rule": "x#count", "path": "languages/zz"}]}"#;
    let _bare: serde_json::Error = serde_json::from_slice::<crate::fixes::Report>(bare)
        .expect_err("a finding without its message is no report");
}

/// A capture supplied for a collection also names the nested item the collection requires.
#[test]
fn a_captured_nested_item_is_written_and_held() {
    let scratch = tempfile::tempdir().expect("the scene directory");
    let scene = scratch.path();
    let source = root().join("tastemaker");
    let package = scene.join("tastemaker");
    std::fs::create_dir_all(&package).expect("the package directory");
    let _: u64 = std::fs::copy(source.join("package.toml"), package.join("package.toml"))
        .expect("package.toml copied");
    for definition in [
        "specs/collection/0.1.12",
        "specs/component-factory/0.1.5",
        "specs/item/0.1.10",
        "templates/collections/0.1.0",
        "templates/collection/0.1.1",
        "templates/component-constructor/0.1.3",
        "templates/constants/0.1.0",
        "templates/unit-test/0.1.0",
        "rules/case-expectation/0.1.0",
        "rules/component-factory-shape/0.1.2",
        "rules/component-module/0.1.0",
        "rules/error-name/0.1.0",
        "rules/factory-calls/0.1.0",
        "rules/hollow-artifacts/0.1.0",
        "rules/hollow-types/0.1.0",
        "rules/interface-shape/0.1.0",
        "rules/kind-suffix/0.2.1",
        "rules/no-domain-aliases/0.1.0",
        "rules/no-inherent-impls/0.1.0",
        "rules/no-runtime-fixtures/0.2.0",
        "rules/orphan-rust-files/0.1.0",
        "rules/proof-beside/0.1.0",
        "rules/public-fields/0.3.0",
        "rules/test-group-namespace/0.1.0",
        "rules/test-runners-match-rows/0.1.0",
        "rules/test-shape/0.1.0",
        "rules/unfilled-scaffold/0.1.1",
        "rules/unit-cases/0.2.0",
        "rules/validation-at-edges/0.1.0",
    ] {
        copy(&source.join(definition), &package.join(definition))
            .expect("the collection dependency copied");
    }
    run(Command::new("git").args(["init", "-q"]), scene);
    let directory = scene.join("nested");
    std::fs::create_dir_all(&directory).expect("the nested workspace directory");
    std::fs::write(
        directory.join("tastemaker.toml"),
        r#"workspace = { name = "nested", dependencies = [{ package = "idiomatic.arch", path = "../tastemaker" }] }
closed = false
specs = [{ alias = "subject", spec = "idiomatic.arch/collection", include = ["collections/{collection}"], count = 1, params = { item-trait = [], macros = [] } }]
"#,
    )
    .expect("the collection placement");
    let tastemaker = env!("CARGO_BIN_EXE_tm");
    // Exercise the current collection and item graph throughout the replay.
    run(Command::new(tastemaker).arg("update"), &directory);
    let scaffold = || {
        run(
            Command::new(tastemaker).args([
                "scaffold",
                "subject",
                "--at",
                "collections/shapes",
                "--set",
                "item=circle",
            ]),
            &directory,
        );
    };
    scaffold();
    for path in [
        "collections/shapes/circle.rs",
        "collections/shapes/circle/item.rs",
        "collections/shapes/circle/item_test.rs",
    ] {
        assert!(directory.join(path).is_file(), "missing {path}");
    }
    run(Command::new(tastemaker).arg("validate"), &directory);
    let printed = checked(tastemaker, &["--json", "check", "--fix"], &directory);
    let report: crate::fixes::Report =
        serde_json::from_slice(&printed).expect("a report: findings with a rule, path and message");
    let missing = report
        .findings
        .iter()
        .filter(|finding| finding.rule.ends_with("#count"))
        .map(|finding| format!("{}: {}", finding.rule, finding.message))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "missing required structure: {missing:?}"
    );
    let item = directory.join("collections/shapes/circle/item.rs");
    std::fs::write(&item, "// authored item remains intact\n").expect("author edit");
    scaffold();
    assert_eq!(
        std::fs::read_to_string(item).expect("authored item"),
        "// authored item remains intact\n"
    );
}

/// A condition is read from the prospective body, including during a dry run.
#[test]
fn a_conditional_use_case_interface_is_scaffolded() {
    for implemented in [false, true] {
        let scratch = tempfile::tempdir().expect("scene directory");
        let directory = scratch.path();
        run(Command::new("git").args(["init", "-q"]), directory);
        let implements = if implemented {
            r#"[{ use_case = "greet", crate = "engine", interface = "Greet" }]"#
        } else {
            "[]"
        };
        std::fs::write(directory.join("tastemaker.toml"), format!(r#"workspace = {{ name = "conditional", dependencies = [{{ package = "idiomatic.arch", path = '{}' }}] }}
closed = false
specs = [{{ alias = "subject", spec = "idiomatic.arch/use-case", include = ["src/inbound/use_cases/{{use_case}}"], count = 1, params = {{ implements = {implements} }} }}]
"#, root().join("tastemaker").display())).expect("placement");
        let tastemaker = env!("CARGO_BIN_EXE_tm");
        // A plan is said on stderr, as every `--help` promises; stdout holds nothing.
        let planned = Command::new(tastemaker)
            .args([
                "--json",
                "--dry-run",
                "scaffold",
                "subject",
                "--at",
                "src/inbound/use_cases/greet",
            ])
            .current_dir(directory)
            .output()
            .expect("the command starts");
        assert!(
            planned.status.success(),
            "the dry run ends 0:\n{}\n{}",
            String::from_utf8_lossy(&planned.stdout),
            String::from_utf8_lossy(&planned.stderr),
        );
        assert!(planned.stdout.is_empty(), "a plan is not said on stdout");
        let dry = String::from_utf8_lossy(&planned.stderr).into_owned();
        assert!(!directory.join("src").exists(), "dry run wrote files");
        let dry: serde_json::Value = serde_json::from_str(&dry).expect("dry report");
        assert_eq!(
            dry["written"]
                .as_array()
                .expect("written")
                .iter()
                .any(|path| path
                    .as_str()
                    .is_some_and(|path| path.ends_with("/interface.rs"))),
            !implemented
        );
        let args = ["scaffold", "subject", "--at", "src/inbound/use_cases/greet"];
        run(Command::new(tastemaker).args(args), directory);
        assert_eq!(
            directory
                .join("src/inbound/use_cases/greet/interface.rs")
                .is_file(),
            !implemented
        );
    }
}

/// The crate templates see files placed by another spec over the same directory.
#[test]
fn a_composed_crate_reads_its_placed_context() {
    let scratch = tempfile::tempdir().expect("scene directory");
    let directory = scratch.path();
    run(Command::new("git").args(["init", "-q"]), directory);
    std::fs::write(directory.join("tastemaker.toml"), format!(r#"workspace = {{ name = "composed", dependencies = [{{ package = "idiomatic.arch", path = '{}' }}] }}
closed = false
specs = [
{{ alias = "edge", spec = "idiomatic.arch/cli", include = ["app"], params = {{ probe = "`--help`", languages = "none", product = "demo", library = "demo", markdown = "absent", writes = [] }} }},
{{ alias = "package", spec = "idiomatic.arch/crate", include = ["app"], params = {{ package = "demo", library = "demo", binary = "demo", product = "demo", folder = "demo" }} }}
]
"#, root().join("tastemaker").display())).expect("placement");
    let tastemaker = env!("CARGO_BIN_EXE_tm");
    run(
        Command::new(tastemaker).args([
            "scaffold",
            "edge",
            "--at",
            "app",
            "--set",
            "resource=greeting",
            "--set",
            "command=show",
        ]),
        directory,
    );
    run(
        Command::new(tastemaker).args(["scaffold", "package", "--at", "app"]),
        directory,
    );
    let manifest = std::fs::read_to_string(directory.join("app/Cargo.toml")).expect("manifest");
    assert!(manifest.contains("clap.workspace = true"), "{manifest}");
    let library = std::fs::read_to_string(directory.join("app/src/lib.rs")).expect("library");
    assert!(library.contains("pub mod resources;"), "{library}");
    assert!(directory.join("app/src/cases.rs").is_file());
}

/// `tm scaffold`, over each sample under `projects/tastemaker/examples/`: a template placed at a source file is written, and the project reads it
/// without a finding, whatever its language.
#[test]
fn scaffold_writes_a_file_the_project_reads_without_a_finding() {
    over_samples("scaffold", |sample| {
        let scratch = initialized(sample)?;
        let project = scratch.path();
        let file = format!("src/{TEMPLATE}.{}", sample.extension);
        created(&format!("template/{TEMPLATE}"), sample, project)?;
        given_content(project, sample)?;
        ran(&["add", TEMPLATE, "--at", &file], project)?;
        ran(&["validate"], project)?;
        ran(&["scaffold", TEMPLATE], project)?;
        if !project.join(&file).is_file() {
            return Err(format!("tm scaffold wrote no {file}"));
        }
        let found = reported(project)?;
        if found.is_empty() {
            Ok(())
        } else {
            Err(format!("the scaffolded project reports {found:?}"))
        }
    });
}
