//! Cargo/git discovery, binary execution, and CLI orchestration for `ryo-replay`.

use crate::{
    ReplayError,
    verify::{
        ComponentCapture, Contract, DispatchedKey, PackageInventory, contract_for, dispatched_key,
        fill_clock, operator_identities, table_str, table_u64, tool_deps::run_tool_deps,
        validate_workload_files, value_u64, verify_audit_report, verify_complete, verify_report,
        verify_workflow,
    },
};
use sha2::{Digest as _, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fmt::{self, Write as _},
    fs,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Discovered Cargo package metadata needed to locate fixtures and build replay targets.
#[derive(Clone, Debug)]
struct CargoPackage {
    /// Cargo package id string.
    id: String,
    /// Cargo package name.
    name: String,
    /// Crate directory (parent of `Cargo.toml`).
    directory: PathBuf,
    /// Replay target kind (`"bench"` or `"test"`).
    replay_kind: String,
    /// Replay target name (defaults to `"performance"`).
    replay_name: String,
}

/// Raw parsed `case.toml` manifest with its raw-bytes SHA-256 digest.
struct RawManifest {
    /// Path to `case.toml`.
    path: PathBuf,
    /// Lowercase hex SHA-256 of raw manifest bytes.
    digest: String,
    /// Parsed TOML table.
    table: toml::Table,
}

/// Command-line selection for `check` and `audit`.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    /// Optional exact Cargo package name.
    pub package: Option<String>,
    /// Optional exact operation name (requires `package`).
    pub case: Option<String>,
}

/// Read all `tests/fixtures/**/case.toml` manifests under `directory` in sorted order.
fn read_manifests(directory: &Path) -> Result<Vec<RawManifest>, ReplayError> {
    let fixture_dir = directory.join("tests/fixtures");
    if !fixture_dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    collect_case_tomls(&fixture_dir, &mut paths)
        .map_err(|error| ReplayError::new(format!("{}: {error}", fixture_dir.display())))?;
    paths.sort();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let raw = fs::read(&path)
            .map_err(|error| ReplayError::new(format!("{}: {error}", path.display())))?;
        let digest = sha256_hex(&raw);
        let text = String::from_utf8(raw).map_err(|error| {
            ReplayError::new(format!("{}: invalid UTF-8: {error}", path.display()))
        })?;
        let table: toml::Table = toml::from_str(&text)
            .map_err(|error| ReplayError::new(format!("{}: {error}", path.display())))?;
        out.push(RawManifest {
            path,
            digest,
            table,
        });
    }
    Ok(out)
}

/// Recursively gather all `case.toml` files under `dir`.
fn collect_case_tomls(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_case_tomls(&path, out)?;
        } else if path.file_name().is_some_and(|name| name == "case.toml") {
            out.push(path);
        } else {
            // Non-manifest fixture artifact.
        }
    }
    Ok(())
}

/// Extract an optional TOML table, failing loudly if the key is present with a non-table value.
fn optional_table<'a>(
    manifest_path: &Path,
    table: &'a toml::Table,
    key: &str,
) -> Result<Option<&'a toml::Table>, ReplayError> {
    match table.get(key) {
        None => Ok(None),
        Some(val) => val.as_table().map(Some).ok_or_else(|| {
            ReplayError::new(format!(
                "{}: `{key}` must be a TOML table",
                manifest_path.display()
            ))
        }),
    }
}

/// Separate component captures from workflow contracts for one package directory.
///
/// # Errors
///
/// Returns [`ReplayError`] on malformed tables, duplicate captures, inconsistent sources, or invalid contracts.
pub fn inventory(
    directory: &Path,
    selected: Option<&str>,
) -> Result<PackageInventory, ReplayError> {
    let mut result = PackageInventory::default();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut sources: BTreeMap<String, String> = BTreeMap::new();
    let fixture_dir = directory.join("tests/fixtures");

    for manifest in read_manifests(directory)? {
        let components = optional_table(&manifest.path, &manifest.table, "components")?;
        record_workflow_ops(
            &manifest,
            components,
            selected,
            &mut seen,
            &mut result.workflows,
        )?;
        if let Some(comp_table) = components {
            record_component_ops(
                &manifest,
                comp_table,
                &fixture_dir,
                selected,
                &mut sources,
                &mut result.operations,
            )?;
        }
    }
    let mixed: Vec<&str> = sources
        .keys()
        .filter(|op| result.workflows.contains_key(*op))
        .map(String::as_str)
        .collect();
    if !mixed.is_empty() {
        return Err(ReplayError::new(format!(
            "{}: inconsistent component declarations for {mixed:?}",
            directory.display()
        )));
    }
    Ok(result)
}

/// Collect non-component workflow contracts from one manifest.
fn record_workflow_ops(
    manifest: &RawManifest,
    components: Option<&toml::Table>,
    selected: Option<&str>,
    seen: &mut BTreeSet<(String, String)>,
    workflows: &mut BTreeMap<String, BTreeMap<String, Contract>>,
) -> Result<(), ReplayError> {
    let Some(ops) = optional_table(&manifest.path, &manifest.table, "operations")? else {
        return Ok(());
    };
    for operation in ops.keys() {
        if selected.is_some_and(|wanted| wanted != operation) {
            continue;
        }
        if !seen.insert((operation.clone(), manifest.digest.clone())) {
            return Err(ReplayError::new(format!(
                "{}: duplicate capture for {operation}",
                manifest.path.display()
            )));
        }
        if !components.is_some_and(|table| table.contains_key(operation)) {
            let contract = contract_for(&manifest.path, &manifest.table, operation)?;
            drop(
                workflows
                    .entry(operation.clone())
                    .or_default()
                    .insert(manifest.digest.clone(), contract),
            );
        }
    }
    Ok(())
}

