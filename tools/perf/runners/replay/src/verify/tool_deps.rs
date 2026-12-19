//! Locked, all-target Cargo dependency graph audit for repository-global tools.

use crate::ReplayError;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    env, fs,
    io::{self, Write as _},
    path::{Component, Path, PathBuf},
    process::Command,
};

/// Official crates.io registry source string reported by `cargo metadata` and `Cargo.lock`.
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

/// First-party Git remotes whose crates must live under `tools/` and match registered global packages.
const FIRST_PARTY_GIT: &[&str] = &["github.com/idiomatic-sh/idiomatic"];

/// External Git remotes explicitly approved for global tooling.
const EXTERNAL_GIT: &[&str] = &["github.com/rust-lang/rust-clippy"];

/// Historical published crates.io product identities retired from current product workspaces.
const HISTORICAL_PRODUCTS: &[(&str, &str)] = &[
    (
        "idiomatic-sh-ryo-derived",
        "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    ),
    (
        "idiomatic-sh-ryo-execution-runtime",
        "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    ),
    (
        "idiomatic-sh-ryo-operators",
        "idiomatic-sh-tastemaker-v0.1.4:crates/ryo/release-plz.toml",
    ),
    (
        "idiomatic-sh-ryo-javascript",
        "idiomatic-sh-tastemaker-v0.1.3:crates/ryo/release-plz.toml",
    ),
];

/// Normalize Cargo's Git transport spelling (`git+https://...`, `git@host:path`, `ssh://...`, `git://...`).
///
/// # Errors
///
/// Returns [`ReplayError`] if the URL uses an unsupported scheme, omits a host, specifies a port, or has an empty path.
pub fn normalize_git_url(source: &str) -> Result<String, ReplayError> {
    let without_prefix = source.strip_prefix("git+").unwrap_or(source);
    let owned_converted;
    let normalized = if let Some(after_at) = without_prefix.strip_prefix("git@") {
        let first_slash = after_at.find('/');
        let first_colon = after_at.find(':');
        if let Some(colon) = first_colon
            && first_slash.is_none_or(|slash| colon < slash)
        {
            let host = after_at.get(..colon).unwrap_or_default();
            let path = after_at.get(colon + 1..).unwrap_or_default();
            owned_converted = format!("ssh://{host}/{path}");
            owned_converted.as_str()
        } else {
            return Err(ReplayError::new(format!(
                "unregistered Git source {source}"
            )));
        }
    } else {
        without_prefix
    };

    let (scheme, rest) = normalized
        .split_once("://")
        .ok_or_else(|| ReplayError::new(format!("unregistered Git source {source}")))?;
    if !matches!(scheme, "https" | "ssh" | "git") {
        return Err(ReplayError::new(format!(
            "unregistered Git source {source}"
        )));
    }
    let without_fragment = rest.split_once('#').map_or(rest, |(head, _)| head);
    let without_query = without_fragment
        .split_once('?')
        .map_or(without_fragment, |(head, _)| head);
    let (authority, raw_path) = without_query
        .split_once('/')
        .ok_or_else(|| ReplayError::new(format!("unregistered Git source {source}")))?;
    let host_part = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if host_part.is_empty() || host_part.contains(':') {
        return Err(ReplayError::new(format!(
            "unregistered Git source {source}"
        )));
    }
    let host = host_part.to_ascii_lowercase();
    let trimmed = raw_path.trim_matches('/');
    let stripped = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    if stripped.is_empty() {
        return Err(ReplayError::new(format!(
            "unregistered Git source {source}"
        )));
    }
    let path = if host == "github.com" {
        stripped.to_ascii_lowercase()
    } else {
        stripped.to_owned()
    };
    Ok(format!("{host}/{path}"))
}

/// Refuse unregistered Cargo source replacements, `[patch]`, `paths`, `include`, or override env vars.
///
/// # Errors
///
/// Returns [`ReplayError`] if any active Cargo config or environment variable overrides dependency sources.
pub fn check_configuration(root: &Path, manifest: &Path) -> Result<(), ReplayError> {
    let mut directories = BTreeSet::new();
    if let Some(cargo_home) = env::var_os("CARGO_HOME").filter(|val| !val.is_empty()) {
        let _inserted: bool = directories.insert(PathBuf::from(cargo_home));
    } else if let Some(home) = env::var_os("HOME").filter(|val| !val.is_empty()) {
        let _inserted: bool = directories.insert(PathBuf::from(home).join(".cargo"));
    } else {
        // No HOME or CARGO_HOME configured; still inspect repository and ancestor configs.
    }
    for start in [manifest.parent().unwrap_or(root), root] {
        for ancestor in start.ancestors() {
            let _inserted: bool = directories.insert(ancestor.join(".cargo"));
        }
    }
    for directory in directories {
        for filename in ["config", "config.toml"] {
            let config_path = directory.join(filename);
            if !config_path.is_file() {
                continue;
            }
            let raw = fs::read_to_string(&config_path).map_err(|error| {
                ReplayError::new(format!("failed to read {}: {error}", config_path.display()))
            })?;
            let data: toml::Table = toml::from_str(&raw).map_err(|error| {
                ReplayError::new(format!(
                    "failed to parse {}: {error}",
                    config_path.display()
                ))
            })?;
            check_config_table(&config_path, &data)?;
        }
    }
    for (key, _val) in env::vars() {
        if key.starts_with("CARGO_SOURCE_") || key == "CARGO_PATHS" {
            return Err(ReplayError::new(format!(
                "unregistered Cargo dependency source override: {key}"
            )));
        }
    }
    Ok(())
}

/// Locked checksums indexed by `(name, version, source)`.
type LockChecksums = BTreeMap<(String, String, Option<String>), String>;

/// Inspect a parsed Cargo config table for forbidden source rewrites or overrides.
///
/// # Errors
///
/// Returns [`ReplayError`] if `source.*.replace-with`, `patch`, `paths`, or `include` is declared.
pub fn check_config_table(config_path: &Path, data: &toml::Table) -> Result<(), ReplayError> {
    if let Some(sources) = data.get("source").and_then(toml::Value::as_table) {
        for source_entry in sources.values() {
            if source_entry
                .as_table()
                .is_some_and(|table| table.contains_key("replace-with"))
            {
                return Err(ReplayError::new(format!(
                    "unregistered Cargo source replacement in {}",
                    config_path.display()
                )));
            }
        }
    }
    for forbidden in ["patch", "paths", "include"] {
        let present = data.get(forbidden).is_some_and(|val| match val {
            toml::Value::Table(tbl) => !tbl.is_empty(),
            toml::Value::Array(arr) => !arr.is_empty(),
            toml::Value::String(text) => !text.is_empty(),
            toml::Value::Integer(_)
            | toml::Value::Float(_)
            | toml::Value::Boolean(_)
            | toml::Value::Datetime(_) => true,
        });
        if present {
            return Err(ReplayError::new(format!(
                "unregistered Cargo patch, path override or included config in {}",
                config_path.display()
            )));
        }
    }
    Ok(())
}

/// Validate a resolved `cargo metadata` graph against `Cargo.lock`, product identities, and global tool ownership.
///
/// # Errors
///
/// Returns [`ReplayError`] on any transitive dependency outside `tools/`, product crate, missing checksum, or unapproved Git source.
pub fn validate_graph(
    root: &Path,
    graph: &Value,
    products: &BTreeMap<String, String>,
    initial_global_packages: &BTreeMap<String, PathBuf>,
) -> Result<Vec<String>, ReplayError> {
    let canonical_tools = fs::canonicalize(root.join("tools")).map_err(|error| {
        ReplayError::new(format!("failed to canonicalize tools directory: {error}"))
    })?;
    let canonical_root = fs::canonicalize(root)
        .map_err(|error| ReplayError::new(format!("failed to canonicalize repo root: {error}")))?;

    let (packages, nodes) = index_metadata_graph(graph)?;
    let (roots, global_packages) = discover_global_roots(
        graph,
        &packages,
        &canonical_root,
        &canonical_tools,
        initial_global_packages,
    )?;

    let workspace_root = graph
        .get("workspace_root")
        .and_then(Value::as_str)
        .ok_or_else(|| ReplayError::new("cargo metadata missing workspace_root"))?;
    let checksums = read_lock_checksums(&Path::new(workspace_root).join("Cargo.lock"))?;

    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::new();
    for pkg_id in roots {
        let pkg_name = packages
            .get(&pkg_id)
            .and_then(|pkg| pkg.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(&pkg_id)
            .to_owned();
        queue.push_back((pkg_id, pkg_name));
    }
    let mut receipt = Vec::new();
    while let Some((pkg_id, chain)) = queue.pop_front() {
        if !seen.insert(pkg_id.clone()) {
            continue;
        }
        let pkg = packages
            .get(&pkg_id)
            .ok_or_else(|| ReplayError::new(format!("missing package {pkg_id} in metadata")))?;
        let evidence = check_source(
            &canonical_root,
            &canonical_tools,
            pkg,
            &checksums,
            products,
            &global_packages,
        )
        .map_err(|error| ReplayError::new(format!("{chain}: {error}")))?;
        let name = pkg.get("name").and_then(Value::as_str).unwrap_or("?");
        let version = pkg.get("version").and_then(Value::as_str).unwrap_or("?");
        receipt.push(format!("{name} {version} {evidence}"));
        enqueue_dependencies(&pkg_id, &chain, &nodes, &packages, &mut queue);
    }
    receipt.sort();
    Ok(receipt)
}

/// Indexed `packages` and `resolve.nodes` tables from `cargo metadata`.
type MetadataIndex<'a> = (BTreeMap<String, &'a Value>, BTreeMap<String, &'a Value>);

/// Index `packages` and `resolve.nodes` by package ID.
fn index_metadata_graph(graph: &Value) -> Result<MetadataIndex<'_>, ReplayError> {
    let packages_arr = graph
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| ReplayError::new("cargo metadata missing packages array"))?;
    let mut packages = BTreeMap::new();
    for pkg in packages_arr {
        let id = pkg
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| ReplayError::new("cargo metadata package missing id"))?;
        let _prev: Option<&Value> = packages.insert(id.to_owned(), pkg);
    }
    let nodes_arr = graph
        .get("resolve")
        .and_then(|res| res.get("nodes"))
        .and_then(Value::as_array)
        .ok_or_else(|| ReplayError::new("cargo metadata missing resolve.nodes"))?;
    let mut nodes = BTreeMap::new();
    for node in nodes_arr {
        let id = node
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| ReplayError::new("cargo metadata resolve node missing id"))?;
        let _prev: Option<&Value> = nodes.insert(id.to_owned(), node);
    }
    Ok((packages, nodes))
}

