//! Pure-Rust native Ruff delta oracle generator for the E2E parity gate.

use super::oxlint::OracleFindingRef;
use super::{
    MAX_GATE_FILE_BYTES, MAX_SCRATCH_BYTES, MAX_SCRATCH_LINES, format_error, read_bounded_string,
    sha256_file_hex, which_binary,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::process::Command;

// ---------------------------------------------------------------------------
// Pure-Rust native Ruff delta oracle (replaces tools/perf/e2e-gate/ruff_oracle.py)
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(super) fn compute_line_starts(data: &[u8]) -> Vec<usize> {
    let mut starts = vec![if data.starts_with(b"\xef\xbb\xbf") {
        3
    } else {
        0
    }];
    let mut idx = 0_usize;
    while idx < data.len() {
        if data[idx] == b'\r' {
            if idx + 1 < data.len() && data[idx + 1] == b'\n' {
                idx += 2;
            } else {
                idx += 1;
            }
            starts.push(idx);
        } else if data[idx] == b'\n' {
            idx += 1;
            starts.push(idx);
        } else {
            idx += 1;
        }
    }
    starts
}

enum RuffOffsetError {
    ZeroRow,
    RowOutOfRange(usize),
    InvalidUtf8(std::str::Utf8Error),
}

fn ruff_byte_offset_raw(
    data: &[u8],
    starts: &[usize],
    row: usize,
    column: usize,
) -> Result<usize, RuffOffsetError> {
    let Some(row_idx) = row.checked_sub(1) else {
        return Err(RuffOffsetError::ZeroRow);
    };
    let Some(&start) = starts.get(row_idx) else {
        return Err(RuffOffsetError::RowOutOfRange(row));
    };
    let end = if row_idx + 1 < starts.len() {
        starts[row_idx + 1]
    } else {
        data.len()
    };
    let line = std::str::from_utf8(&data[start..end]).map_err(RuffOffsetError::InvalidUtf8)?;
    let char_count = column.saturating_sub(1);
    let byte_delta = line
        .char_indices()
        .nth(char_count)
        .map_or(line.len(), |(byte_idx, _)| byte_idx);
    Ok(start + byte_delta)
}

#[cfg(test)]
pub(super) fn ruff_byte_offset(
    data: &[u8],
    starts: &[usize],
    row: usize,
    column: usize,
) -> Result<usize, String> {
    ruff_byte_offset_raw(data, starts, row, column).map_err(|err| match err {
        RuffOffsetError::ZeroRow => String::from("ruff row must be >= 1"),
        RuffOffsetError::RowOutOfRange(r) => {
            format_error(format_args!("ruff row {r} out of range"))
        }
        RuffOffsetError::InvalidUtf8(e) => {
            format_error(format_args!("non-UTF-8 Python source line: {e}"))
        }
    })
}

struct RuffFindingsCollector {
    data_buf: Vec<u8>,
    starts_buf: Vec<usize>,
    json_buf: Vec<u8>,
    err_buf: String,
    findings: BTreeMap<String, usize>,
}

impl RuffFindingsCollector {
    fn new() -> Self {
        Self {
            data_buf: Vec::with_capacity(64 * 1024),
            starts_buf: Vec::with_capacity(2048),
            json_buf: Vec::with_capacity(256),
            err_buf: String::with_capacity(128),
            findings: BTreeMap::new(),
        }
    }

    pub(crate) fn process_file(
        &mut self,
        root: &Path,
        filename: &str,
        records: &[&serde_json::Value],
    ) -> Result<(), String> {
        let path = Path::new(filename);
        let relative = match path.strip_prefix(root) {
            Ok(rel) => rel.to_string_lossy(),
            Err(err) => {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "ruff file {filename} outside {}: {err}",
                    root.display()
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            }
        };
        self.data_buf.clear();
        if self.data_buf.capacity() > MAX_SCRATCH_BYTES {
            self.data_buf.shrink_to(MAX_SCRATCH_BYTES);
        }
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(err) => {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "failed to read {}: {err}",
                    path.display()
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            }
        };
        if let Err(err) = file
            .take(MAX_GATE_FILE_BYTES + 1)
            .read_to_end(&mut self.data_buf)
        {
            self.err_buf.clear();
            if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            }
            write!(
                &mut self.err_buf,
                "failed to read {}: {err}",
                path.display()
            )
            .unwrap_or(());
            return Err(std::mem::take(&mut self.err_buf));
        }
        if self.data_buf.len() as u64 > MAX_GATE_FILE_BYTES {
            self.err_buf.clear();
            if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            }
            write!(
                &mut self.err_buf,
                "file {} exceeds {} byte cap",
                path.display(),
                MAX_GATE_FILE_BYTES
            )
            .unwrap_or(());
            return Err(std::mem::take(&mut self.err_buf));
        }
        self.starts_buf.clear();
        if self.starts_buf.capacity() > MAX_SCRATCH_LINES {
            self.starts_buf.shrink_to(MAX_SCRATCH_LINES);
        }
        self.starts_buf
            .push(if self.data_buf.starts_with(b"\xef\xbb\xbf") {
                3
            } else {
                0
            });
        let mut idx = 0_usize;
        while idx < self.data_buf.len() {
            if self.data_buf[idx] == b'\r' {
                if idx + 1 < self.data_buf.len() && self.data_buf[idx + 1] == b'\n' {
                    idx += 2;
                } else {
                    idx += 1;
                }
                self.starts_buf.push(idx);
            } else if self.data_buf[idx] == b'\n' {
                idx += 1;
                self.starts_buf.push(idx);
            } else {
                idx += 1;
            }
        }
        for &diag in records {
            let Some(code) = diag.get("code").and_then(serde_json::Value::as_str) else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(&mut self.err_buf, "ruff diagnostic missing code: {diag}").unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let Some(loc) = diag.get("location") else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "ruff diagnostic missing location: {diag}"
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let Some(end_loc) = diag.get("end_location") else {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(
                    &mut self.err_buf,
                    "ruff diagnostic missing end_location: {diag}"
                )
                .unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            };
            let start = match ruff_byte_offset_raw(
                &self.data_buf,
                &self.starts_buf,
                loc["row"].as_u64().unwrap_or(0) as usize,
                loc["column"].as_u64().unwrap_or(0) as usize,
            ) {
                Ok(off) => off,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    match err {
                        RuffOffsetError::ZeroRow => {
                            self.err_buf.push_str("ruff row must be >= 1");
                        }
                        RuffOffsetError::RowOutOfRange(r) => {
                            write!(&mut self.err_buf, "ruff row {r} out of range").unwrap_or(());
                        }
                        RuffOffsetError::InvalidUtf8(e) => {
                            write!(&mut self.err_buf, "non-UTF-8 Python source line: {e}")
                                .unwrap_or(());
                        }
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let end = match ruff_byte_offset_raw(
                &self.data_buf,
                &self.starts_buf,
                end_loc["row"].as_u64().unwrap_or(0) as usize,
                end_loc["column"].as_u64().unwrap_or(0) as usize,
            ) {
                Ok(off) => off,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    match err {
                        RuffOffsetError::ZeroRow => {
                            self.err_buf.push_str("ruff row must be >= 1");
                        }
                        RuffOffsetError::RowOutOfRange(r) => {
                            write!(&mut self.err_buf, "ruff row {r} out of range").unwrap_or(());
                        }
                        RuffOffsetError::InvalidUtf8(e) => {
                            write!(&mut self.err_buf, "non-UTF-8 Python source line: {e}")
                                .unwrap_or(());
                        }
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let row = OracleFindingRef {
                rule: code,
                file: relative.as_ref(),
                start,
                end,
            };
            self.json_buf.clear();
            if self.json_buf.capacity() > MAX_SCRATCH_BYTES {
                self.json_buf.shrink_to(MAX_SCRATCH_BYTES);
            }
            if let Err(err) = serde_json::to_writer(&mut self.json_buf, &row) {
                self.err_buf.clear();
                if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                }
                write!(&mut self.err_buf, "{err}").unwrap_or(());
                return Err(std::mem::take(&mut self.err_buf));
            }
            let line_str = match std::str::from_utf8(&self.json_buf) {
                Ok(s) => s,
                Err(err) => {
                    self.err_buf.clear();
                    if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    }
                    write!(&mut self.err_buf, "{err}").unwrap_or(());
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            if let Some(count) = self.findings.get_mut(line_str) {
                *count += 1;
            } else {
                match String::from_utf8(std::mem::take(&mut self.json_buf)) {
                    Ok(owned_line) => {
                        self.findings.insert(owned_line, 1);
                    }
                    Err(err) => {
                        self.err_buf.clear();
                        if self.err_buf.capacity() > MAX_SCRATCH_BYTES {
                            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                        }
                        write!(&mut self.err_buf, "{err}").unwrap_or(());
                        return Err(std::mem::take(&mut self.err_buf));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn native_ruff_findings(
    binary: &Path,
    root: &Path,
    file_list: &Path,
    rules: &BTreeSet<String>,
    target: &str,
) -> Result<BTreeMap<String, usize>, String> {
    let select: Vec<&str> = rules.iter().map(String::as_str).collect();
    let resolved_list = file_list
        .canonicalize()
        .unwrap_or_else(|_| file_list.to_path_buf());
    let mut at_list = String::with_capacity(64);
    write!(&mut at_list, "@{}", resolved_list.display()).unwrap_or(());
    let proc_out = Command::new(binary)
        .args([
            "check",
            "--isolated",
            "--no-cache",
            "--output-format",
            "json",
            "--target-version",
            target,
            "--select",
            &select.join(","),
            "--",
            &at_list,
        ])
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("failed to run ruff: {err}")))?;
    let rc = proc_out.status.code().unwrap_or(2);
    if rc != 0 && rc != 1 {
        return Err(format_error(format_args!(
            "Ruff failed ({rc}): {}",
            String::from_utf8_lossy(&proc_out.stderr)
        )));
    }
    let diagnostics: Vec<serde_json::Value> = serde_json::from_slice(&proc_out.stdout)
        .map_err(|err| format_error(format_args!("invalid Ruff JSON output: {err}")))?;

    let mut by_file: BTreeMap<&str, Vec<&serde_json::Value>> = BTreeMap::new();
    for diag in &diagnostics {
        if let Some(filename) = diag.get("filename").and_then(serde_json::Value::as_str) {
            by_file.entry(filename).or_default().push(diag);
        }
    }
    let mut collector = RuffFindingsCollector::new();
    for (filename, records) in by_file {
        collector.process_file(root, filename, &records)?;
    }
    Ok(collector.findings)
}

pub(crate) fn counter_subtract<'a>(
    lhs: &'a BTreeMap<String, usize>,
    rhs: &BTreeMap<String, usize>,
) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for (k, &v) in lhs {
        if let Some(&r) = rhs.get(k) {
            if v > r {
                out.insert(k.as_str(), v - r);
            }
        } else if v > 0 {
            out.insert(k.as_str(), v);
        }
    }
    out
}

pub(crate) fn counter_subtract_borrowed<'a>(
    lhs: &BTreeMap<&'a str, usize>,
    rhs: &BTreeMap<&str, usize>,
) -> BTreeMap<&'a str, usize> {
    let mut out = BTreeMap::new();
    for (&k, &v) in lhs {
        if let Some(&r) = rhs.get(k) {
            if v > r {
                out.insert(k, v - r);
            }
        } else if v > 0 {
            out.insert(k, v);
        }
    }
    out
}

struct OracleWriter {
    out: BufWriter<fs::File>,
}

impl OracleWriter {
    fn new(file: fs::File) -> Self {
        Self {
            out: BufWriter::new(file),
        }
    }

    pub(crate) fn write_repeated(&mut self, line: &str, count: usize) -> std::io::Result<()> {
        for _ in 0..count {
            writeln!(self.out, "{line}")?;
        }
        Ok(())
    }

    pub(crate) fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

/// Inputs for expanding an adjudicated Ruff oracle via native Ruff selection delta.
pub(crate) struct RuffOracleInputs<'a> {
    pub(super) pack: &'a Path,
    pub(super) request_path: &'a Path,
    pub(super) root: &'a Path,
    pub(super) file_list: &'a Path,
    pub(super) legacy_path: &'a Path,
    pub(super) output: &'a Path,
    pub(super) dedup: bool,
}

pub(crate) fn extend_ruff_oracle_with<F>(
    inputs: &RuffOracleInputs<'_>,
    binary: &Path,
    mut native_fn: F,
) -> Result<usize, String>
where
    F: FnMut(
        &Path,
        &Path,
        &Path,
        &BTreeSet<String>,
        &str,
    ) -> Result<BTreeMap<String, usize>, String>,
{
    let RuffOracleInputs {
        pack,
        request_path,
        root,
        file_list,
        legacy_path,
        output,
        dedup,
    } = *inputs;
    let manifest_raw = read_bounded_string(&pack.join("benchmark.toml")).map_err(|err| {
        format_error(format_args!(
            "failed to read {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let manifest: toml::Table = toml::from_str(&manifest_raw).map_err(|err| {
        format_error(format_args!(
            "invalid {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let expected_shas: Vec<&str> = manifest
        .get("sha256")
        .and_then(toml::Value::as_array)
        .map(|arr| arr.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    let version = manifest
        .get("version")
        .and_then(toml::Value::as_str)
        .unwrap_or("unknown");
    let actual_sha = sha256_file_hex(binary)?;
    if !expected_shas.iter().any(|sha| *sha == actual_sha) {
        return Err(format_error(format_args!(
            "Install the Ruff {version} binary pinned by {}/benchmark.toml",
            pack.display()
        )));
    }

    let request_raw = read_bounded_string(request_path)?;
    let request: serde_json::Value = serde_json::from_str(&request_raw).map_err(|err| {
        format_error(format_args!(
            "invalid JSON in {}: {err}",
            request_path.display()
        ))
    })?;
    let target = request
        .get("parser_configuration")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("python-target=3.10")
        .strip_prefix("python-target=")
        .unwrap_or("3.10")
        .replace('.', "");

    let mut full = BTreeSet::new();
    if let Some(arr) = manifest.get("defaults").and_then(toml::Value::as_array) {
        full.extend(
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned),
        );
    }
    if let Some(arr) = manifest
        .get("supporting-rules")
        .and_then(toml::Value::as_array)
    {
        full.extend(
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned),
        );
    }
    let mut discovered = BTreeSet::new();
    let rules_dir = pack.join("rules");
    if let Ok(entries) = fs::read_dir(&rules_dir) {
        for entry in entries.flatten() {
            let mut query_path = entry.path();
            query_path.push("query.star");
            if query_path.is_file()
                && let Ok(name) = entry.file_name().into_string()
            {
                discovered.insert(name);
            }
        }
    }
    if full != discovered {
        let diff: Vec<&String> = full.symmetric_difference(&discovered).collect();
        return Err(format_error(format_args!(
            "Pack manifest and query files disagree: {diff:?}"
        )));
    }

    let defaults: BTreeSet<String> = request
        .get("selected_rules")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !defaults.is_subset(&full) {
        let missing: Vec<&String> = defaults.difference(&full).collect();
        return Err(format_error(format_args!(
            "Missing corpus rules in pack: {missing:?}"
        )));
    }

    let mut py_target = String::with_capacity(2 + target.len());
    py_target.push_str("py");
    py_target.push_str(&target);
    let mut old_native = native_fn(binary, root, file_list, &defaults, &py_target)?;
    let mut full_native = native_fn(binary, root, file_list, &full, &py_target)?;
    let legacy_raw = read_bounded_string(legacy_path)?;
    let mut archived: BTreeMap<&str, usize> = BTreeMap::new();
    for line in legacy_raw.lines() {
        if !line.trim().is_empty() {
            *archived.entry(line).or_insert(0) += 1;
        }
    }
    if dedup {
        for v in archived.values_mut() {
            *v = 1;
        }
        for v in old_native.values_mut() {
            *v = 1;
        }
        for v in full_native.values_mut() {
            *v = 1;
        }
    }
    let withdrawn = counter_subtract(&old_native, &full_native);
    let added = counter_subtract(&full_native, &old_native);
    let mut expanded = counter_subtract_borrowed(&archived, &withdrawn);
    for (k, v) in added {
        *expanded.entry(k).or_insert(0) += v;
    }
    let out_file = fs::File::create(output).map_err(|err| {
        format_error(format_args!("failed to create {}: {err}", output.display()))
    })?;
    let mut writer = OracleWriter::new(out_file);
    let write_res: std::io::Result<()> = (|| {
        for (&line, &count) in &expanded {
            writer.write_repeated(line, count)?;
        }
        writer.flush()
    })();
    write_res.map_err(|err| format_error(format_args!("failed writing expanded oracle: {err}")))?;
    Ok(archived.values().sum())
}

pub(crate) fn extend_ruff_oracle(inputs: &RuffOracleInputs<'_>) -> Result<usize, String> {
    let binary = which_binary("ruff").ok_or_else(|| {
        format_error(format_args!(
            "Install the Ruff binary pinned by {}/benchmark.toml",
            inputs.pack.display()
        ))
    })?;
    extend_ruff_oracle_with(inputs, &binary, native_ruff_findings)
}