/// Collect component captures from one manifest's `[components]` table.
fn record_component_ops(
    manifest: &RawManifest,
    comp_table: &toml::Table,
    fixture_dir: &Path,
    selected: Option<&str>,
    sources: &mut BTreeMap<String, String>,
    operations: &mut BTreeMap<String, BTreeMap<String, ComponentCapture>>,
) -> Result<(), ReplayError> {
    let ops_table =
        optional_table(&manifest.path, &manifest.table, "operations")?.ok_or_else(|| {
            ReplayError::new(format!(
                "{}: missing [operations] table",
                manifest.path.display()
            ))
        })?;
    for (operation, source_val) in comp_table {
        if selected.is_some_and(|wanted| wanted != operation) {
            continue;
        }
        let source = source_val.as_str().ok_or_else(|| {
            ReplayError::new(format!(
                "{}: component source for {operation} must be a string",
                manifest.path.display()
            ))
        })?;
        if let Some(previous) = sources.get(operation) {
            if previous != source {
                return Err(ReplayError::new(format!(
                    "{}: {operation} names both {previous} and {source}",
                    manifest.path.display()
                )));
            }
        } else {
            drop(sources.insert(operation.clone(), source.to_owned()));
        }
        validate_workload_files(&manifest.path, &manifest.table)?;
        let op_points = extract_op_points(&manifest.path, &manifest.table, operation)?;
        let count = ops_table
            .get(operation)
            .ok_or_else(|| {
                ReplayError::new(format!(
                    "{}: missing operation count for {operation}",
                    manifest.path.display()
                ))
            })
            .and_then(|val| value_u64(val, operation, "operations"))?;
        let entry_clock = optional_table(&manifest.path, &manifest.table, "entry_clocks")?
            .and_then(|table| table.get(operation))
            .and_then(toml::Value::as_str)
            .map(ToOwned::to_owned);
        let fill = fill_clock(operation, count, &op_points, entry_clock.as_deref())?;
        let single = fill.or_else(|| entry_clock.clone()).or_else(|| {
            op_points
                .first()
                .filter(|(_, calls)| op_points.len() == 1 && *calls == 1)
                .map(|(point, _)| (*point).to_owned())
        });
        let keyed = op_points
            .iter()
            .any(|(name, _)| name.ends_with(".fill_key"));
        let contract = contract_for(&manifest.path, &manifest.table, operation)?;
        let (workload, stored_workload) = workload_digests(&manifest.path, &manifest.table, count)?;
        let point_calls: Vec<(String, u64)> = op_points
            .iter()
            .filter(|(_, calls)| *calls > 0)
            .map(|(point, calls)| ((*point).to_owned(), *calls))
            .collect();
        let rel = manifest
            .path
            .strip_prefix(fixture_dir)
            .map_err(|error| ReplayError::new(format!("{}: {error}", manifest.path.display())))?
            .to_string_lossy()
            .replace('\\', "/");
        drop(operations.entry(operation.clone()).or_default().insert(
            rel,
            ComponentCapture {
                digest: manifest.digest.clone(),
                workload,
                stored_workload,
                source: source.to_owned(),
                single_point: single,
                keyed,
                point_calls,
                contract,
                entry_clock,
            },
        ));
    }
    Ok(())
}

/// Extract `(point, calls)` declarations matching `operation` from a manifest's `[[points]]`.
fn extract_op_points<'a>(
    manifest_path: &Path,
    table: &'a toml::Table,
    operation: &str,
) -> Result<Vec<(&'a str, u64)>, ReplayError> {
    let mut op_points = Vec::new();
    if let Some(points_val) = table.get("points") {
        let arr = points_val.as_array().ok_or_else(|| {
            ReplayError::new(format!(
                "{}: `points` must be an array",
                manifest_path.display()
            ))
        })?;
        for entry in arr {
            let tbl = entry.as_table().ok_or_else(|| {
                ReplayError::new(format!(
                    "{}: point entry must be a table",
                    manifest_path.display()
                ))
            })?;
            if table_str(tbl, "operation", operation)? == operation {
                let point = table_str(tbl, "point", operation)?;
                let calls = table_u64(tbl, "calls", operation)?;
                op_points.push((point, calls));
            }
        }
    }
    Ok(op_points)
}

/// Compute logical and optional physical-storage workload SHA-256 digests for a manifest operation.
fn workload_digests(
    manifest: &Path,
    capture: &toml::Table,
    operation_count: u64,
) -> Result<(String, Option<String>), ReplayError> {
    let files = capture
        .get("files")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| ReplayError::new(format!("{}: missing files array", manifest.display())))?;
    let mut logical_artifacts: Vec<(String, String, Vec<String>)> = Vec::with_capacity(files.len());
    let mut stored_artifacts: Vec<(String, String, Vec<String>)> = Vec::with_capacity(files.len());
    let mut has_literal = false;
    for entry in files {
        let tbl = entry.as_table().ok_or_else(|| {
            ReplayError::new(format!(
                "{}: file entry must be a table",
                manifest.display()
            ))
        })?;
        let path = tbl
            .get("path")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| {
                ReplayError::new(format!("{}: file entry missing path", manifest.display()))
            })?;
        let digest = tbl
            .get("sha256")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| {
                ReplayError::new(format!("{}: file entry missing sha256", manifest.display()))
            })?;
        let roles_arr = tbl
            .get("roles")
            .and_then(toml::Value::as_array)
            .ok_or_else(|| {
                ReplayError::new(format!("{}: file entry missing roles", manifest.display()))
            })?;
        let mut roles = Vec::with_capacity(roles_arr.len());
        for role_val in roles_arr {
            let role = role_val.as_str().ok_or_else(|| {
                ReplayError::new(format!("{}: role must be a string", manifest.display()))
            })?;
            roles.push(role.to_owned());
        }
        roles.sort();
        let logical = if let Some(lit) = tbl.get("literal_path").and_then(toml::Value::as_str) {
            has_literal = true;
            lit
        } else {
            path
        };
        logical_artifacts.push((logical.to_owned(), digest.to_owned(), roles.clone()));
        stored_artifacts.push((path.to_owned(), digest.to_owned(), roles));
    }
    logical_artifacts.sort();
    stored_artifacts.sort();
    let format_val = capture
        .get("format")
        .cloned()
        .unwrap_or(toml::Value::Integer(1));
    let format_json = toml_scalar_to_json(&format_val);
    let logical_json = serde_json::json!({
        "files": logical_artifacts,
        "format": format_json,
        "operations": operation_count,
    });
    let workload = sha256_hex(logical_json.to_string().as_bytes());
    let stored_workload = has_literal.then(|| {
        let stored_json = serde_json::json!({
            "files": stored_artifacts,
            "format": format_json,
            "operations": operation_count,
        });
        sha256_hex(stored_json.to_string().as_bytes())
    });
    Ok((workload, stored_workload))
}

/// Convert a manifest `format` scalar value into a JSON value preserving integer vs boolean types.
fn toml_scalar_to_json(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::Integer(num) => serde_json::Value::from(*num),
        toml::Value::Boolean(flag) => serde_json::Value::from(*flag),
        toml::Value::String(text) => serde_json::Value::from(text.as_str()),
        toml::Value::Float(num) => serde_json::json!(num),
        toml::Value::Datetime(dt) => serde_json::Value::from(dt.to_string()),
        toml::Value::Array(_) | toml::Value::Table(_) => serde_json::Value::from(value.to_string()),
    }
}

/// Build the JSON representation of component captures for `ryo-replay inventory --json`.
///
/// # Errors
///
/// Returns [`ReplayError`] if any manifest under `directory` is malformed or inconsistent.
pub fn inventory_json(
    directory: &Path,
    selected: Option<&str>,
) -> Result<serde_json::Value, ReplayError> {
    let pkg_inv = inventory(directory, selected)?;
    let mut ops_map = serde_json::Map::new();
    for (operation, fixtures) in pkg_inv.operations {
        let mut fixture_map = serde_json::Map::new();
        for (rel, cap) in fixtures {
            let points_json: Vec<serde_json::Value> = cap
                .contract
                .points
                .iter()
                .map(|(point, metrics)| {
                    let counts: Vec<(&str, &str)> = metrics
                        .iter()
                        .filter(|(key, _)| key.as_str() != "calls")
                        .map(|(key, val)| (key.as_str(), val.as_str()))
                        .collect();
                    serde_json::json!([point, counts])
                })
                .collect();
            let outputs: Vec<&str> = cap.contract.outputs.iter().map(String::as_str).collect();
            drop(fixture_map.insert(
                rel,
                serde_json::json!({
                    "digest": cap.digest,
                    "workload": cap.workload,
                    "stored_workload": cap.stored_workload,
                    "source": cap.source,
                    "single_point": cap.single_point,
                    "keyed": cap.keyed,
                    "point_calls": cap.point_calls,
                    "entry_clock": cap.entry_clock,
                    "batch_clock": cap.contract.batch_clock,
                    "outputs": outputs,
                    "points": points_json,
                }),
            ));
        }
        drop(ops_map.insert(operation, serde_json::Value::Object(fixture_map)));
    }
    Ok(serde_json::Value::Object(ops_map))
}

