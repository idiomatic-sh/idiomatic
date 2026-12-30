//! crates.io: the command line crate built from source by Cargo's install, which is how a user installs
//! it from crates.io, into a scratch root, and run. It runs only when named (tool `smoke`); nothing is
//! published. Its real command: `init`, then `check --format json`, in a scratch repository.
//! It holds the installed command to the languages the crate's default features link.

use snapbox::cmd::Command;
use std::path::{Path, PathBuf};

/// Runs `command`, which must succeed.
fn run(command: Command) {
    drop(command.assert().success());
}

/// Runs `command`, which must succeed and print `expected` on its standard output.
fn prints(command: Command, expected: impl snapbox::IntoData) {
    drop(command.assert().success().stdout_eq(expected));
}

/// The languages the crate's default features link, in the order `--version` lists them. A
/// language is added here, in this one place.
const FEATURES: &[&str] = &[
    "css",
    "go",
    "html",
    "json",
    "markdown",
    "python",
    "rust",
    "toml",
    "typescript",
];

/// Installs the command line crate once per test process as a user does, in the release profile
/// with its default features and no others, sharing the workspace target directory, and returns
/// the installed command.
fn install() -> std::io::Result<PathBuf> {
    static INSTALLED: std::sync::OnceLock<(tempfile::TempDir, PathBuf)> =
        std::sync::OnceLock::new();
    if let Some((_, binary)) = INSTALLED.get() {
        return Ok(binary.clone());
    }
    let lock =
        std::fs::File::create(Path::new(env!("CARGO_TARGET_TMPDIR")).join("smoke-install.lock"))?;
    lock.lock()?;
    if let Some((_, binary)) = INSTALLED.get() {
        return Ok(binary.clone());
    }
    let root = tempfile::tempdir()?;
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../target");
    run(Command::new("cargo")
        .args([
            "install",
            "--locked",
            "--profile",
            "release",
            "--target-dir",
        ])
        .arg(&target)
        .arg("--path")
        .arg(env!("CARGO_MANIFEST_DIR"))
        .arg("--root")
        .arg(root.path()));
    let binary = root
        .path()
        .join("bin")
        .join(format!("tm{}", std::env::consts::EXE_SUFFIX));
    Ok(INSTALLED.get_or_init(|| (root, binary)).1.clone())
}

/// The crate installs from source, the command reports the crate's version, and one real command
/// succeeds in a scratch repository: `init` writes a workspace, and `check` finds nothing in it.
#[test]
fn installs_and_runs() {
    let installed = install().unwrap();
    prints(
        Command::new(&installed).arg("--version"),
        format!("tm {} ([..])\n", env!("CARGO_PKG_VERSION")),
    );
    probe(&installed).unwrap();
}

/// The real command, in a scratch repository: `init`, then `check --format json`, which prints no
/// finding and ends with 0.
fn probe(installed: &Path) -> std::io::Result<()> {
    let project = tempfile::tempdir()?;
    run(Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(project.path()));
    run(Command::new(installed)
        .arg("init")
        .current_dir(project.path()));
    prints(
        Command::new(installed)
            .args(["check", "--format", "json"])
            .current_dir(project.path()),
        "{\"workspace\":\"local\",\"findings\":[],\"suppressed\":[]}\n",
    );
    Ok(())
}

/// The dry-run publish: Cargo packages and verifies the crate as it would upload it, and uploads
/// nothing. While the crate's manifest says `publish = false`, Cargo must refuse the dry run for
/// that reason, and this test says so. Once the manifest allows publishing, the dry run must pass.
/// Native Cargo patches resolve this checkout's unpublished dependency versions locally; nothing is
/// uploaded or fetched from a private registry, and the normalized package is still built by
/// Cargo's verifier.
#[test]
fn publishes_dry_run() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .unwrap()
        .parse::<toml::Table>()
        .unwrap();
    let refused = manifest["package"].get("publish") == Some(&toml::Value::Boolean(false));
    let temporary = tempfile::tempdir().unwrap();
    let mut publish = Command::new("cargo")
        .args(["publish", "--dry-run", "--locked", "--allow-dirty"])
        .current_dir(env!("CARGO_MANIFEST_DIR"));
    if !refused {
        let metadata = Command::new("cargo")
            .args([
                "metadata",
                "--format-version",
                "1",
                "--locked",
                // Online: the packages of the ryo crates this one depends on include ones for other platforms, which a
                // machine that built only for itself has not downloaded.
                "--all-features",
            ])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .assert()
            .success();
        let metadata: serde_json::Value =
            serde_json::from_slice(&metadata.get_output().stdout).unwrap();
        let mut dependencies = toml::Table::new();
        for package in metadata["packages"].as_array().unwrap() {
            let name = package["name"].as_str().unwrap();
            if package["source"].is_null() && name != env!("CARGO_PKG_NAME") {
                let manifest = Path::new(package["manifest_path"].as_str().unwrap());
                drop(dependencies.insert(
                    name.to_owned(),
                    toml::Value::Table(toml::Table::from_iter([(
                        "path".to_owned(),
                        toml::Value::String(
                            manifest.parent().unwrap().to_string_lossy().into_owned(),
                        ),
                    )])),
                ));
            }
        }
        let patches = toml::toml! { patch = { crates-io = dependencies } };
        let config = temporary.path().join("dependencies.toml");
        std::fs::write(&config, patches.to_string()).unwrap();
        publish = publish.arg("--config").arg(config);
    }
    if refused {
        drop(
            publish
                .assert()
                .failure()
                .stderr_eq("...\n[..]`package.publish`[..]\n...\n"),
        );
    } else {
        drop(publish.assert().success());
    }
}

/// The installed command links exactly the languages the crate's default features name: its
/// `--version` lists each, with its version, in parentheses.
#[test]
fn links_its_languages() {
    let installed = install().unwrap();
    let languages = FEATURES
        .iter()
        .map(|language| format!("{language} [..]"))
        .collect::<Vec<_>>()
        .join(", ");
    prints(
        Command::new(&installed).arg("--version"),
        format!("tm {} ({languages})\n", env!("CARGO_PKG_VERSION")),
    );
}