/// Find workspace members rooted under `tools/` and register their global package paths.
fn discover_global_roots(
    graph: &Value,
    packages: &BTreeMap<String, &Value>,
    canonical_root: &Path,
    canonical_tools: &Path,
    initial_global_packages: &BTreeMap<String, PathBuf>,
) -> Result<(Vec<String>, BTreeMap<String, PathBuf>), ReplayError> {
    let members = graph
        .get("workspace_members")
        .and_then(Value::as_array)
        .ok_or_else(|| ReplayError::new("cargo metadata missing workspace_members"))?;
    let mut global_packages = initial_global_packages.clone();
    let mut roots = Vec::new();
    for member_val in members {
        let Some(pkg_id) = member_val.as_str() else {
            continue;
        };
        let pkg = packages
            .get(pkg_id)
            .ok_or_else(|| ReplayError::new(format!("missing workspace member {pkg_id}")))?;
        let manifest_str = pkg
            .get("manifest_path")
            .and_then(Value::as_str)
            .ok_or_else(|| ReplayError::new(format!("member {pkg_id} missing manifest_path")))?;
        let resolved = fs::canonicalize(manifest_str).map_err(|error| {
            ReplayError::new(format!("failed to canonicalize {manifest_str}: {error}"))
        })?;
        if resolved.starts_with(canonical_tools) {
            let name = pkg
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| ReplayError::new(format!("member {pkg_id} missing name")))?;
            let rel = resolved
                .strip_prefix(canonical_root)
                .map_err(|error| ReplayError::new(format!("failed to relativize path: {error}")))?;
            drop(global_packages.insert(name.to_owned(), rel.to_path_buf()));
            roots.push(pkg_id.to_owned());
        }
    }
    if roots.is_empty() {
        return Err(ReplayError::new(
            "Cargo metadata found no global tool package",
        ));
    }
    roots.sort();
    Ok((roots, global_packages))
}