/// Collect all `(operation, digest)` contracts for wrong-answer auditing.
fn audit_inventory(
    directory: &Path,
    selected: Option<&str>,
) -> Result<BTreeMap<(String, String), Contract>, ReplayError> {
    let mut contracts = BTreeMap::new();
    for manifest in read_manifests(directory)? {
        let Some(ops) = optional_table(&manifest.path, &manifest.table, "operations")? else {
            continue;
        };
        for operation in ops.keys() {
            if selected.is_some_and(|wanted| wanted != operation) {
                continue;
            }
            let identity = (operation.clone(), manifest.digest.clone());
            if contracts.contains_key(&identity) {
                return Err(ReplayError::new(format!(
                    "{}: duplicate capture for {operation}",
                    manifest.path.display()
                )));
            }
            drop(contracts.insert(
                identity,
                contract_for(&manifest.path, &manifest.table, operation)?,
            ));
        }
    }
    Ok(contracts)
}

/// Discover Cargo packages under `<ryo_root>/crates/` via `cargo metadata`.
fn discover_packages(
    ryo_root: &Path,
    selected: Option<&str>,
) -> Result<Vec<CargoPackage>, ReplayError> {
    let output = Command::new("cargo")
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .current_dir(ryo_root)
        .output()
        .map_err(|error| ReplayError::new(format!("failed to run cargo metadata: {error}")))?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let root_value: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| ReplayError::new(format!("invalid cargo metadata JSON: {error}")))?;
    let packages = root_value
        .get("packages")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| ReplayError::new("cargo metadata missing packages array"))?;
    let crates_root = ryo_root.join("crates");
    let mut found = Vec::new();
    for pkg in packages {
        if let Some(entry) = parse_package_entry(pkg, &crates_root, selected)? {
            found.push(entry);
        }
    }
    Ok(found)
}

/// Parse one package entry from `cargo metadata` JSON.
fn parse_package_entry(
    pkg: &serde_json::Value,
    crates_root: &Path,
    selected: Option<&str>,
) -> Result<Option<CargoPackage>, ReplayError> {
    let Some(manifest_path) = pkg.get("manifest_path").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let Some(directory) = Path::new(manifest_path).parent() else {
        return Ok(None);
    };
    if !directory.starts_with(crates_root) {
        return Ok(None);
    }
    let Some(name) = pkg.get("name").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    if selected.is_some_and(|wanted| wanted != name) {
        return Ok(None);
    }
    let Some(id) = pkg.get("id").and_then(serde_json::Value::as_str) else {
        return Ok(None);
    };
    let replay_cfg = pkg
        .get("metadata")
        .and_then(|meta| meta.get("ryo"))
        .and_then(|meta| meta.get("performance"))
        .and_then(|meta| meta.get("component-replay"));
    let replay_kind = replay_cfg
        .and_then(|cfg| cfg.get("kind"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("bench")
        .to_owned();
    let replay_name = replay_cfg
        .and_then(|cfg| cfg.get("name"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or("performance")
        .to_owned();
    let declared = pkg
        .get("targets")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|targets| {
            targets.iter().any(|target| {
                target.get("name").and_then(serde_json::Value::as_str) == Some(replay_name.as_str())
                    && target
                        .get("kind")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|kinds| {
                            kinds
                                .iter()
                                .any(|kind| kind.as_str() == Some(replay_kind.as_str()))
                        })
            })
        });
    if matches!(replay_kind.as_str(), "bench" | "test") && declared {
        Ok(Some(CargoPackage {
            id: id.to_owned(),
            name: name.to_owned(),
            directory: directory.to_path_buf(),
            replay_kind,
            replay_name,
        }))
    } else if directory.join("tests/fixtures").is_dir() && !read_manifests(directory)?.is_empty() {
        Err(ReplayError::new(format!(
            "{name}: undeclared {replay_kind} replay target '{replay_name}'"
        )))
    } else {
        Ok(None)
    }
}

/// Build the replay target binary for `package` and return its executable path.
fn build_binary(ryo_root: &Path, package: &CargoPackage) -> Result<PathBuf, ReplayError> {
    let kind_flag = format!("--{}", package.replay_kind);
    let output = Command::new("cargo")
        .args([
            "build",
            "--locked",
            &kind_flag,
            &package.replay_name,
            "--package",
            &package.name,
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(ryo_root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| {
            ReplayError::new(format!(
                "{}: failed to invoke cargo build: {error}",
                package.name
            ))
        })?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "{}: cargo build exited with status {}",
            package.name, output.status
        )));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|error| {
        ReplayError::new(format!(
            "{}: non-UTF-8 cargo JSON output: {error}",
            package.name
        ))
    })?;
    let mut executables = Vec::new();
    for line in stdout.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value.get("reason").and_then(serde_json::Value::as_str) != Some("compiler-artifact") {
            continue;
        }
        if value.get("package_id").and_then(serde_json::Value::as_str) != Some(package.id.as_str())
        {
            continue;
        }
        let target_ok = value.get("target").is_some_and(|target| {
            target.get("name").and_then(serde_json::Value::as_str)
                == Some(package.replay_name.as_str())
                && target
                    .get("kind")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|kinds| {
                        kinds
                            .iter()
                            .any(|kind| kind.as_str() == Some(package.replay_kind.as_str()))
                    })
        });
        if target_ok && let Some(exe) = value.get("executable").and_then(serde_json::Value::as_str)
        {
            executables.push(PathBuf::from(exe));
        }
    }
    let [binary] = executables.as_slice() else {
        return Err(ReplayError::new(format!(
            "{}: expected 1 replay executable, found {}",
            package.name,
            executables.len()
        )));
    };
    Ok(binary.clone())
}

