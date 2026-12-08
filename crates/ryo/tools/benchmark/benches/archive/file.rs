//! Price the fixed tree workload with the original and current package, using ordinary Cargo.
//! Invoke from the candidate repository root with the original checkout, CPU and Cargo cache.
use std::{
    env,
    ffi::OsStr,
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

/// The candidate crate that provides the current file tree.
const PACKAGE: &str = "crates/ryo/crates/domain/idiomatic-sh-ryo-tree";

/// Read an exact revision or tracked working-tree change from Git.
fn git(path: &Path, args: &[&str]) -> io::Result<String> {
    let output = Command::new("git").current_dir(path).args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&output.stderr)));
    }
    String::from_utf8(output.stdout)
        .map(|revision| revision.trim().to_owned())
        .map_err(io::Error::other)
}
/// An exclusively created directory containing only temporary native builds.
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}
/// Format the pinned local Cargo dependency of a historical control.
fn dependency(name: &str, path: &Path) -> String {
    let path = toml::Value::String(path.to_string_lossy().into_owned());
    format!("ryo_{name}={{package=\"idiomatic-sh-ryo-{name}\", path={path}}}\n")
}
/// Build the unchanged whole-file timing and heap clients for one source revision.
fn build(current: &Path, fork: &Path, cache: &Path, scratch: &Path, arm: &str) -> io::Result<()> {
    let dir = scratch.join(arm);
    fs::create_dir_all(dir.join("src"))?;
    let _source_bytes = fs::copy(
        current
            .join(PACKAGE)
            .join("benches/archive/sources/compare_python.rs.in"),
        dir.join("src/main.rs"),
    )?;
    let (features, deps) = if arm == "original" {
        let crates = fork.join("crates/ryo/crates");
        (
            "[\"historical\"]",
            [
                dependency("language", &crates.join("language")),
                dependency("relations", &crates.join("relations")),
            ]
            .concat(),
        )
    } else {
        ("[]", dependency("tree", &current.join(PACKAGE)))
    };
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            r#"[package]
name="tree-python-{arm}"
version="0.0.0"
edition="2024"
[workspace]
[features]
default={features}
historical=[]
alloc=["dep:dhat"]
[dependencies]
serde={{version="=1.0.229",features=["derive"]}}
serde_json="=1.0.151"
cpu-time="=1.0.0"
dhat={{version="=0.3.3",optional=true}}
{deps}
"#
        ),
    )?;
    for (program, flags) in [("timing", &[][..]), ("heap", &["--features", "alloc"][..])] {
        super::process::success(
            Command::new("cargo")
                .args(["+1.100.0", "build", "--offline", "--release", "-j6"])
                .args(flags)
                .current_dir(&dir)
                .env("CARGO_TARGET_DIR", cache)
                .env("RUSTFLAGS", "--cap-lints warn"),
        )?;
        let _binary_bytes = fs::copy(
            cache.join("release").join(format!("tree-python-{arm}")),
            dir.join(program),
        )?;
    }
    Ok(())
}
/// Measure the authenticated capture on the faster Python fork and candidate.
pub(super) fn compare(current: &Path, fork: &Path, cpu: &OsStr, cache: &Path) -> io::Result<()> {
    let head = git(current, &["rev-parse", "HEAD"])?;
    let dirty = git(
        current,
        &[
            "status",
            "--porcelain",
            "--",
            PACKAGE,
            "crates/ryo/tmp/Cargo.lock",
        ],
    )?;
    writeln!(
        io::stdout().lock(),
        "candidate={head} dirty_paths={}",
        dirty.lines().count()
    )?;
    if !dirty.is_empty() {
        writeln!(io::stdout().lock(), "{dirty}")?;
    }
    let fork = fs::canonicalize(fork)?;
    fs::create_dir_all(cache)?;
    let cache = fs::canonicalize(cache)?;
    if git(&fork, &["rev-parse", "HEAD"])? != git(current, &["rev-parse", "5e10c3cbd"])?
        || !git(&fork, &["status", "--porcelain", "--untracked-files=no"])?.is_empty()
    {
        return Err(io::Error::other(
            "expected an unmodified 5e10c3cbd checkout",
        ));
    }
    let scratch = Scratch(super::process::temporary(&env::temp_dir())?);
    for arm in ["original", "current"] {
        build(current, &fork, &cache, &scratch.0, arm)?;
    }
    let fixture = current
        .join(PACKAGE)
        .join("tests/fixtures/tree_write/django-file/tree.bin");
    for (mode, arms) in [
        (
            "timing",
            &["original", "current", "current", "original"][..],
        ),
        ("heap", &["original", "current"][..]),
    ] {
        for arm in arms {
            writeln!(io::stdout().lock(), "{} {arm}", mode.to_uppercase())?;
            super::process::success(
                Command::new("taskset")
                    .arg("-c")
                    .arg(cpu)
                    .arg(scratch.0.join(arm).join(mode))
                    .arg(&fixture),
            )?;
        }
    }
    Ok(())
}
