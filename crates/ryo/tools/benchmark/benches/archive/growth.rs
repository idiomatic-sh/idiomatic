//! Build a native Divan reference against the immutable build-139 Git tree.
//! The first argument is a NEW scratch directory; leave the binary, source, and actual lock there.
use std::{
    fs,
    io::{self, Write as _},
    path::Path,
    process::{Command, Stdio},
};

/// Immutable engine that owns the original public operations and timing inputs.
const REVISION: &str = "2a207464cebad3f30235abc5c9276de4bc6a1e9e";

/// Create the read-only historical client under the caller’s fresh scratch directory.
pub(super) fn build(root: &Path, dest: &Path) -> io::Result<()> {
    historical(root, dest, Owner::Tree)
}

/// Build the relation catalog benchmark using the archived form and catalog packages.
pub(super) fn relations(root: &Path, dest: &Path) -> io::Result<()> {
    historical(root, dest, Owner::Relations)
}

/// Build the original RyoQL reader, validator and phase-oracle clients.
pub(super) fn ryoql(root: &Path, dest: &Path) -> io::Result<()> {
    historical(root, dest, Owner::Ryoql)
}

/// Price the original projection and union kernels on the captured Django column tables.
pub(super) fn operators(root: &Path, dest: &Path) -> io::Result<()> {
    historical(root, dest, Owner::Operators)
}

/// The build-139 pricing clients.
#[derive(Clone, Copy)]
enum Owner {
    /// Original tree producer and borrowed readers.
    Tree,
    /// Original typed catalog, codecs and term registry.
    Relations,
    /// The original executor's captured row kernels.
    Operators,
    /// Original query-language parser, expander and checker.
    Ryoql,
}

/// Materialize the requested original implementation and build its checked client.
fn historical(root: &Path, dest: &Path, owner: Owner) -> io::Result<()> {
    writeln!(io::stdout().lock(), "historical_source={REVISION}")?;
    super::process::claim(dest)?;
    let dest = fs::canonicalize(dest)?;
    let historical = dest.join("crates/ryo");
    let mut archive = Command::new("git")
        .current_dir(root)
        .args(["archive", REVISION, "crates/ryo"])
        .stdout(Stdio::piped())
        .spawn()?;
    let stream = archive
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("missing Git archive stream"))?;
    super::process::success(
        Command::new("tar")
            .args(["-x", "-C"])
            .arg(&dest)
            .stdin(stream),
    )?;
    if !archive.wait()?.success() {
        return Err(io::Error::other("immutable Git export failed"));
    }
    let package = match owner {
        Owner::Tree => {
            // Only widen test observation of the genuine crate-private diagnostic iterator. The original
            // row producer also interns words and emits relation rows, which is outside this read workload.
            fs::OpenOptions::new().append(true).open(historical.join("crates/language/src/lib.rs"))?
        .write_all(b"\n/// Count the actual private iterator observed by the external paired tree bench.\npub fn bench_diagnostic_count(table: &domain::node_table::types::NodeTable) -> usize {domain::diagnostics::service::listed(&table.0.diagnostics).count()}\n")?;
            "idiomatic-sh-ryo-tree"
        }
        Owner::Relations => "idiomatic-sh-ryo-relations",
        Owner::Operators => "idiomatic-sh-ryo-operators",
        Owner::Ryoql => "idiomatic-sh-ryo-ryoql",
    };
    let client = dest.join("client");
    fs::create_dir_all(&client)?;
    let source = root
        .join("crates/ryo/crates/domain")
        .join(package)
        .join("benches/archive/sources");
    if let Owner::Ryoql = owner {
        let original = historical.join("crates/query_language/src");
        let _observer = fs::copy(
            source.join("link-observer.rs.in"),
            original.join("original_link_probe.rs"),
        )?;
        fs::OpenOptions::new()
            .append(true)
            .open(original.join("lib.rs"))?
            .write_all(b"\npub mod original_link_probe;\n")?;
        for name in ["admission", "phases"] {
            let _binary = fs::copy(
                source.join(format!("{name}.rs.in")),
                client.join(format!("{name}.rs")),
            )?;
        }
        copy_fixtures(
            &root
                .join("crates/ryo/crates/domain")
                .join(package)
                .join("tests/fixtures/check/django"),
            &client.join("django"),
        )?;
    }
    let replay = toml::Value::String(
        root.join("crates/ryo/tools/benchmark")
            .to_string_lossy()
            .into_owned(),
    )
    .to_string();
    let manifest =
        fs::read_to_string(source.join("Cargo.toml.in"))?.replace("REPLAY_CRATE", &replay);
    fs::write(client.join("Cargo.toml"), manifest)?;
    let _source_bytes = fs::copy(
        source.join("growth_reference.rs.in"),
        client.join("growth_reference.rs"),
    )?;
    if let Owner::Operators = owner {
        prepare_operators(&historical, &source, &client)?;
    } else {
        fs::OpenOptions::new()
            .append(true)
            .open(client.join("growth_reference.rs"))?
            .write_all(&fs::read(source.join("operations.rs.in"))?)?;
    }
    let _lock_bytes = fs::copy(historical.join("Cargo.lock"), client.join("Cargo.lock"))?;
    compile(root, &client, &dest)
}