/// Push all resolved dependency edges for `pkg_id` onto the BFS queue.
fn enqueue_dependencies(
    pkg_id: &str,
    chain: &str,
    nodes: &BTreeMap<String, &Value>,
    packages: &BTreeMap<String, &Value>,
    queue: &mut VecDeque<(String, String)>,
) {
    if let Some(node) = nodes.get(pkg_id)
        && let Some(deps) = node.get("deps").and_then(Value::as_array)
    {
        for edge in deps {
            let Some(dep_pkg_id) = edge.get("pkg").and_then(Value::as_str) else {
                continue;
            };
            let edge_name = edge.get("name").and_then(Value::as_str).unwrap_or("?");
            let dep_pkg_name = packages
                .get(dep_pkg_id)
                .and_then(|dep| dep.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("?");
            let kinds = format_dep_kinds(edge);
            queue.push_back((
                dep_pkg_id.to_owned(),
                format!("{chain} -> {edge_name} [{kinds}] ({dep_pkg_name})"),
            ));
        }
    }
}

/// Format Cargo `dep_kinds` entries for diagnostic dependency chains.
fn format_dep_kinds(edge: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(kinds) = edge.get("dep_kinds").and_then(Value::as_array) {
        for entry in kinds {
            let kind = entry
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("normal");
            let target = entry.get("target").and_then(Value::as_str).unwrap_or("*");
            parts.push(format!("{kind} {target}"));
        }
    }
    parts.join(", ")
}

/// Read `(name, version, source) -> checksum` entries from a `Cargo.lock` file.
fn read_lock_checksums(lock_path: &Path) -> Result<LockChecksums, ReplayError> {
    let raw = fs::read_to_string(lock_path).map_err(|error| {
        ReplayError::new(format!("failed to read {}: {error}", lock_path.display()))
    })?;
    let table: toml::Table = toml::from_str(&raw).map_err(|error| {
        ReplayError::new(format!("failed to parse {}: {error}", lock_path.display()))
    })?;
    let mut checksums = BTreeMap::new();
    if let Some(pkgs) = table.get("package").and_then(toml::Value::as_array) {
        for entry in pkgs {
            let Some(tbl) = entry.as_table() else {
                continue;
            };
            let Some(name) = tbl.get("name").and_then(toml::Value::as_str) else {
                continue;
            };
            let Some(version) = tbl.get("version").and_then(toml::Value::as_str) else {
                continue;
            };
            let source = tbl
                .get("source")
                .and_then(toml::Value::as_str)
                .map(ToOwned::to_owned);
            if let Some(checksum) = tbl.get("checksum").and_then(toml::Value::as_str) {
                drop(checksums.insert(
                    (name.to_owned(), version.to_owned(), source),
                    checksum.to_owned(),
                ));
            }
        }
    }
    Ok(checksums)
}

/// Verify one package node's source provenance (local path, crates.io checksum & product check, or pinned Git remote).
fn check_source(
    canonical_root: &Path,
    canonical_tools: &Path,
    pkg: &Value,
    checksums: &LockChecksums,
    products: &BTreeMap<String, String>,
    global_packages: &BTreeMap<String, PathBuf>,
) -> Result<String, ReplayError> {
    let name = pkg
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| ReplayError::new("package missing name"))?;
    let version = pkg
        .get("version")
        .and_then(Value::as_str)
        .ok_or_else(|| ReplayError::new(format!("package {name} missing version")))?;
    let manifest_str = pkg
        .get("manifest_path")
        .and_then(Value::as_str)
        .ok_or_else(|| ReplayError::new(format!("package {name} missing manifest_path")))?;
    let manifest = fs::canonicalize(manifest_str).map_err(|error| {
        ReplayError::new(format!("failed to canonicalize {manifest_str}: {error}"))
    })?;
    let source = pkg.get("source").and_then(Value::as_str);

    let Some(source_str) = source else {
        if !manifest.starts_with(canonical_tools) {
            return Err(ReplayError::new(format!(
                "local package resolves outside tools: {}",
                manifest.display()
            )));
        }
        let rel = manifest
            .strip_prefix(canonical_root)
            .map_err(|error| ReplayError::new(format!("failed to relativize path: {error}")))?;
        return Ok(rel.display().to_string());
    };

    if source_str == CRATES_IO {
        if let Some(origin) = products
            .get(name)
            .cloned()
            .or_else(|| archive_product(canonical_root, &manifest, name))
        {
            return Err(ReplayError::new(format!(
                "crates.io product {name} ({origin})"
            )));
        }
        let key = (
            name.to_owned(),
            version.to_owned(),
            Some(source_str.to_owned()),
        );
        let Some(checksum) = checksums.get(&key) else {
            return Err(ReplayError::new(format!(
                "no locked checksum for {name} {version} from {source_str}"
            )));
        };
        if !is_hex_len(checksum, 64) {
            return Err(ReplayError::new(format!(
                "no locked checksum for {name} {version} from {source_str}"
            )));
        }
        if let Some(hint) = pkg.get("repository").and_then(Value::as_str)
            && !global_packages.contains_key(name)
            && let Ok(declared_repo) = normalize_git_url(hint)
            && FIRST_PARTY_GIT.contains(&declared_repo.as_str())
        {
            return Err(ReplayError::new(format!(
                "unregistered first-party provenance hint for {name}: {hint}"
            )));
        }
        return Ok(format!("{source_str} sha256={checksum}"));
    }

    if source_str.starts_with("git+") {
        let remote = normalize_git_url(source_str)?;
        let revision = source_str.split_once('#').map_or("", |(_, frag)| frag);
        if !is_hex_len(revision, 40) {
            return Err(ReplayError::new(format!(
                "unlocked Git revision for {name}: {source_str}"
            )));
        }
        if FIRST_PARTY_GIT.contains(&remote.as_str()) {
            let parent = manifest.parent().unwrap_or(canonical_root);
            let checkout_raw = git_stdout(parent, &["rev-parse", "--show-toplevel"])?;
            let checkout = fs::canonicalize(checkout_raw.trim()).map_err(|error| {
                ReplayError::new(format!("failed to canonicalize git checkout: {error}"))
            })?;
            let package_path = manifest.strip_prefix(&checkout).map_err(|error| {
                ReplayError::new(format!("git package outside checkout: {error}"))
            })?;
            if !package_path.starts_with("tools")
                || global_packages.get(name).map(PathBuf::as_path) != Some(package_path)
            {
                return Err(ReplayError::new(format!(
                    "Git product or unregistered global package {name} at {remote}/{}",
                    package_path.display()
                )));
            }
        } else if !EXTERNAL_GIT.contains(&remote.as_str()) {
            return Err(ReplayError::new(format!(
                "unregistered Git source {remote} for {name}"
            )));
        } else {
            // Approved external Git remote pinned to a 40-char commit hash.
        }
        return Ok(format!("{remote} git={revision}"));
    }

    Err(ReplayError::new(format!(
        "unregistered package source {source_str} for {name}"
    )))
}