/// Run every declared Ryo component and workflow replay and verify all receipts and keyed fills.
///
/// # Errors
///
/// Returns [`ReplayError`] if any replay fails, violates its manifest contract, or none are found.
pub fn run_check(ryo_root: &Path, selection: &Selection) -> Result<(), ReplayError> {
    let packages = discover_packages(ryo_root, selection.package.as_deref())?;
    let mut failures = Vec::new();
    let mut checked = 0_usize;
    let mut checked_workflows = 0_usize;
    let mut stdout_handle = io::stdout();

    for package in &packages {
        let pkg_inv = inventory(&package.directory, selection.case.as_deref())?;
        if pkg_inv.operations.is_empty() && pkg_inv.workflows.is_empty() {
            continue;
        }
        let binary = build_binary(ryo_root, package)?;
        for (operation, contracts) in &pkg_inv.workflows {
            match run_single_case(&binary, &package.directory, operation) {
                Ok(stdout) => {
                    drop(write!(stdout_handle, "{stdout}"));
                    if let Err(error) = verify_workflow(operation, contracts, &stdout) {
                        failures.push(format!("{}/{operation}: {error}", package.name));
                    } else {
                        checked_workflows += 1;
                    }
                }
                Err(error) => failures.push(format!("{}/{operation}: {error}", package.name)),
            }
        }
        let mut keys_by_source: BTreeMap<String, BTreeMap<String, DispatchedKey>> = BTreeMap::new();
        for (operation, fixtures) in &pkg_inv.operations {
            match run_single_case(&binary, &package.directory, operation) {
                Ok(stdout) => {
                    drop(write!(stdout_handle, "{stdout}"));
                    match verify_operation_transcript(operation, fixtures, &stdout) {
                        Ok(Some(key)) => {
                            if let Some(first) = fixtures.values().next() {
                                let _prev: Option<DispatchedKey> = keys_by_source
                                    .entry(first.source.clone())
                                    .or_default()
                                    .insert(operation.clone(), key);
                            }
                            checked += 1;
                        }
                        Ok(None) => checked += 1,
                        Err(error) => {
                            failures.push(format!("{}/{operation}: {error}", package.name));
                        }
                    }
                }
                Err(error) => failures.push(format!("{}/{operation}: {error}", package.name)),
            }
        }
        if selection.case.is_none() {
            for (source, keyed) in &keys_by_source {
                if let Err(error) = verify_complete(source, keyed) {
                    failures.push(format!("{}/{error}", package.name));
                }
            }
        }
    }
    if !failures.is_empty() {
        return Err(ReplayError::new(failures.join("\n")));
    }
    if checked == 0 && checked_workflows == 0 {
        return Err(ReplayError::new("no replays registered"));
    }
    drop(writeln!(
        stdout_handle,
        "Verified {checked_workflows} independently selected workflow operations."
    ));
    drop(writeln!(
        stdout_handle,
        "Verified {checked} individually selected component operations."
    ));
    Ok(())
}

/// Verify one component operation's stdout transcript against its fixtures and keyed dispatch contract.
///
/// # Errors
///
/// Returns [`ReplayError`] on any receipt, clock, output, or keyed-fill mismatch.
pub fn verify_operation_transcript(
    operation: &str,
    fixtures: &BTreeMap<String, ComponentCapture>,
    stdout: &str,
) -> Result<Option<DispatchedKey>, ReplayError> {
    let contracts: BTreeMap<String, Contract> = fixtures
        .values()
        .map(|cap| (cap.digest.clone(), cap.contract.clone()))
        .collect();
    let single_points: BTreeMap<String, String> = fixtures
        .values()
        .filter_map(|cap| {
            cap.single_point
                .as_ref()
                .map(|pt| (cap.digest.clone(), pt.clone()))
        })
        .collect();
    let enclosures: BTreeSet<String> = fixtures
        .values()
        .filter(|cap| cap.entry_clock.is_some())
        .map(|cap| cap.digest.clone())
        .collect();
    verify_report(operation, &contracts, stdout, &single_points, &enclosures)?;
    let required_key = fixtures.values().any(|cap| cap.keyed);
    dispatched_key(stdout, required_key)
}

/// Run the wrong-answer audit across all matching Ryo packages and captures.
///
/// # Errors
///
/// Returns [`ReplayError`] if any capture fails its positive control or wrong-answer challenge.
pub fn run_audit(ryo_root: &Path, selection: &Selection) -> Result<(), ReplayError> {
    let packages = discover_packages(ryo_root, selection.package.as_deref())?;
    let mut failed_packages = 0_usize;
    let mut total_issues = 0_usize;
    let mut total_captures = 0_usize;
    let mut stdout_handle = io::stdout();

    for package in &packages {
        let contracts = audit_inventory(&package.directory, selection.case.as_deref())?;
        if contracts.is_empty() {
            continue;
        }
        total_captures += contracts.len();
        let binary = build_binary(ryo_root, package)?;
        let mut args = vec!["--audit", "--samples", "1"];
        if let Some(case) = &selection.case {
            args.push("--case");
            args.push(case.as_str());
        }
        let output = Command::new(&binary)
            .args(&args)
            .current_dir(&package.directory)
            .env("RYO_REPLAY_FORMAT", "text")
            .output()
            .map_err(|error| {
                ReplayError::new(format!(
                    "{}: failed to execute audit: {error}",
                    package.name
                ))
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut errors = verify_audit_report(&contracts, &stdout);
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let preview: String = stderr.trim().chars().take(180).collect();
            errors.push(format!("exit {} {preview}", output.status));
        }
        if errors.is_empty() {
            drop(writeln!(
                stdout_handle,
                "{}: verified {} captures",
                package.name,
                contracts.len()
            ));
        } else {
            failed_packages += 1;
            total_issues += errors.len();
            let shown: Vec<&str> = errors.iter().take(3).map(String::as_str).collect();
            drop(writeln!(
                stdout_handle,
                "{}: {} issues | {}",
                package.name,
                errors.len(),
                shown.join(" | ")
            ));
        }
    }
    if failed_packages > 0 {
        return Err(ReplayError::new(format!(
            "Replay audit failed in {failed_packages} packages ({total_issues} issues)"
        )));
    }
    if total_captures == 0 {
        return Err(ReplayError::new("no matching replay captures"));
    }
    drop(writeln!(
        stdout_handle,
        "Verified {total_captures} replay captures and wrong-answer controls."
    ));
    Ok(())
}

/// Run both component/workflow replay verification (`check`) and wrong-answer auditing (`audit`).
///
/// # Errors
///
/// Returns [`ReplayError`] if any replay verification or wrong-answer control fails.
pub fn run_verify(ryo_root: &Path, selection: &Selection) -> Result<(), ReplayError> {
    run_check(ryo_root, selection)?;
    run_audit(ryo_root, selection)
}

/// Verify that no established standalone operator capture disappeared relative to `base`.
///
/// # Errors
///
/// Returns [`ReplayError`] if the git base cannot be resolved or any baseline operator is missing.
pub fn run_baseline(repo_root: &Path, base: &str) -> Result<(), ReplayError> {
    if base.is_empty() {
        return Err(ReplayError::new("Missing Git comparison base"));
    }
    let revision_raw = git_stdout(
        repo_root,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{base}^{{commit}}"),
        ],
    )?;
    let revision = revision_raw.trim();
    let fixtures_rel = "projects/ryo/crates/kernel/operators/tests/fixtures";
    let tree = git_stdout_bytes(
        repo_root,
        &[
            "ls-tree",
            "-r",
            "--name-only",
            "-z",
            revision,
            "--",
            fixtures_rel,
        ],
    )?;
    let operators_dir = repo_root.join("projects/ryo/crates/kernel/operators");
    let mut required = BTreeSet::new();
    let mut base_total = 0_usize;
    for raw in tree.split(|&byte| byte == 0) {
        if raw.is_empty() {
            continue;
        }
        let name = String::from_utf8_lossy(raw);
        let Some(rel) = name.strip_prefix(&format!("{fixtures_rel}/")) else {
            continue;
        };
        if rel.ends_with("/case.toml") && rel.split('/').count() == 3 {
            let content = git_stdout(repo_root, &["show", &format!("{revision}:{name}")])?;
            let table: toml::Table = toml::from_str(&content)
                .map_err(|error| ReplayError::new(format!("{name}: {error}")))?;
            let ids = operator_identities(&table)?;
            base_total += ids.len();
            let components = table.get("components").and_then(toml::Value::as_table);
            let any_live_component = components.is_none_or(|map| {
                map.values().any(|val| {
                    val.as_str()
                        .is_some_and(|src| operators_dir.join(src).exists())
                })
            });
            if !any_live_component {
                continue;
            }
            for id in ids {
                let live = components
                    .and_then(|map| map.get(&id))
                    .and_then(toml::Value::as_str)
                    .map_or(true, |src| operators_dir.join(src).exists());
                if live {
                    let _ = required.insert(id);
                }
            }
        }
    }
    if base_total == 0 {
        return Err(ReplayError::new(format!(
            "No standalone operator baseline at {base}"
        )));
    }
    let fixtures_dir = repo_root.join(fixtures_rel);
    let mut current = BTreeSet::new();
    for manifest in read_manifests(&operators_dir)? {
        if let Ok(rel) = manifest.path.strip_prefix(&fixtures_dir)
            && rel.components().count() == 3
        {
            current.extend(operator_identities(&manifest.table)?);
        }
    }
    if current.is_empty() {
        return Err(ReplayError::new(
            "No standalone operator replay captures in HEAD",
        ));
    }
    let missing: Vec<&str> = required.difference(&current).map(String::as_str).collect();
    if !missing.is_empty() {
        return Err(ReplayError::new(format!(
            "Missing operator replay captures from base: {}",
            missing.join(", ")
        )));
    }
    drop(writeln!(
        io::stdout(),
        "Verified {} surviving ({} current) standalone operator captures against {base}.",
        required.len(),
        current.len()
    ));
    Ok(())
}