/// Copy regular case files with their relative paths, including the shipped fragment directory.
fn copy_fixtures(source: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = dest.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_fixtures(&entry.path(), &target)?;
        } else if kind.is_symlink() {
            return Err(io::Error::other(format!(
                "unexpected fixture symlink: {}",
                entry.path().display()
            )));
        } else {
            // copy rejects sources that are not regular files.
            let _bytes = fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Compile the exact row loop in a callable bridge. The original projection is a match arm of
/// `Exec::body` with no callable kernel. Only its already-resolved input and schema are substituted.
fn prepare_operators(historical: &Path, source: &Path, client: &Path) -> io::Result<()> {
    let path = historical.join("crates/executor/src/finish.rs");
    let original = fs::read_to_string(&path)?;
    let begin = "                let mut out = Table::with(osc.names.clone(), osc.tys.clone());";
    let end = "                Ok(out)\n            }\n            \"axis\" =>";
    let (_, arm) = original
        .rsplit_once("            \"project\" => {")
        .ok_or_else(|| io::Error::other("original projection arm missing"))?;
    let (body, _) = arm
        .split_once(end)
        .ok_or_else(|| io::Error::other("original projection return missing"))?;
    let (_, row_loop) = body
        .split_once(begin)
        .ok_or_else(|| io::Error::other("original projection table constructor missing"))?;
    let mut file = fs::OpenOptions::new().append(true).open(path)?;
    writeln!(
        file,
        "\n/// Captured build-139 kernel, with input and output schema resolved before calling.\npub fn captured_distinct_projection(from: &Table, cols: &[usize], names: Names, tys: Tys) -> Table {{\nlet mut out = Table::with(names,tys);{row_loop}\nout\n}}"
    )?;
    for helper in ["ordered-study", "ordered-frozen"] {
        let _bytes = fs::copy(
            source.join(format!("{helper}.rs.in")),
            client.join(format!("{helper}.rs")),
        )?;
    }
    let fixtures = source.join("../../../tests/fixtures/run/django");
    for name in ["input.capture", "expected.capture"] {
        let _bytes = fs::copy(fixtures.join(name), client.join(name))?;
    }
    Ok(())
}

/// Cargo may omit unrelated engine packages and add the external timing client. Every package
/// selected under a name from build 139 must keep an original version, source and checksum.
fn verify_lock(original: &Path, resolved: &Path) -> io::Result<()> {
    #[derive(serde::Deserialize)]
    struct Lock {
        package: Vec<Dependency>,
    }
    #[derive(serde::Deserialize, PartialEq, Eq)]
    struct Dependency {
        name: String,
        version: String,
        source: Option<String>,
        checksum: Option<String>,
    }
    let read = |path| -> io::Result<Lock> {
        toml::from_str(&fs::read_to_string(path)?).map_err(io::Error::other)
    };
    let historical = read(original)?;
    for selected in read(resolved)?.package {
        if historical
            .package
            .iter()
            .any(|entry| entry.name == selected.name)
            && !historical.package.contains(&selected)
        {
            return Err(io::Error::other(format!(
                "historical lock identity changed for {} {}",
                selected.name, selected.version
            )));
        }
    }
    Ok(())
}

/// Build and locate the one native Cargo artifact belonging to the archived client.
fn compile(root: &Path, client: &Path, dest: &Path) -> io::Result<()> {
    let target = dest.join("target");
    // Preserve exact legacy dependencies present in the historical lock; Cargo adds the reporter.
    super::process::success(
        Command::new("cargo")
            .current_dir(root)
            .args([
                "+1.100.0",
                "metadata",
                "--offline",
                "--format-version",
                "1",
                "--manifest-path",
            ])
            .arg(client.join("Cargo.toml"))
            .stdout(Stdio::null()),
    )?;
    verify_lock(
        &dest.join("crates/ryo/Cargo.lock"),
        &client.join("Cargo.lock"),
    )?;
    let output = Command::new("cargo")
        .current_dir(root)
        .args([
            "+1.100.0",
            "bench",
            "--no-run",
            "--locked",
            "--offline",
            "--bench",
            "performance",
            "--message-format=json-render-diagnostics",
            "-j6",
        ])
        .arg("--manifest-path")
        .arg(client.join("Cargo.toml"))
        .env("CARGO_TARGET_DIR", &target)
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("historical benchmark build failed"));
    }
    let mut binary = None;
    for line in output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
    {
        let record: serde_json::Value = serde_json::from_slice(line)?;
        if record.get("reason").and_then(serde_json::Value::as_str) == Some("compiler-artifact")
            && record
                .pointer("/target/name")
                .and_then(serde_json::Value::as_str)
                == Some("performance")
        {
            let path = record
                .get("executable")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| io::Error::other("missing benchmark executable path"))?;
            if binary.replace(path.to_owned()).is_some() {
                return Err(io::Error::other("multiple reference executables"));
            }
        }
    }
    let _binary_bytes = fs::copy(
        binary.ok_or_else(|| io::Error::other("missing built benchmark"))?,
        dest.join("performance"),
    )?;
    writeln!(
        io::stdout().lock(),
        "{}",
        dest.join("performance").display()
    )?;
    Ok(())
}