/// Attribute an archived crates.io package to a product location proven by this repository's git history.
fn archive_product(root: &Path, manifest: &Path, name: &str) -> Option<String> {
    let stamp_path = manifest.with_file_name(".cargo_vcs_info.json");
    if !stamp_path.is_file() {
        return None;
    }
    let raw = fs::read_to_string(&stamp_path).ok()?;
    let info: Value = serde_json::from_str(&raw).ok()?;
    let revision = info
        .get("git")
        .and_then(|git| git.get("sha1"))
        .and_then(Value::as_str)?;
    if !is_hex_len(revision, 40) {
        return None;
    }
    let rel_dir = info
        .get("path_in_vcs")
        .and_then(Value::as_str)
        .unwrap_or("");
    let path = Path::new(rel_dir).join("Cargo.toml");
    if path.is_absolute()
        || path
            .components()
            .any(|comp| matches!(comp, Component::ParentDir))
        || !(path.starts_with("crates") || path.starts_with("projects"))
    {
        return None;
    }
    let spec = format!("{revision}:{}", path.to_string_lossy().replace('\\', "/"));
    let output = Command::new("git")
        .args(["show", &spec])
        .current_dir(root)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let manifest_text = String::from_utf8(output.stdout).ok()?;
    let parsed: toml::Table = toml::from_str(&manifest_text).ok()?;
    let pkg_name = parsed
        .get("package")
        .and_then(toml::Value::as_table)
        .and_then(|tbl| tbl.get("name"))
        .and_then(toml::Value::as_str)?;
    (pkg_name == name).then_some(spec)
}