/// Parse a GitHub Actions event JSON file to resolve the comparison base commit.
///
/// # Errors
///
/// Returns [`ReplayError`] if the event file cannot be read, is invalid JSON, or has a malformed PR base.
pub fn base_revision_from_event(path: &Path) -> Result<String, ReplayError> {
    let raw = fs::read_to_string(path).map_err(|error| {
        ReplayError::new(format!(
            "failed to read GITHUB_EVENT_PATH {}: {error}",
            path.display()
        ))
    })?;
    let event: serde_json::Value = serde_json::from_str(&raw).map_err(|error| {
        ReplayError::new(format!(
            "malformed GITHUB_EVENT_PATH JSON {}: {error}",
            path.display()
        ))
    })?;
    if !event.is_object() {
        return Err(ReplayError::new(format!(
            "GITHUB_EVENT_PATH {} must contain a JSON object",
            path.display()
        )));
    }
    if let Some(pull_request) = event.get("pull_request") {
        let sha = pull_request
            .as_object()
            .and_then(|pr| pr.get("base"))
            .and_then(|base_obj| base_obj.get("sha"))
            .and_then(serde_json::Value::as_str)
            .filter(|val| !val.is_empty())
            .ok_or_else(|| {
                ReplayError::new(format!(
                    "GITHUB_EVENT_PATH {} pull_request must be an object with non-empty base.sha",
                    path.display()
                ))
            })?;
        return Ok(sha.to_owned());
    }
    if let Some(before_val) = event.get("before") {
        let before = before_val.as_str().ok_or_else(|| {
            ReplayError::new(format!(
                "GITHUB_EVENT_PATH {} `before` must be a string",
                path.display()
            ))
        })?;
        if before.bytes().any(|byte| byte != b'0') {
            return Ok(before.to_owned());
        }
    }
    Ok("HEAD^".to_owned())
}

/// Resolve the default Git comparison base from `GITHUB_EVENT_PATH` or `HEAD^`.
///
/// # Errors
///
/// Returns [`ReplayError`] if `GITHUB_EVENT_PATH` is set to an unreadable or malformed event file.
pub fn default_base_revision() -> Result<String, ReplayError> {
    if let Some(path) = env::var_os("GITHUB_EVENT_PATH").filter(|val| !val.is_empty()) {
        return base_revision_from_event(Path::new(&path));
    }
    Ok("HEAD^".to_owned())
}

/// Locate the repository root via `git rev-parse --show-toplevel`.
///
/// # Errors
///
/// Returns [`ReplayError`] if git fails.
pub fn locate_repo_root(start: &Path) -> Result<PathBuf, ReplayError> {
    let out = git_stdout(start, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(out.trim()))
}

