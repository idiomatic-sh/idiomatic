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
    crate::locks::copy_locks(&root(), &root(), scene).expect("the workspace locks copied");
    let roles = "projects/tastemaker/cli/tests/fixtures/replay/roles";
    copy(&root().join(roles), &scene.join(roles)).expect("the role package copied");
    copy(&root().join("tastemaker"), &scene.join("tastemaker"))
        .expect("the package tastemaker/ copied");
    run(Command::new("git").args(["init", "-q"]), scene);
    let directory = scene.join("nested");
    std::fs::create_dir_all(&directory).expect("the nested workspace directory");
    std::fs::write(
        directory.join("tastemaker.toml"),
        r#"workspace = { name = "nested", dependencies = [{ package = "idiomatic.arch", path = "../tastemaker" }] }
closed = false
specs = [{ alias = "subject", spec = "idiomatic.arch/collection", include = ["collections/{collection}"], count = 1, params = { item-trait = [] } }]
"#,
    )
    .expect("the collection placement");
    let tastemaker = env!("CARGO_BIN_EXE_tm");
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
    run(Command::new(tastemaker).arg("update"), &directory);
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
        assert!(planned.status.success(), "the dry run ends 0");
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
        for file in ["interface.rs", "types.rs", "errors.rs"] {
            assert_eq!(
                directory
                    .join("src/inbound/use_cases/greet")
                    .join(file)
                    .is_file(),
                !implemented,
                "{file} must be present only on the contract owner"
            );
        }
    }
}

/// Both flat domain layouts link only the modules placed for each concept.
#[test]
fn flat_domains_declare_their_own_placed_modules() {
    let repository = root();
    for spec in ["domain-crate", "domain-adapter-crate"] {
        let scratch = tempfile::tempdir().expect("flat domain workspace");
        let directory = scratch.path();
        run(Command::new("git").args(["init", "-q"]), directory);
        let manifest = format!(
            r#"workspace = {{ name = "sample", dependencies = [
  {{ package = "idiomatic.arch", path = '{}' }},
  {{ package = "idiomatic.ryo", path = '{}' }},
] }}
closed = false
specs = [{{ spec = "idiomatic.ryo/{spec}", include = ["model"], params = {{ adapter-packages = [] }} }}]
"#,
            repository.join("tastemaker").display(),
            repository.join("projects/ryo/tastemaker").display()
        );
        std::fs::write(directory.join("tastemaker.toml"), manifest).expect("domain placement");
        let source = directory.join("model/src");
        let support = directory.join("model/tests/support/decoy");
        std::fs::create_dir_all(&support).expect("benchmark support");
        std::fs::write(support.join("builder.rs"), "").expect("benchmark builder");
        std::fs::create_dir_all(source.join("decoy")).expect("unlinked source directory");
        std::fs::write(source.join("decoy/types.rs"), "").expect("unlinked source file");
        let scaffold = |entry: &str, capture: &str| {
            run(
                Command::new(env!("CARGO_BIN_EXE_tm"))
                    .args(["scaffold", entry, "--at", "model", "--set", capture]),
                directory,
            );
        };
        let regenerate_root = || {
            let library = source.join("lib.rs");
            if library.exists() {
                std::fs::remove_file(&library).expect("remove generated root");
            }
            run(
                Command::new(env!("CARGO_BIN_EXE_tm")).args([
                    "scaffold",
                    "idiomatic.arch/rust-crate",
                    "--at",
                    "model",
                ]),
                directory,
            );
            std::fs::read_to_string(library).expect("regenerated root")
        };
        let bare = regenerate_root();
        assert!(!bare.contains("mod decoy;"), "{spec} {bare}");
        std::fs::remove_file(source.join("lib.rs")).expect("remove empty root");
        scaffold(spec, "concept=prism");
        assert!(!source.join("decoy.rs").exists());
        assert!(!directory.join("model/tests/suites").exists());
        assert!(!directory.join("model/tests/support/decoy.rs").exists());
        assert!(!directory.join("model/benches").exists());
        let library = std::fs::read_to_string(source.join("lib.rs")).expect("crate root");
        assert!(
            library.lines().any(|line| line == "pub mod prism;"),
            "{spec} {library}"
        );
        assert!(!library.contains("mod decoy;"), "{spec} {library}");
        let module = std::fs::read_to_string(source.join("prism.rs")).expect("concept module");
        for (role, visibility) in [("interface", "pub"), ("service", "pub(crate)")] {
            assert!(source.join(format!("prism/{role}.rs")).is_file());
            assert!(
                module
                    .lines()
                    .any(|line| line == format!("{visibility} mod {role};")),
                "{spec} {module}"
            );
        }
        std::fs::write(source.join("decoy/interface.rs"), "").expect("interface only");
        scaffold("concept-module", "concept=decoy");
        let partial = std::fs::read_to_string(source.join("decoy.rs")).expect("partial module");
        assert!(partial.contains("pub mod interface;"), "{spec} {partial}");
        assert!(!partial.contains("mod errors;"), "{spec} {partial}");
        assert!(!partial.contains("mod service;"), "{spec} {partial}");
        assert!(partial.contains("pub mod types;"), "{spec} {partial}");
        assert_eq!(
            std::fs::read_to_string(source.join("lib.rs")).expect("existing root"),
            library
        );
        scaffold("concept-module", "concept=vacant");
        let empty = std::fs::read_to_string(source.join("vacant.rs")).expect("empty module");
        assert!(!empty.contains("mod "), "{spec} {empty}");
        assert_eq!(
            std::fs::read_to_string(source.join("lib.rs")).expect("existing root"),
            library
        );

        // An instance alone and a bare sibling alone must each stay unlinked.
        std::fs::remove_file(source.join("prism.rs")).expect("remove the sibling");
        let rebuilt = regenerate_root();
        assert!(rebuilt.contains("pub mod decoy;"), "{spec} {rebuilt}");
        for absent in ["prism", "vacant"] {
            assert!(
                !rebuilt.contains(&format!("mod {absent};")),
                "{spec} {rebuilt}"
            );
        }
        for name in ["domain", "outbound", "cases"] {
            std::fs::remove_file(source.join("lib.rs")).expect("remove generated root");
            scaffold(spec, &format!("concept={name}"));
            let root = std::fs::read_to_string(source.join("lib.rs")).expect("new root");
            assert_eq!(
                root.matches(&format!("mod {name};")).count(),
                1,
                "{spec} {root}"
            );
            assert!(source.join(format!("{name}.rs")).is_file());
        }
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