/// Validate that every `git = "..."` dependency in `manifest_path` explicitly pins a 40-char hex `rev`
/// and never uses mutable `branch` or `tag` selectors.
///
/// # Errors
///
/// Returns [`ReplayError`] if any Git dependency omits a 40-char `rev` or declares `branch`/`tag`.
pub fn check_manifest_git_pins(manifest_path: &Path) -> Result<(), ReplayError> {
    let raw = fs::read_to_string(manifest_path).map_err(|error| {
        ReplayError::new(format!(
            "failed to read {}: {error}",
            manifest_path.display()
        ))
    })?;
    let table: toml::Table = toml::from_str(&raw).map_err(|error| {
        ReplayError::new(format!(
            "failed to parse {}: {error}",
            manifest_path.display()
        ))
    })?;
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = table.get(section).and_then(toml::Value::as_table) {
            check_dep_table_git_pins(manifest_path, deps)?;
        }
    }
    if let Some(workspace_deps) = table
        .get("workspace")
        .and_then(toml::Value::as_table)
        .and_then(|ws| ws.get("dependencies"))
        .and_then(toml::Value::as_table)
    {
        check_dep_table_git_pins(manifest_path, workspace_deps)?;
    }
    if let Some(targets) = table.get("target").and_then(toml::Value::as_table) {
        for target_cfg in targets.values() {
            if let Some(target_tbl) = target_cfg.as_table() {
                for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                    if let Some(deps) = target_tbl.get(section).and_then(toml::Value::as_table) {
                        check_dep_table_git_pins(manifest_path, deps)?;
                    }
                }
            }
        }
    }
    if let Some(patches) = table.get("patch").and_then(toml::Value::as_table) {
        for patch_source in patches.values() {
            if let Some(deps) = patch_source.as_table() {
                check_dep_table_git_pins(manifest_path, deps)?;
            }
        }
    }
    Ok(())
}