/// Execute one operation sample in a fresh replay process.
fn run_single_case(
    binary: &Path,
    directory: &Path,
    operation: &str,
) -> Result<String, ReplayError> {
    let output = Command::new(binary)
        .args(["--case", operation, "--samples", "1"])
        .current_dir(directory)
        .env("RYO_REPLAY_FORMAT", "text")
        .output()
        .map_err(|error| {
            ReplayError::new(format!("failed to run {}: {error}", binary.display()))
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() {
        drop(write!(io::stdout(), "{stdout}"));
        return Err(ReplayError::new(format!("exited {}", output.status)));
    }
    Ok(stdout)
}

/// Run a `git` command and return its raw stdout bytes.
fn git_stdout_bytes(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, ReplayError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|error| {
            ReplayError::new(format!("failed to run git {}: {error}", args.join(" ")))
        })?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(output.stdout)
}

/// Run a `git` command and return its UTF-8 stdout.
fn git_stdout(cwd: &Path, args: &[&str]) -> Result<String, ReplayError> {
    let bytes = git_stdout_bytes(cwd, args)?;
    String::from_utf8(bytes)
        .map_err(|error| ReplayError::new(format!("git output not UTF-8: {error}")))
}

/// Compute lowercase hex SHA-256 of `bytes`.
fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _written: fmt::Result = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Deterministic Valgrind Callgrind instruction and simulated cache-miss counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallgrindMetrics {
    /// Total CPU instructions fetched (`Ir`).
    pub instructions: u64,
    /// Total data cache reads (`Dr`).
    pub data_reads: u64,
    /// Total data cache writes (`Dw`).
    pub data_writes: u64,
    /// Combined L1 instruction and data cache misses (`I1mr + D1mr + D1mw`).
    pub l1_misses: u64,
    /// Combined last-level instruction and data cache misses (`ILmr + DLmr + DLmw`).
    pub ll_misses: u64,
    /// Deterministic estimated cycles (`Ir + 10 * l1_misses + 100 * ll_misses`).
    pub estimated_cycles: u64,
}

/// Default curated `(package, operation, bmf_benchmark_name)` workloads for `ryo-replay callgrind`.
pub(crate) const DEFAULT_CALLGRIND_CASES: [(&str, &str, &str); 10] = [
    ("idiomatic-sh-ryo-ryoql", "ryoql.pattern", "ryoql/pattern"),
    (
        "idiomatic-sh-ryo-ryoql",
        "ryoql.query_tokens",
        "ryoql/query_tokens",
    ),
    (
        "idiomatic-sh-ryo-plan",
        "plan.pattern_plan",
        "plan/pattern_plan",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.direct_match.compiler",
        "operators/direct_match.compiler",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.direct_match.screener",
        "operators/direct_match.screener",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.direct_match.token_roots",
        "operators/direct_match.token_roots",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.direct_match.evaluator",
        "operators/direct_match.evaluator",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.direct_match.flow_reachability",
        "operators/direct_match.flow_reachability",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "operators.walk_runner.walk_pass",
        "operators/walk_runner.walk_pass",
    ),
    ("idiomatic-sh-ryo-engine", "query", "query/query"),
];

/// Fixed simulated cache hierarchy passed to Valgrind Callgrind for hardware-independent counts.
const CALLGRIND_CACHE_FLAGS: [&str; 9] = [
    "--tool=callgrind",
    "--I1=32768,8,64",
    "--D1=32768,8,64",
    "--LL=8388608,16,64",
    "--cache-sim=yes",
    "--branch-sim=no",
    "--dump-instr=no",
    "--collect-jumps=no",
    "--collect-atstart=no",
];

/// Non-inlined symbol filter matching `ryo_replay::suite::ryo_replay_callgrind_region`.
const CALLGRIND_TOGGLE_FLAG: &str = "--toggle-collect=*ryo_replay_callgrind_region*";

/// Parse Valgrind Callgrind `events:` and `summary:` lines into deterministic counters.
///
/// # Errors
///
/// Returns [`ReplayError`] when required header lines, event columns, or non-zero instruction
/// counts are absent or malformed.
pub fn parse_callgrind_summary(content: &str) -> Result<CallgrindMetrics, ReplayError> {
    let mut events: Option<Vec<&str>> = None;
    let mut summary: Option<Vec<u64>> = None;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("events:") {
            let names: Vec<&str> = rest.split_whitespace().collect();
            if names.is_empty() {
                return Err(ReplayError::new("callgrind output has empty events header"));
            }
            events = Some(names);
        } else if let Some(rest) = line.strip_prefix("summary:") {
            let mut values = Vec::new();
            for token in rest.split_whitespace() {
                let parsed = token.parse::<u64>().map_err(|error| {
                    ReplayError::new(format!("invalid callgrind counter '{token}': {error}"))
                })?;
                values.push(parsed);
            }
            summary = Some(values);
        } else {
            // Non-summary callgrind profile record.
        }
    }
    let event_names =
        events.ok_or_else(|| ReplayError::new("callgrind output missing 'events:' header"))?;
    let summary_values =
        summary.ok_or_else(|| ReplayError::new("callgrind output missing 'summary:' line"))?;
    if summary_values.len() > event_names.len() {
        return Err(ReplayError::new(format!(
            "callgrind events/summary column mismatch: {} events vs {} values",
            event_names.len(),
            summary_values.len()
        )));
    }
    let mut by_name: BTreeMap<&str, u64> = BTreeMap::new();
    for (index, name) in event_names.into_iter().enumerate() {
        // Valgrind Callgrind omits trailing zero counters from `summary:`.
        let value = summary_values.get(index).copied().unwrap_or(0_u64);
        let _prev: Option<u64> = by_name.insert(name, value);
    }
    let read_counter = |key: &str| -> Result<u64, ReplayError> {
        by_name
            .get(key)
            .copied()
            .ok_or_else(|| ReplayError::new(format!("callgrind output missing counter '{key}'")))
    };
    let instructions = read_counter("Ir")?;
    if instructions == 0_u64 {
        return Err(ReplayError::new(
            "callgrind recorded 0 instructions (toggle-collect symbol did not match)",
        ));
    }
    let data_reads = read_counter("Dr")?;
    let data_writes = read_counter("Dw")?;
    let primary_instr_misses = read_counter("I1mr")?;
    let primary_read_misses = read_counter("D1mr")?;
    let primary_write_misses = read_counter("D1mw")?;
    let last_level_instr_misses = read_counter("ILmr")?;
    let last_level_read_misses = read_counter("DLmr")?;
    let last_level_write_misses = read_counter("DLmw")?;
    let primary_cache_misses = primary_instr_misses
        .checked_add(primary_read_misses)
        .and_then(|sum| sum.checked_add(primary_write_misses))
        .ok_or_else(|| ReplayError::new("callgrind L1 cache-miss total overflowed u64"))?;
    let last_level_cache_misses = last_level_instr_misses
        .checked_add(last_level_read_misses)
        .and_then(|sum| sum.checked_add(last_level_write_misses))
        .ok_or_else(|| ReplayError::new("callgrind LL cache-miss total overflowed u64"))?;
    let primary_penalty = primary_cache_misses
        .checked_mul(10_u64)
        .ok_or_else(|| ReplayError::new("callgrind L1 cycle penalty overflowed u64"))?;
    let last_level_penalty = last_level_cache_misses
        .checked_mul(100_u64)
        .ok_or_else(|| ReplayError::new("callgrind LL cycle penalty overflowed u64"))?;
    let estimated_cycles = instructions
        .checked_add(primary_penalty)
        .and_then(|sum| sum.checked_add(last_level_penalty))
        .ok_or_else(|| ReplayError::new("callgrind estimated cycles overflowed u64"))?;
    Ok(CallgrindMetrics {
        instructions,
        data_reads,
        data_writes,
        l1_misses: primary_cache_misses,
        ll_misses: last_level_cache_misses,
        estimated_cycles,
    })
}

/// Serialize deterministic Callgrind measurements as Asymptote Bencher Metric Format JSON.
///
/// # Errors
///
/// Returns [`ReplayError`] when `results` is empty or JSON serialization fails.
pub fn format_callgrind_bmf(
    results: &BTreeMap<String, CallgrindMetrics>,
) -> Result<String, ReplayError> {
    if results.is_empty() {
        return Err(ReplayError::new("no callgrind measurements collected"));
    }
    let mut document: serde_json::Map<String, serde_json::Value> = serde_json::Map::new();
    for (benchmark, metrics) in results {
        let mut measures = serde_json::Map::new();
        drop(measures.insert(
            "estimated-cycles".to_owned(),
            serde_json::json!({ "value": metrics.estimated_cycles }),
        ));
        drop(measures.insert(
            "instructions".to_owned(),
            serde_json::json!({ "value": metrics.instructions }),
        ));
        drop(measures.insert(
            "l1-misses".to_owned(),
            serde_json::json!({ "value": metrics.l1_misses }),
        ));
        drop(measures.insert(
            "ll-misses".to_owned(),
            serde_json::json!({ "value": metrics.ll_misses }),
        ));
        drop(document.insert(benchmark.clone(), serde_json::Value::Object(measures)));
    }
    serde_json::to_string_pretty(&serde_json::Value::Object(document))
        .map_err(|error| ReplayError::new(format!("failed to serialize callgrind BMF: {error}")))
}

/// Build the release replay target binary with line tables so Callgrind resolves toggle symbols.
fn build_callgrind_binary(ryo_root: &Path, package: &CargoPackage) -> Result<PathBuf, ReplayError> {
    let kind_flag = format!("--{}", package.replay_kind);
    let output = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--locked",
            &kind_flag,
            &package.replay_name,
            "--package",
            &package.name,
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(ryo_root)
        .env("CARGO_PROFILE_RELEASE_LTO", "off")
        .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "16")
        .env("CARGO_PROFILE_RELEASE_DEBUG", "line-tables-only")
        .stderr(Stdio::inherit())
        .output()
        .map_err(|error| {
            ReplayError::new(format!(
                "{}: failed to invoke cargo build for callgrind: {error}",
                package.name
            ))
        })?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "{}: callgrind cargo build exited with status {}",
            package.name, output.status
        )));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|error| {
        ReplayError::new(format!(
            "{}: non-UTF-8 cargo JSON output: {error}",
            package.name
        ))
    })?;
    let mut executables = Vec::new();
    for line in stdout.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value.get("reason").and_then(serde_json::Value::as_str) != Some("compiler-artifact") {
            continue;
        }
        if value.get("package_id").and_then(serde_json::Value::as_str) != Some(package.id.as_str())
        {
            continue;
        }
        let target_ok = value.get("target").is_some_and(|target| {
            target.get("name").and_then(serde_json::Value::as_str)
                == Some(package.replay_name.as_str())
                && target
                    .get("kind")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|kinds| {
                        kinds
                            .iter()
                            .any(|kind| kind.as_str() == Some(package.replay_kind.as_str()))
                    })
        });
        if target_ok && let Some(exe) = value.get("executable").and_then(serde_json::Value::as_str)
        {
            executables.push(PathBuf::from(exe));
        }
    }
    let [binary] = executables.as_slice() else {
        return Err(ReplayError::new(format!(
            "{}: expected 1 callgrind replay executable, found {}",
            package.name,
            executables.len()
        )));
    };
    Ok(binary.clone())
}