/// Validate Git dependency pins on both a tool member manifest and its enclosing workspace root `Cargo.toml`.
///
/// # Errors
///
/// Returns [`ReplayError`] if either manifest declares an unpinned or mutable Git dependency.
pub fn check_workspace_git_pins(ws_root: &Path, member_manifest: &Path) -> Result<(), ReplayError> {
    check_manifest_git_pins(member_manifest)?;
    let ws_manifest = ws_root.join("Cargo.toml");
    if ws_manifest.is_file() && ws_manifest != member_manifest {
        check_manifest_git_pins(&ws_manifest)?;
    }
    Ok(())
}

/// Inspect one dependency table for unpinned or mutable Git specifications.
fn check_dep_table_git_pins(manifest_path: &Path, deps: &toml::Table) -> Result<(), ReplayError> {
    for (dep_name, spec) in deps {
        let Some(tbl) = spec.as_table() else {
            continue;
        };
        if !tbl.contains_key("git") {
            continue;
        }
        if tbl.contains_key("branch") || tbl.contains_key("tag") {
            return Err(ReplayError::new(format!(
                "{}: Git dependency `{dep_name}` must pin a 40-char `rev`, not `branch` or `tag`",
                manifest_path.display()
            )));
        }
        let rev = tbl
            .get("rev")
            .and_then(toml::Value::as_str)
            .unwrap_or_default();
        if !is_hex_len(rev, 40) {
            return Err(ReplayError::new(format!(
                "{}: Git dependency `{dep_name}` must declare a 40-char hex `rev`",
                manifest_path.display()
            )));
        }
    }
    Ok(())
}

/// Verify that a path under `tools/` does not symlink outside `canonical_tools`.
///
/// # Errors
///
/// Returns [`ReplayError`] if `path` is a symlink that cannot resolve or escapes `canonical_tools`.
pub fn check_tool_symlink(
    canonical_tools: &Path,
    path: &Path,
    display_name: &str,
) -> Result<(), ReplayError> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        let resolved = fs::canonicalize(path).map_err(|error| {
            ReplayError::new(format!(
                "global tool symlink {display_name} cannot resolve: {error}"
            ))
        })?;
        if !resolved.starts_with(canonical_tools) {
            return Err(ReplayError::new(format!(
                "global tool path {display_name} resolves outside tools: {}",
                resolved.display()
            )));
        }
    }
    Ok(())
}