/// Resolve the canonical Callgrind BMF benchmark name for `(package, operation)`.
#[must_use]
pub fn callgrind_benchmark_name(package: &str, operation: &str) -> String {
    if let Some(&(_, _, curated)) = DEFAULT_CALLGRIND_CASES
        .iter()
        .find(|&&(pkg, op, _)| pkg == package && op == operation)
    {
        return curated.to_owned();
    }
    let short = package.strip_prefix("idiomatic-sh-ryo-").unwrap_or(package);
    format!("{short}/{operation}")
}

/// Atomically create an isolated scratch directory for Valgrind Callgrind outputs.
fn callgrind_scratch_dir() -> Result<PathBuf, ReplayError> {
    let base = env::temp_dir();
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0_u128, |elapsed| elapsed.as_nanos());
    for attempt in 0_u32..64_u32 {
        let dir = base.join(format!("ryo-callgrind-{pid}-{nanos}-{attempt}"));
        #[expect(
            clippy::create_dir,
            reason = "atomic exclusive directory creation prevents predictable /tmp collision or symlink races"
        )]
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(ReplayError::new(format!(
                    "failed to create callgrind scratch dir {}: {error}",
                    dir.display()
                )));
            }
        }
    }
    Err(ReplayError::new(
        "failed to allocate unique callgrind scratch directory after 64 attempts",
    ))
}

/// Run one replay operation under Valgrind Callgrind, verify its transcript, and parse its counters.
fn measure_callgrind_case(
    binary: &Path,
    directory: &Path,
    operation: &str,
    out_file: &Path,
    pkg_inv: &PackageInventory,
) -> Result<CallgrindMetrics, ReplayError> {
    let out_flag = format!("--callgrind-out-file={}", out_file.display());
    let output = Command::new("valgrind")
        .args(CALLGRIND_CACHE_FLAGS)
        .arg(CALLGRIND_TOGGLE_FLAG)
        .arg(&out_flag)
        .arg(binary)
        .args(["--case", operation, "--samples", "1"])
        .current_dir(directory)
        .env("RYO_REPLAY_FORMAT", "text")
        .output()
        .map_err(|error| {
            ReplayError::new(format!(
                "failed to run valgrind callgrind for {operation} (ensure valgrind is installed): {error}"
            ))
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(ReplayError::new(format!(
            "callgrind failed for {operation} ({}):\n{}\n{}",
            output.status,
            stdout.trim(),
            stderr.trim()
        )));
    }
    if let Some(fixtures) = pkg_inv.operations.get(operation) {
        let _dispatched: Option<DispatchedKey> =
            verify_operation_transcript(operation, fixtures, &stdout)?;
    } else if let Some(contracts) = pkg_inv.workflows.get(operation) {
        verify_workflow(operation, contracts, &stdout)?;
    } else {
        return Err(ReplayError::new(format!(
            "{}: no replay capture inventory registered for {operation}",
            directory.display()
        )));
    }
    let profile = fs::read_to_string(out_file).map_err(|error| {
        ReplayError::new(format!(
            "failed to read callgrind profile {}: {error}",
            out_file.display()
        ))
    })?;
    parse_callgrind_summary(&profile)
}

/// Measure deterministic Valgrind Callgrind CPU instruction & cache counters and emit Asymptote BMF JSON.
///
/// # Errors
///
/// Returns [`ReplayError`] if Valgrind is unavailable, a build or replay fails, or summary parsing fails.
pub fn run_callgrind(ryo_root: &Path, selection: &Selection) -> Result<(), ReplayError> {
    let cases: Vec<(String, String, String)> = match (&selection.package, &selection.case) {
        (None, None) => DEFAULT_CALLGRIND_CASES
            .iter()
            .map(|&(pkg, op, bench)| (pkg.to_owned(), op.to_owned(), bench.to_owned()))
            .collect(),
        (Some(pkg), Some(op)) => {
            vec![(pkg.clone(), op.clone(), callgrind_benchmark_name(pkg, op))]
        }
        (Some(pkg), None) => {
            let matched: Vec<(String, String, String)> = DEFAULT_CALLGRIND_CASES
                .iter()
                .filter(|&&(default_pkg, _, _)| default_pkg == pkg)
                .map(|&(default_pkg, op, bench)| {
                    (default_pkg.to_owned(), op.to_owned(), bench.to_owned())
                })
                .collect();
            if matched.is_empty() {
                return Err(ReplayError::new(format!(
                    "no default callgrind cases for {pkg}; pass --case <operation>"
                )));
            }
            matched
        }
        (None, Some(_)) => {
            return Err(ReplayError::new("--case requires --package"));
        }
    };

    let discovered = discover_packages(ryo_root, None)?;
    let by_name: BTreeMap<&str, &CargoPackage> = discovered
        .iter()
        .map(|pkg| (pkg.name.as_str(), pkg))
        .collect();
    let mut binaries: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut inventories: BTreeMap<String, PackageInventory> = BTreeMap::new();
    for (pkg_name, _, _) in &cases {
        if !binaries.contains_key(pkg_name) {
            let pkg = by_name
                .get(pkg_name.as_str())
                .copied()
                .ok_or_else(|| ReplayError::new(format!("unknown replay package '{pkg_name}'")))?;
            let bin = build_callgrind_binary(ryo_root, pkg)?;
            let pkg_inv = inventory(&pkg.directory, None)?;
            drop(binaries.insert(pkg_name.clone(), bin));
            drop(inventories.insert(pkg_name.clone(), pkg_inv));
        }
    }

    let scratch = callgrind_scratch_dir()?;
    let mut results: BTreeMap<String, CallgrindMetrics> = BTreeMap::new();
    let run_result = (|| -> Result<(), ReplayError> {
        for (index, (pkg_name, operation, benchmark)) in cases.iter().enumerate() {
            let pkg = by_name
                .get(pkg_name.as_str())
                .copied()
                .ok_or_else(|| ReplayError::new(format!("unknown replay package '{pkg_name}'")))?;
            let binary = binaries.get(pkg_name).ok_or_else(|| {
                ReplayError::new(format!("missing built binary for '{pkg_name}'"))
            })?;
            let pkg_inv = inventories.get(pkg_name).ok_or_else(|| {
                ReplayError::new(format!("missing capture inventory for '{pkg_name}'"))
            })?;
            let out_file = scratch.join(format!("case-{index}.callgrind.out"));
            let metrics =
                measure_callgrind_case(binary, &pkg.directory, operation, &out_file, pkg_inv)?;
            let _prev: Option<CallgrindMetrics> = results.insert(benchmark.clone(), metrics);
        }
        Ok(())
    })();
    drop(fs::remove_dir_all(&scratch));
    run_result?;

    let bmf = format_callgrind_bmf(&results)?;
    writeln!(io::stdout(), "{bmf}")
        .map_err(|error| ReplayError::new(format!("failed to write callgrind BMF: {error}")))?;
    Ok(())
}

/// Entrypoint dispatcher for the `ryo-replay` CLI binary.
///
/// # Errors
///
/// Returns [`ReplayError`] on invalid arguments or failed verification.
pub fn run_cli(args: impl IntoIterator<Item = OsString>) -> Result<(), ReplayError> {
    let mut iter = args.into_iter().skip(1);
    let Some(subcommand) = iter.next().and_then(|val| val.into_string().ok()) else {
        return Err(ReplayError::new(
            "usage: ryo-replay <check|audit|verify|baseline|callgrind|tool-deps|verify-report|inventory> [options]",
        ));
    };
    let cwd = env::current_dir()
        .map_err(|error| ReplayError::new(format!("failed to read cwd: {error}")))?;
    let repo_root = locate_repo_root(&cwd)?;
    let ryo_root = repo_root.join("projects/ryo");

    match subcommand.as_str() {
        "check" | "audit" | "verify" | "callgrind" => {
            let mut selection = Selection::default();
            while let Some(arg) = iter.next() {
                let flag = arg
                    .into_string()
                    .map_err(|_bad| ReplayError::new("non-UTF-8 command-line argument"))?;
                match flag.as_str() {
                    "--package" => {
                        let val = iter
                            .next()
                            .and_then(|raw| raw.into_string().ok())
                            .ok_or_else(|| ReplayError::new("--package requires a value"))?;
                        selection.package = Some(val);
                    }
                    "--case" => {
                        let val = iter
                            .next()
                            .and_then(|raw| raw.into_string().ok())
                            .ok_or_else(|| ReplayError::new("--case requires a value"))?;
                        selection.case = Some(val);
                    }
                    other => return Err(ReplayError::new(format!("unknown argument: {other}"))),
                }
            }
            if selection.case.is_some() && selection.package.is_none() {
                return Err(ReplayError::new("--case requires --package"));
            }
            match subcommand.as_str() {
                "check" => run_check(&ryo_root, &selection),
                "audit" => run_audit(&ryo_root, &selection),
                "verify" => run_verify(&ryo_root, &selection),
                _ => run_callgrind(&ryo_root, &selection),
            }
        }
        "baseline" => {
            let mut base = None;
            while let Some(arg) = iter.next() {
                let flag = arg
                    .into_string()
                    .map_err(|_bad| ReplayError::new("non-UTF-8 command-line argument"))?;
                match flag.as_str() {
                    "--base" => {
                        let val = iter
                            .next()
                            .and_then(|raw| raw.into_string().ok())
                            .ok_or_else(|| ReplayError::new("--base requires a value"))?;
                        base = Some(val);
                    }
                    other => return Err(ReplayError::new(format!("unknown argument: {other}"))),
                }
            }
            let target_base = match base {
                Some(explicit) => explicit,
                None => default_base_revision()?,
            };
            run_baseline(&repo_root, &target_base)
        }
        "tool-deps" => {
            let mut fetch = false;
            for arg in iter {
                let flag = arg
                    .into_string()
                    .map_err(|_bad| ReplayError::new("non-UTF-8 command-line argument"))?;
                if flag == "--fetch" {
                    fetch = true;
                } else {
                    return Err(ReplayError::new(format!("unknown argument: {flag}")));
                }
            }
            run_tool_deps(&repo_root, fetch)
        }
        "verify-report" => run_verify_report_cli(iter),
        "inventory" => run_inventory_cli(iter),
        other => Err(ReplayError::new(format!(
            "unknown subcommand '{other}'; expected check, audit, verify, baseline, callgrind, tool-deps, verify-report, or inventory"
        ))),
    }
}

/// Emit the JSON component capture inventory for `--directory <dir> [--case <op>] --json`.
fn run_inventory_cli(mut iter: impl Iterator<Item = OsString>) -> Result<(), ReplayError> {
    let mut directory = None;
    let mut case = None;
    let mut json_flag = false;
    while let Some(arg) = iter.next() {
        let flag = arg
            .into_string()
            .map_err(|_bad| ReplayError::new("non-UTF-8 command-line argument"))?;
        match flag.as_str() {
            "--directory" => {
                let val = iter
                    .next()
                    .and_then(|raw| raw.into_string().ok())
                    .ok_or_else(|| ReplayError::new("--directory requires a value"))?;
                directory = Some(PathBuf::from(val));
            }
            "--case" => {
                let val = iter
                    .next()
                    .and_then(|raw| raw.into_string().ok())
                    .ok_or_else(|| ReplayError::new("--case requires a value"))?;
                case = Some(val);
            }
            "--json" => json_flag = true,
            other => return Err(ReplayError::new(format!("unknown argument: {other}"))),
        }
    }
    if !json_flag {
        return Err(ReplayError::new("inventory requires --json"));
    }
    let dir = directory.ok_or_else(|| ReplayError::new("--directory is required"))?;
    let payload = inventory_json(&dir, case.as_deref())?;
    drop(writeln!(io::stdout(), "{payload}"));
    Ok(())
}

/// Verify a single component operation transcript piped to stdin against `<directory>/tests/fixtures`.
fn run_verify_report_cli(mut iter: impl Iterator<Item = OsString>) -> Result<(), ReplayError> {
    let mut directory = None;
    let mut operation = None;
    while let Some(arg) = iter.next() {
        let flag = arg
            .into_string()
            .map_err(|_bad| ReplayError::new("non-UTF-8 command-line argument"))?;
        match flag.as_str() {
            "--directory" => {
                let val = iter
                    .next()
                    .and_then(|raw| raw.into_string().ok())
                    .ok_or_else(|| ReplayError::new("--directory requires a value"))?;
                directory = Some(PathBuf::from(val));
            }
            "--operation" => {
                let val = iter
                    .next()
                    .and_then(|raw| raw.into_string().ok())
                    .ok_or_else(|| ReplayError::new("--operation requires a value"))?;
                operation = Some(val);
            }
            other => return Err(ReplayError::new(format!("unknown argument: {other}"))),
        }
    }
    let dir = directory.ok_or_else(|| ReplayError::new("--directory is required"))?;
    let op = operation.ok_or_else(|| ReplayError::new("--operation is required"))?;
    let pkg_inv = inventory(&dir, Some(&op))?;
    let fixtures = pkg_inv.operations.get(&op).ok_or_else(|| {
        ReplayError::new(format!(
            "{}: no component captures registered for {op}",
            dir.display()
        ))
    })?;
    let mut transcript = String::new();
    let _read = io::stdin().read_to_string(&mut transcript)?;
    let key = verify_operation_transcript(&op, fixtures, &transcript)?;
    if let Some(dispatched) = key {
        drop(writeln!(
            io::stdout(),
            "{{\"count\":{},\"ordinal\":{}}}",
            dispatched.count,
            dispatched.ordinal
        ));
    } else {
        drop(writeln!(io::stdout(), "null"));
    }
    Ok(())
}