/// Collect all repository-global tool `Cargo.toml` manifests while refusing symlinks escaping `tools/`.
fn tool_manifests(root: &Path) -> Result<Vec<PathBuf>, ReplayError> {
    let output = Command::new("git")
        .args(["ls-files", "-co", "--exclude-standard", "-z", "--", "tools"])
        .current_dir(root)
        .output()
        .map_err(|error| ReplayError::new(format!("failed to run git ls-files: {error}")))?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let canonical_tools = fs::canonicalize(root.join("tools"))
        .map_err(|error| ReplayError::new(format!("failed to canonicalize tools dir: {error}")))?;
    let mut found = BTreeSet::new();
    for raw in output.stdout.split(|&byte| byte == 0) {
        if raw.is_empty() {
            continue;
        }
        let name = String::from_utf8_lossy(raw);
        let path = root.join(name.as_ref());
        check_tool_symlink(&canonical_tools, &path, name.as_ref())?;
        if name == "tools/perf/e2e-gate/runner/Cargo.toml" {
            continue;
        }
        if path.file_name().is_some_and(|file| file == "Cargo.toml") && path.exists() {
            let _inserted: bool = found.insert(path);
        }
    }
    if found.is_empty() {
        return Err(ReplayError::new(
            "no repository-global Cargo manifests found",
        ));
    }
    Ok(found.into_iter().collect())
}

/// Discover published crates.io product package identities from `asymptote.toml` members and historical releases.
fn published_products(root: &Path) -> Result<BTreeMap<String, String>, ReplayError> {
    let mut names: BTreeMap<String, String> = HISTORICAL_PRODUCTS
        .iter()
        .map(|&(pkg, origin)| (pkg.to_owned(), origin.to_owned()))
        .collect();
    let mut manifests = BTreeSet::new();
    let projects_dir = root.join("projects");
    if projects_dir.is_dir() {
        for entry in fs::read_dir(&projects_dir)? {
            let product = entry?.path();
            if !product.is_dir() {
                continue;
            }
            for candidate in [product.join("Cargo.toml"), product.join("tmp/Cargo.toml")] {
                if candidate.is_file() {
                    let _inserted: bool = manifests.insert(candidate);
                }
            }
            let product_tools = product.join("tools");
            if product_tools.is_dir() {
                for tool_entry in fs::read_dir(&product_tools)? {
                    let candidate = tool_entry?.path().join("Cargo.toml");
                    if candidate.is_file() {
                        let _inserted: bool = manifests.insert(candidate);
                    }
                }
            }
        }
    }
    for manifest in manifests {
        let release_plz = manifest.with_file_name("release-plz.toml");
        if release_plz.is_file() {
            let raw = fs::read_to_string(&release_plz)?;
            let parsed: toml::Table = toml::from_str(&raw).map_err(|error| {
                ReplayError::new(format!(
                    "failed to parse {}: {error}",
                    release_plz.display()
                ))
            })?;
            let rel = release_plz
                .strip_prefix(root)
                .unwrap_or(&release_plz)
                .display()
                .to_string();
            if let Some(entries) = parsed.get("package").and_then(toml::Value::as_array) {
                for entry in entries {
                    if let Some(pkg_name) = entry.get("name").and_then(toml::Value::as_str) {
                        drop(names.insert(pkg_name.to_owned(), rel.clone()));
                    }
                }
            }
        }
        let graph = cargo_metadata(root, &manifest, true)?;
        let member_set: BTreeSet<&str> = graph
            .get("workspace_members")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if let Some(packages) = graph.get("packages").and_then(Value::as_array) {
            for pkg in packages {
                let Some(pkg_id) = pkg.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if !member_set.contains(pkg_id) {
                    continue;
                }
                let publishable = match pkg.get("publish") {
                    None | Some(Value::Null) => true,
                    Some(Value::Array(registries)) => registries
                        .iter()
                        .any(|reg| reg.as_str() == Some("crates-io")),
                    _ => false,
                };
                if !publishable {
                    continue;
                }
                if let (Some(pkg_name), Some(manifest_path)) = (
                    pkg.get("name").and_then(Value::as_str),
                    pkg.get("manifest_path").and_then(Value::as_str),
                ) {
                    let rel = Path::new(manifest_path)
                        .strip_prefix(root)
                        .unwrap_or_else(|_| Path::new(manifest_path))
                        .display()
                        .to_string();
                    drop(names.insert(pkg_name.to_owned(), rel));
                }
            }
        }
    }
    Ok(names)
}

/// Run `cargo metadata --locked --offline --all-features --format-version 1`.
fn cargo_metadata(root: &Path, manifest: &Path, members_only: bool) -> Result<Value, ReplayError> {
    let manifest_str = manifest.to_string_lossy();
    let mut args = vec![
        "metadata",
        "--locked",
        "--offline",
        "--all-features",
        "--format-version",
        "1",
        "--manifest-path",
        manifest_str.as_ref(),
    ];
    if members_only {
        args.push("--no-deps");
    }
    let output = Command::new("cargo")
        .args(&args)
        .current_dir(root)
        .output()
        .map_err(|error| ReplayError::new(format!("failed to run cargo metadata: {error}")))?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "cargo metadata failed for {}: {}",
            manifest.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| ReplayError::new(format!("invalid cargo metadata JSON: {error}")))
}

/// Run the full repository-global tool dependency audit (`ryo-replay tool-deps [--fetch]`).
///
/// # Errors
///
/// Returns [`ReplayError`] if any global tool workspace violates source, checksum, symlink, or config rules.
pub fn run_tool_deps(root: &Path, fetch: bool) -> Result<(), ReplayError> {
    let canonical_root = fs::canonicalize(root)?;
    let canonical_tools = fs::canonicalize(root.join("tools"))?;
    let products = published_products(&canonical_root)?;
    let mut workspaces: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut global_packages: BTreeMap<String, PathBuf> = BTreeMap::new();

    for manifest in tool_manifests(&canonical_root)? {
        check_configuration(&canonical_root, &manifest)?;
        check_manifest_git_pins(&manifest)?;
        let inventory = cargo_metadata(&canonical_root, &manifest, true)?;
        let ws_root = inventory
            .get("workspace_root")
            .and_then(Value::as_str)
            .ok_or_else(|| ReplayError::new("cargo metadata missing workspace_root"))?
            .to_owned();
        if let std::collections::btree_map::Entry::Vacant(slot) = workspaces.entry(ws_root) {
            let _inserted: &mut PathBuf = slot.insert(manifest.clone());
        }
        if let Some(packages) = inventory.get("packages").and_then(Value::as_array) {
            for pkg in packages {
                let Some(name) = pkg.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let Some(manifest_str) = pkg.get("manifest_path").and_then(Value::as_str) else {
                    continue;
                };
                let resolved = fs::canonicalize(manifest_str)?;
                if resolved.starts_with(&canonical_tools)
                    && let Ok(rel) = resolved.strip_prefix(&canonical_root)
                {
                    drop(global_packages.insert(name.to_owned(), rel.to_path_buf()));
                }
            }
        }
    }

    let mut stdout_handle = io::stdout();
    for (ws_root, manifest) in &workspaces {
        check_workspace_git_pins(Path::new(ws_root), manifest)?;
        if fetch {
            let status = Command::new("cargo")
                .args(["fetch", "--locked", "--manifest-path"])
                .arg(manifest)
                .current_dir(&canonical_root)
                .status()
                .map_err(|error| ReplayError::new(format!("failed to run cargo fetch: {error}")))?;
            if !status.success() {
                return Err(ReplayError::new(format!(
                    "cargo fetch failed for {}",
                    manifest.display()
                )));
            }
        }
        let graph = cargo_metadata(&canonical_root, manifest, false)?;
        let rel_manifest = manifest
            .strip_prefix(&canonical_root)
            .unwrap_or(manifest)
            .display();
        for line in validate_graph(&canonical_root, &graph, &products, &global_packages)? {
            drop(writeln!(stdout_handle, "{rel_manifest}: {line}"));
        }
    }
    Ok(())
}

/// Check whether `value` is a lowercase hexadecimal string of exact length `expected`.
fn is_hex_len(value: &str, expected: usize) -> bool {
    value.len() == expected
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Run a `git` command and return UTF-8 stdout.
fn git_stdout(cwd: &Path, args: &[&str]) -> Result<String, ReplayError> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|error| ReplayError::new(format!("failed to run git: {error}")))?;
    if !output.status.success() {
        return Err(ReplayError::new(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| ReplayError::new(format!("git output not UTF-8: {error}")))
}
