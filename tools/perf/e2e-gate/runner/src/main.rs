use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::AtomicU64;

static ALLOC_TRACKING_USERS: AtomicUsize = AtomicUsize::new(0);
static PROCESS_ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static PROCESS_ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

pub(crate) fn alloc_tracking_enabled() -> bool {
    ALLOC_TRACKING_USERS.load(Ordering::Acquire) > 0
}

pub(crate) fn process_alloc_totals() -> (u64, u64) {
    (
        PROCESS_ALLOC_COUNT.load(Ordering::Acquire),
        PROCESS_ALLOC_BYTES.load(Ordering::Acquire),
    )
}

pub(crate) struct AllocTrackingGuard;

impl AllocTrackingGuard {
    pub(crate) fn enable() -> Self {
        ALLOC_TRACKING_USERS.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for AllocTrackingGuard {
    fn drop(&mut self) {
        ALLOC_TRACKING_USERS.fetch_sub(1, Ordering::AcqRel);
    }
}

struct CountingAlloc<A>(A);

unsafe impl<A: GlobalAlloc> GlobalAlloc for CountingAlloc<A> {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { self.0.alloc(layout) };
        if !ptr.is_null() && ALLOC_TRACKING_USERS.load(Ordering::Relaxed) > 0 {
            let sz = layout.size();
            exclusive::record_thread_alloc(sz);
            PROCESS_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            PROCESS_ALLOC_BYTES.fetch_add(sz as u64, Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { self.0.alloc_zeroed(layout) };
        if !ptr.is_null() && ALLOC_TRACKING_USERS.load(Ordering::Relaxed) > 0 {
            let sz = layout.size();
            exclusive::record_thread_alloc(sz);
            PROCESS_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            PROCESS_ALLOC_BYTES.fetch_add(sz as u64, Ordering::Relaxed);
        }
        ptr
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_ptr = unsafe { self.0.realloc(ptr, layout, new_size) };
        if !new_ptr.is_null() && ALLOC_TRACKING_USERS.load(Ordering::Relaxed) > 0 {
            exclusive::record_thread_alloc(new_size);
            PROCESS_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            PROCESS_ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        new_ptr
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { self.0.dealloc(ptr, layout) }
    }
}

#[cfg(feature = "jemalloc")]
#[global_allocator]
static GLOBAL: CountingAlloc<tikv_jemallocator::Jemalloc> =
    CountingAlloc(tikv_jemallocator::Jemalloc);

#[cfg(not(feature = "jemalloc"))]
#[global_allocator]
static GLOBAL: CountingAlloc<std::alloc::System> = CountingAlloc(std::alloc::System);

mod all_packs;
mod bmf_ratchet;
mod edge_gate;
mod gate;
mod pack_hygiene;
mod spill;
mod tastemaker_p3;
mod torture;
mod torture_suite;

use cpu_time::ProcessTime;
use exclusive::ExclusiveProfiler;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName, outcome_literal,
    point_literal,
};
use ryo_python::settings::PythonTargetVersion;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

pub(crate) fn format_error(args: std::fmt::Arguments<'_>) -> String {
    let mut out = String::with_capacity(96);
    std::fmt::Write::write_fmt(&mut out, args).unwrap_or(());
    out
}

pub(crate) fn hex_digest(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub(crate) fn read_to_string_capped(path: &Path) -> std::io::Result<String> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds maximum allowed size",
        ));
    }
    fs::read_to_string(path)
}

pub(crate) fn read_bytes_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file exceeds maximum allowed size",
        ));
    }
    fs::read(path)
}

#[derive(Clone, Default)]
struct WarmCacheInstruments {
    profiler: Option<ExclusiveProfiler>,
    loaded: Arc<AtomicUsize>,
    created: Arc<AtomicUsize>,
}

#[cfg(test)]
impl WarmCacheInstruments {
    fn counts(&self) -> (usize, usize) {
        (
            self.loaded.load(Ordering::Relaxed),
            self.created.load(Ordering::Relaxed),
        )
    }
}

impl Instruments for WarmCacheInstruments {
    type Start = Option<exclusive::Start>;

    fn enter(&self, point: PointName) -> Self::Start {
        self.profiler.as_ref().map(|profiler| profiler.enter(point))
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if let (Some(profiler), Some(token)) = (&self.profiler, start) {
            profiler.leave(token, counts);
        }
    }

    fn measure_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        match &self.profiler {
            Some(profiler) => profiler.measure_with_counts(point, counts, operation),
            None => operation(),
        }
    }

    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure_leaf_with_counts(point, &[], operation)
    }

    fn measure_leaf_with_counts<T>(
        &self,
        point: PointName,
        counts: &[MeasurementCount],
        operation: impl FnOnce() -> T,
    ) -> T {
        match &self.profiler {
            Some(profiler) => profiler.measure_leaf_with_counts(point, counts, operation),
            None => operation(),
        }
    }

    #[inline]
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        if point == const { point_literal(b"query.warm_cache_load") } {
            if outcome == const { outcome_literal(b"loaded") } {
                self.loaded.fetch_add(1, Ordering::Relaxed);
            } else if outcome == const { outcome_literal(b"created") } {
                self.created.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    #[inline]
    fn now_ns(&self) -> u64 {
        self.profiler.as_ref().map_or(0, ExclusiveProfiler::now_ns)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PackLanguage {
    Typescript,
    Rust,
    Python,
    Tastemaker,
    Go,
    Css,
    Sql,
    Html,
    Markdown,
    Vale,
    Yaml,
    YamlVacuum,
    Json,
    JsonVacuum,
    Toml,
    Bash,
    Haskell,
    Elixir,
}

#[derive(Clone)]
pub(crate) struct PackRequest {
    pub(crate) root: PathBuf,
    pub(crate) files: Vec<String>,
    pub(crate) rules: BTreeMap<String, String>,
    pub(crate) beside: Vec<(String, String)>,
    pub(crate) tastemaker_meta: Option<tastemaker_p3::TastemakerPackMeta>,
}

#[derive(Deserialize, Default)]
struct PackManifest {
    #[serde(rename = "query-modules", default)]
    query_modules: BTreeMap<String, PathBuf>,
}

#[derive(Deserialize)]
pub(crate) struct BenchRequestJson {
    #[serde(default)]
    pub(crate) selected_rules: Vec<String>,
    #[serde(default)]
    pub(crate) parser_configuration: Option<String>,
    #[serde(default)]
    pub(crate) files: Vec<String>,
    #[serde(default)]
    pub(crate) query_modules: Option<BTreeMap<String, PathBuf>>,
}

#[derive(Deserialize)]
struct ExportedBesideFile {
    path: String,
    text: String,
}

#[derive(Deserialize)]
struct ExportedPack {
    #[serde(default)]
    corpus_files: Vec<String>,
    #[serde(default)]
    placed: Vec<tastemaker_p3::ExportedPlacedRow>,
    #[serde(default)]
    beside: Vec<ExportedBesideFile>,
    rules: Vec<tastemaker_p3::ExportedRule>,
}

#[cfg(test)]
#[derive(Serialize, Ord, PartialOrd, Eq, PartialEq)]
struct CanonicalFinding {
    rule: String,
    file: String,
    start: u32,
    end: u32,
}

#[derive(Serialize, Default)]
struct PassSummary {
    #[serde(flatten)]
    stages: BTreeMap<&'static str, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage_alloc_bytes: Option<BTreeMap<&'static str, u64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage_alloc_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage_alloc_bytes_total: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage_alloc_bytes_per_source_byte: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_alloc_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_alloc_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alloc_bytes_per_source_byte: Option<f64>,
    pass_name: String,
    effective_workers: usize,
    rules_loaded: usize,
    files_listed: usize,
    files_selected: usize,
    source_bytes: u64,
    selected_paths_sha256: String,
    live_paths_sha256: String,
    replayed_paths_sha256: String,
    wall_ms: f64,
    cpu_ms: f64,
    wall_mb_per_s: f64,
    cpu_mb_per_s: f64,
    rows_emitted: usize,
    canonical_findings: usize,
    canonical_dedup_findings: usize,
    sha256_unsorted: String,
    sha256_all: String,
    sha256_dedup: String,
    unknowns: usize,
    unread: usize,
    skipped: usize,
    refused_error: Option<String>,
    tally_reads: usize,
    tally_files: usize,
    tally_evaluated: usize,
    cache_replayed: usize,
    tally_productive: usize,
    tally_skipped: usize,
    tally_refused_files: usize,
    tally_refused: usize,
    refused_files: Vec<String>,
    tally_step_runs: usize,
    tally_nodes_made: usize,
    tally_literal_positions: usize,
    tally_certified: usize,
    tally_bound_proofs: usize,
    tally_requirement_programs: usize,
    tally_bulk_screen_files: usize,
    unknown_samples: Vec<String>,
    unread_samples: Vec<String>,
    skipped_by_reason: BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edited_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    incremental_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warm_cache_loaded: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warm_cache_created: Option<usize>,
    proc_wall_s: f64,
    proc_cpu_s: f64,
    peak_rss_mb: f64,
}

#[derive(Serialize)]
struct Workload<'a> {
    files: Vec<&'a str>,
    rules: Vec<String>,
}

impl<'a> Workload<'a> {
    fn from_request(request: &'a PackRequest) -> Self {
        Self {
            files: request.files.iter().map(String::as_str).collect(),
            rules: request.rules.keys().cloned().collect(),
        }
    }
}

pub(crate) struct Cli {
    pub(crate) profile_stages: bool,
    pub(crate) profile_ryoql: bool,
    pub(crate) profile_self_time: Option<PathBuf>,
    pub(crate) print_workload: bool,
    pub(crate) mode: String,
    pub(crate) repo_root: PathBuf,
    pub(crate) subdir: Option<PathBuf>,
    pub(crate) files_list: Option<PathBuf>,
    pub(crate) request_json: Option<PathBuf>,
    pub(crate) pack_dir: Option<PathBuf>,
    pub(crate) python_pack: Option<PathBuf>,
    pub(crate) rust_pack: Option<PathBuf>,
    pub(crate) typescript_pack: Option<PathBuf>,
    pub(crate) tastemaker_pack: Option<PathBuf>,
    pub(crate) subset: Option<String>,
    pub(crate) workers: usize,
    pub(crate) cache_dir: Option<PathBuf>,
    pub(crate) warm_second_pass: bool,
    pub(crate) incremental_edit_one_file: bool,
    pub(crate) incremental_file: Option<String>,
    pub(crate) incremental_scope: String,
    pub(crate) include_ruf100: bool,
    pub(crate) exclude_rules: BTreeSet<String>,
    pub(crate) py_target: String,
    pub(crate) emit_findings_stderr: bool,
    pub(crate) dump_unsorted_jsonl: Option<PathBuf>,
    pub(crate) dump_jsonl: Option<PathBuf>,
    pub(crate) dump_dedup_jsonl: Option<PathBuf>,
}

const DEFAULT_PY_TARGET: &str = "3.10";

fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let mut profile_stages = false;
    let mut profile_ryoql = false;
    let mut profile_self_time = None;
    let mut print_workload = false;
    let mut mode: &str = "";
    let mut repo_root = PathBuf::new();
    let mut subdir = None;
    let mut files_list = None;
    let mut request_json = None;
    let mut pack_dir = None;
    let mut python_pack = None;
    let mut rust_pack = None;
    let mut typescript_pack = None;
    let mut tastemaker_pack = None;
    let mut subset: Option<&str> = None;
    let mut workers = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let mut cache_dir = None;
    let mut warm_second_pass = false;
    let mut incremental_edit_one_file = false;
    let mut incremental_file: Option<&str> = None;
    let mut incremental_scope: &str = "file";
    let mut incremental_scope_set = false;
    let mut include_ruf100 = false;
    let mut raw_exclude_rules: Vec<&str> = Vec::with_capacity(4);
    let mut py_target: &str = DEFAULT_PY_TARGET;
    let mut emit_findings_stderr = false;
    let mut dump_unsorted_jsonl = None;
    let mut dump_jsonl = None;
    let mut dump_dedup_jsonl = None;

    let mut err_buf = String::with_capacity(128);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--profile-stages" => profile_stages = true,
            "--profile-ryoql" => profile_ryoql = true,
            "--print-workload" => print_workload = true,
            "--warm-second-pass" => warm_second_pass = true,
            "--incremental-edit-one-file" => incremental_edit_one_file = true,
            "--include-ruf100" => include_ruf100 = true,
            "--emit-findings" => {
                if let Some(candidate) = args.get(i + 1)
                    && !candidate.starts_with('-')
                {
                    i += 1;
                    dump_jsonl = Some(PathBuf::from(candidate));
                } else {
                    emit_findings_stderr = true;
                }
            }
            "--profile-self-time"
            | "--mode"
            | "--repo-root"
            | "--subdir"
            | "--files-list"
            | "--request-json"
            | "--pack-dir"
            | "--python-pack"
            | "--rust-pack"
            | "--typescript-pack"
            | "--tastemaker-pack"
            | "--subset"
            | "--workers"
            | "--cache-dir"
            | "--incremental-file"
            | "--incremental-scope"
            | "--exclude-rules"
            | "--source-language"
            | "--py-target"
            | "--dump-unsorted-jsonl"
            | "--dump-findings"
            | "--dump-jsonl"
            | "--dump-dedup-jsonl" => {
                i += 1;
                let Some(val) = args.get(i).map(String::as_str) else {
                    err_buf.clear();
                    write!(&mut err_buf, "missing value for {arg}").unwrap_or(());
                    return Err(err_buf);
                };
                match arg {
                    "--profile-self-time" => profile_self_time = Some(PathBuf::from(val)),
                    "--mode" => mode = val,
                    "--repo-root" => repo_root = PathBuf::from(val),
                    "--subdir" => subdir = Some(PathBuf::from(val)),
                    "--files-list" => files_list = Some(PathBuf::from(val)),
                    "--request-json" => request_json = Some(PathBuf::from(val)),
                    "--pack-dir" => pack_dir = Some(PathBuf::from(val)),
                    "--python-pack" => python_pack = Some(PathBuf::from(val)),
                    "--rust-pack" => rust_pack = Some(PathBuf::from(val)),
                    "--typescript-pack" => typescript_pack = Some(PathBuf::from(val)),
                    "--tastemaker-pack" => tastemaker_pack = Some(PathBuf::from(val)),
                    "--subset" => {
                        if val.is_empty() {
                            return Err("empty value for --subset".into());
                        }
                        subset = Some(val);
                    }
                    "--workers" => {
                        workers = if val == "auto" {
                            std::thread::available_parallelism().map_or(1, NonZeroUsize::get)
                        } else {
                            match val.parse() {
                                Ok(n) => n,
                                Err(e) => {
                                    err_buf.clear();
                                    write!(&mut err_buf, "bad workers {val}: {e}").unwrap_or(());
                                    return Err(err_buf);
                                }
                            }
                        };
                    }
                    "--cache-dir" => cache_dir = Some(PathBuf::from(val)),
                    "--incremental-file" => incremental_file = Some(val),
                    "--incremental-scope" => {
                        incremental_scope = val;
                        incremental_scope_set = true;
                    }
                    "--exclude-rules" => raw_exclude_rules.push(val),
                    "--source-language" => {
                        if val.is_empty() {
                            return Err("empty value for --source-language".into());
                        }
                    }
                    "--py-target" => py_target = val,
                    "--dump-unsorted-jsonl" | "--dump-findings" => {
                        dump_unsorted_jsonl = Some(PathBuf::from(val));
                    }
                    "--dump-jsonl" => dump_jsonl = Some(PathBuf::from(val)),
                    "--dump-dedup-jsonl" => dump_dedup_jsonl = Some(PathBuf::from(val)),
                    _ => unreachable!(),
                }
            }
            other => {
                err_buf.clear();
                write!(&mut err_buf, "unknown argument: {other}").unwrap_or(());
                return Err(err_buf);
            }
        }
        i += 1;
    }
    let exclude_rules: BTreeSet<String> = raw_exclude_rules
        .into_iter()
        .flat_map(|raw| raw.split(','))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if print_workload && (profile_stages || profile_self_time.is_some()) {
        return Err(
            "--print-workload conflicts with --profile-stages and --profile-self-time".into(),
        );
    }
    if let Some(ref self_time_path) = profile_self_time {
        for (flag, other) in [
            ("--dump-jsonl", dump_jsonl.as_ref()),
            ("--dump-unsorted-jsonl", dump_unsorted_jsonl.as_ref()),
            ("--dump-dedup-jsonl", dump_dedup_jsonl.as_ref()),
        ] {
            if other == Some(self_time_path) {
                err_buf.clear();
                write!(&mut err_buf, "--profile-self-time cannot match {flag}").unwrap_or(());
                return Err(err_buf);
            }
        }
    }
    if mode.is_empty() {
        return Err(
            "missing --mode (python|rust|typescript|mixed-single|mixed-batch|tastemaker|go|css|sql|html|markdown|vale|yaml|yaml-vacuum|json|json-vacuum|toml|bash|haskell|elixir)".into(),
        );
    }
    if repo_root.as_os_str().is_empty() {
        return Err("missing --repo-root".into());
    }
    if incremental_scope != "file" && incremental_scope != "full" {
        return Err(format_error(format_args!(
            "invalid --incremental-scope `{incremental_scope}` (expected `file` or `full`)"
        )));
    }
    if !incremental_edit_one_file && (incremental_file.is_some() || incremental_scope_set) {
        return Err(
            "--incremental-file and --incremental-scope require --incremental-edit-one-file".into(),
        );
    }
    if let Some(value) = subset {
        if mode != "tastemaker" {
            return Err(format_error(format_args!(
                "--subset `{value}` is only supported in --mode tastemaker"
            )));
        }
        if !matches!(value, "all" | "placed" | "placed-and-cond" | "no-contracts") {
            return Err(format_error(format_args!(
                "invalid --subset `{value}` (expected `all`, `placed`, `placed-and-cond`, or `no-contracts`)"
            )));
        }
    }
    Ok(Cli {
        profile_stages,
        profile_ryoql,
        profile_self_time,
        print_workload,
        mode: String::from(mode),
        repo_root,
        subdir,
        files_list,
        request_json,
        pack_dir,
        python_pack,
        rust_pack,
        typescript_pack,
        tastemaker_pack,
        subset: subset.map(String::from),
        workers,
        cache_dir,
        warm_second_pass,
        incremental_edit_one_file,
        incremental_file: incremental_file.map(String::from),
        incremental_scope: String::from(incremental_scope),
        include_ruf100,
        exclude_rules,
        py_target: String::from(py_target),
        emit_findings_stderr,
        dump_unsorted_jsonl,
        dump_jsonl,
        dump_dedup_jsonl,
    })
}

pub(crate) fn module_paths(
    pack: &Path,
    override_modules: Option<&BTreeMap<String, PathBuf>>,
    fallback_prefix: Option<&str>,
) -> Result<BTreeMap<String, PathBuf>, String> {
    let mut map: BTreeMap<String, PathBuf> = BTreeMap::new();
    let manifest_path = pack.join("benchmark.toml");
    if manifest_path.is_file() {
        let text = read_to_string_capped(&manifest_path)
            .map_err(|e| format_error(format_args!("read {}: {e}", manifest_path.display())))?;
        let manifest: PackManifest = toml::from_str(&text)
            .map_err(|e| format_error(format_args!("parse {}: {e}", manifest_path.display())))?;
        map.extend(manifest.query_modules);
    }
    if let Some(prefix) = fallback_prefix {
        let frag_dir = pack.join("fragments");
        if frag_dir.is_dir() {
            let mut err_buf = String::with_capacity(96);
            let mut key_buf = String::with_capacity(prefix.len() + 32);
            let entries = fs::read_dir(&frag_dir).map_err(|e| e.to_string())?;
            for entry_res in entries {
                let entry = match entry_res {
                    Ok(entry) => entry,
                    Err(e) => {
                        err_buf.clear();
                        write!(&mut err_buf, "{e}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                let path: PathBuf = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("ryoql")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    key_buf.clear();
                    key_buf.push_str(prefix);
                    key_buf.push('/');
                    key_buf.push_str(stem);
                    if !map.contains_key(key_buf.as_str()) {
                        map.insert(
                            std::mem::take(&mut key_buf),
                            PathBuf::from("fragments").join(entry.file_name()),
                        );
                    }
                }
            }
        }
    }
    if let Some(ov) = override_modules {
        map.extend(
            ov.iter()
                .filter(|(_, v)| pack.join(v).is_file())
                .map(|(k, v)| (String::from(k.as_str()), PathBuf::from(v.as_path()))),
        );
    }
    Ok(map)
}

pub(crate) fn discover_rule_names(pack: &Path) -> Result<Vec<String>, String> {
    let rules_dir = pack.join("rules");
    let mut names = Vec::with_capacity(64);
    let mut err_buf = String::with_capacity(96);
    let entries = fs::read_dir(&rules_dir)
        .map_err(|e| format_error(format_args!("read {}: {e}", rules_dir.display())))?;
    for entry_res in entries {
        let entry = match entry_res {
            Ok(entry) => entry,
            Err(e) => {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        };
        let mut entry_path = entry.path();
        if entry_path.is_dir() {
            entry_path.push("query.ryoql");
            if entry_path.is_file() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names.sort_unstable();
    Ok(names)
}

pub(crate) fn load_request_json(path: Option<&Path>) -> Result<Option<BenchRequestJson>, String> {
    match path {
        Some(path) => {
            let raw = read_to_string_capped(path)
                .map_err(|e| format_error(format_args!("read {}: {e}", path.display())))?;
            Ok(Some(serde_json::from_str(&raw).map_err(|e| {
                format_error(format_args!("parse {}: {e}", path.display()))
            })?))
        }
        None => Ok(None),
    }
}

/// Lexically normalize a repository-relative POSIX path, stripping leading `./`, collapsing
/// repeated `//` and `/./`, and rejecting empty paths, NUL bytes, or `..` escaping the root.
pub(crate) fn normalize_rel_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(String::from("empty path in workload file list"));
    }
    if trimmed.as_bytes().contains(&0) {
        return Err(format_error(format_args!(
            "NUL byte in workload path: `{trimmed}`"
        )));
    }
    let mut parts: Vec<&str> = Vec::with_capacity(8);
    let mut err_buf = String::with_capacity(96);
    for seg in trimmed.split(['/', '\\']) {
        match seg {
            "" | "." => continue,
            ".." => {
                if parts.pop().is_none() {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "workload path escapes repository root: `{trimmed}`"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return Err(format_error(format_args!(
            "workload path resolves to repository root directory, not a file: `{trimmed}`"
        )));
    }
    Ok(parts.join("/"))
}

pub(crate) fn load_tastemaker_pack_files(path: &Path) -> Result<Vec<String>, String> {
    let raw = read_to_string_capped(path)
        .map_err(|e| format_error(format_args!("read {}: {e}", path.display())))?;
    let exported: ExportedPack = serde_json::from_str(&raw)
        .map_err(|e| format_error(format_args!("parse {}: {e}", path.display())))?;
    if exported.corpus_files.is_empty() {
        return Err(format_error(format_args!(
            "exported tastemaker pack {} has empty `corpus_files`",
            path.display()
        )));
    }
    exported
        .corpus_files
        .iter()
        .map(|p| normalize_rel_path(p))
        .collect()
}

pub(crate) fn load_rules_map(
    pack: &Path,
    rule_names: &[String],
) -> Result<BTreeMap<String, String>, String> {
    rule_names
        .iter()
        .map(|name| {
            let query_path = pack.join("rules").join(name).join("query.ryoql");
            let text = read_to_string_capped(&query_path)
                .map_err(|e| format_error(format_args!("read {}: {e}", query_path.display())))?;
            Ok((String::from(name.as_str()), text))
        })
        .collect()
}

pub(crate) fn load_files_list(root: &Path, list_path: &Path) -> Result<Vec<String>, String> {
    let raw = read_to_string_capped(list_path)
        .map_err(|e| format_error(format_args!("read files list {}: {e}", list_path.display())))?;
    let canonical_root = fs::canonicalize(root).ok();
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|trimmed| {
            let p = Path::new(trimmed);
            if p.is_absolute() {
                if let Ok(stripped) = p.strip_prefix(root) {
                    normalize_rel_path(&stripped.to_string_lossy())
                } else if let (Some(croot), Ok(cp)) = (&canonical_root, fs::canonicalize(p))
                    && let Ok(stripped) = cp.strip_prefix(croot)
                {
                    normalize_rel_path(&stripped.to_string_lossy())
                } else {
                    Err(format_error(format_args!(
                        "path {trimmed} not under {}",
                        root.display()
                    )))
                }
            } else {
                normalize_rel_path(trimmed)
            }
        })
        .collect()
}

pub(crate) fn walk_matching_files(
    root: &Path,
    subdir: Option<&Path>,
    exts: &[&str],
) -> Result<Vec<String>, String> {
    let walk_root = match subdir {
        Some(rel) => root.join(rel),
        None => root.to_path_buf(),
    };
    if !walk_root.is_dir() {
        return Err(format_error(format_args!(
            "walk root is not a directory: {}",
            walk_root.display()
        )));
    }
    let ext_set: BTreeMap<&str, ()> = exts.iter().map(|&e| (e, ())).collect();
    let initial_entries = fs::read_dir(&walk_root)
        .map_err(|e| format_error(format_args!("read_dir {} failed: {e}", walk_root.display())))?;
    let mut stack: Vec<(PathBuf, fs::ReadDir)> = Vec::with_capacity(32);
    stack.push((walk_root, initial_entries));
    let mut rel_paths: Vec<PathBuf> = Vec::with_capacity(128);
    let mut err_buf = String::with_capacity(128);

    while !stack.is_empty() {
        let next_item = {
            let Some((dir, entries)) = stack.last_mut() else {
                break;
            };
            match entries.next() {
                Some(Ok(entry)) => Some(entry),
                Some(Err(e)) => {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "read_dir entry under {} failed: {e}",
                        dir.display()
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                None => None,
            }
        };
        let Some(entry) = next_item else {
            stack.pop();
            continue;
        };
        let path: PathBuf = entry.path();
        let fname = entry.file_name();
        let fname_str = fname.to_string_lossy();
        if fname_str == ".git"
            || fname_str == "target"
            || fname_str == ".ryo_cache"
            || fname_str == ".ruff_cache"
            || fname_str == "node_modules"
        {
            continue;
        }
        let ft = match entry.file_type() {
            Ok(ft) => ft,
            Err(e) => {
                err_buf.clear();
                write!(&mut err_buf, "file_type {} failed: {e}", path.display()).unwrap_or(());
                return Err(err_buf);
            }
        };
        if ft.is_dir() {
            let child_entries = match fs::read_dir(&path) {
                Ok(child) => child,
                Err(e) => {
                    err_buf.clear();
                    write!(&mut err_buf, "read_dir {} failed: {e}", path.display()).unwrap_or(());
                    return Err(err_buf);
                }
            };
            stack.push((path, child_entries));
        } else if ft.is_file()
            && let Some(ext) = path.extension().and_then(|s| s.to_str())
            && ext_set.contains_key(ext)
        {
            let rel = match path.strip_prefix(root) {
                Ok(rel) => rel,
                Err(e) => {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "strip_prefix {} from {} failed: {e}",
                        root.display(),
                        path.display()
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
            };
            rel_paths.push(rel.to_path_buf());
        }
    }
    let mut out: Vec<String> = rel_paths
        .into_iter()
        .map(|rel| normalize_rel_path(&rel.to_string_lossy()))
        .collect::<Result<Vec<_>, _>>()?;
    out.sort_unstable();
    Ok(out)
}

pub(crate) fn python_target(py_target: &str) -> Result<PythonTargetVersion, String> {
    Ok(match py_target {
        "3.7" => PythonTargetVersion::Py37,
        "3.8" => PythonTargetVersion::Py38,
        "3.9" => PythonTargetVersion::Py39,
        "3.10" | "python-target=3.10" => PythonTargetVersion::Py310,
        "3.11" => PythonTargetVersion::Py311,
        "3.12" => PythonTargetVersion::Py312,
        "3.13" => PythonTargetVersion::Py313,
        "latest" => PythonTargetVersion::Latest,
        other => {
            return Err(format_error(format_args!("unsupported py-target: {other}")));
        }
    })
}

struct PassMeta<'a> {
    pass_name: &'a str,
    rules_loaded: usize,
    files_listed: usize,
    files_selected: usize,
    emit_findings_stderr: bool,
    dump_unsorted_jsonl: Option<&'a Path>,
    dump_jsonl: Option<&'a Path>,
    dump_dedup_jsonl: Option<&'a Path>,
}

/// Reject duplicate relative paths in a workload file list (fail closed), normalizing
/// lexical aliases such as `./foo.rs`, `a//b.rs`, and `a/./b.rs`.
pub(crate) fn ensure_unique_paths<'a>(
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut seen: BTreeMap<String, &'a str> = BTreeMap::new();
    paths.into_iter().try_for_each(|raw| {
        let norm = normalize_rel_path(raw)?;
        if let Some(prev) = seen.get(norm.as_str()) {
            return Err(format_error(format_args!(
                "duplicate canonical path in selected file list: `{raw}` aliases `{prev}` (`{norm}`)"
            )));
        }
        seen.insert(norm, raw);
        Ok(())
    })
}

/// Reject duplicate workload paths under `root`, checking BOTH lexical normalization AND
/// filesystem canonical identity (catching symlinks or OS-aliased paths to the same file).
pub(crate) fn ensure_unique_paths_in_root<'a>(
    root: &Path,
    paths: impl IntoIterator<Item = &'a str>,
) -> Result<(), String> {
    let mut seen_norm: BTreeMap<String, &'a str> = BTreeMap::new();
    let mut seen_canon: BTreeMap<PathBuf, &'a str> = BTreeMap::new();
    paths.into_iter().try_for_each(|raw| {
        let norm = normalize_rel_path(raw)?;
        if let Some(prev) = seen_norm.get(norm.as_str()) {
            return Err(format_error(format_args!(
                "duplicate canonical path in selected file list: `{raw}` aliases `{prev}` (`{norm}`)"
            )));
        }
        let full = root.join(&norm);
        if let Ok(canon) = fs::canonicalize(&full) {
            if let Some(prev) = seen_canon.get(canon.as_path()) {
                return Err(format_error(format_args!(
                    "duplicate filesystem identity in selected file list: `{raw}` aliases `{prev}` ({})",
                    canon.display()
                )));
            }
            seen_canon.insert(canon, raw);
        }
        seen_norm.insert(norm, raw);
        Ok(())
    })
}

/// Deterministic SHA-256 of sorted selected relative file paths (newline-terminated, preserving
/// multiplicity so substituting a duplicate path for a missing zero-hit file changes the digest).
pub(crate) fn sha256_sorted_paths<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let mut sorted: Vec<&'a str> = paths.into_iter().collect();
    sorted.sort_unstable();
    let mut hasher = Sha256::new();
    for path in sorted {
        hasher.update(path.as_bytes());
        hasher.update(b"\n");
    }
    hex_digest(&hasher.finalize())
}

/// Maximum cumulative hit tuples kept in RAM across files before spilling to a temporary binary
/// file (~4.2 MiB of 12-byte `(rule, start, end)` tuples) so 31M+ hit corpora never spike RSS.
const HIT_RAM_SPILL_THRESHOLD: usize = 350_000;

/// Maximum read size for one sorted run in the streaming merge (12 KiB).
const STREAM_MERGE_BUF_HITS: usize = 1_024;

/// The digest covers exactly the bytes of the optional JSONL dump, including each LF.
pub(crate) struct FindingStream {
    hasher: Sha256,
    dump: Option<BufWriter<fs::File>>,
    chunk: Vec<u8>,
}

impl FindingStream {
    const CHUNK_CAPACITY: usize = 64 * 1024;

    pub(crate) fn new(path: Option<&Path>) -> Result<Self, String> {
        let dump = path
            .map(|path| {
                fs::File::create(path).map(BufWriter::new).map_err(|err| {
                    format_error(format_args!("failed to create {}: {err}", path.display()))
                })
            })
            .transpose()?;
        Ok(Self {
            hasher: Sha256::new(),
            dump,
            chunk: Vec::with_capacity(Self::CHUNK_CAPACITY),
        })
    }

    pub(crate) fn flush_chunk(&mut self) -> std::io::Result<()> {
        if self.chunk.is_empty() {
            return Ok(());
        }
        self.hasher.update(&self.chunk);
        if let Some(writer) = &mut self.dump {
            writer.write_all(&self.chunk)?;
        }
        self.chunk.clear();
        if self.chunk.capacity() > Self::CHUNK_CAPACITY {
            self.chunk.shrink_to(Self::CHUNK_CAPACITY);
        }
        Ok(())
    }

    pub(crate) fn push(&mut self, line: &[u8]) -> std::io::Result<()> {
        if self.chunk.len() + line.len() + 1 > Self::CHUNK_CAPACITY {
            self.flush_chunk()?;
        }
        if line.len() + 1 > Self::CHUNK_CAPACITY {
            self.hasher.update(line);
            self.hasher.update(b"\n");
            if let Some(writer) = &mut self.dump {
                writer.write_all(line)?;
                writer.write_all(b"\n")?;
            }
        } else {
            self.chunk.extend_from_slice(line);
            self.chunk.push(b'\n');
        }
        Ok(())
    }

    pub(crate) fn finish(mut self) -> Result<String, String> {
        self.flush_chunk().map_err(|err| err.to_string())?;
        if let Some(writer) = &mut self.dump {
            writer.flush().map_err(|err| err.to_string())?;
        }
        Ok(hex_digest(&self.hasher.finalize()))
    }
}

/// Streams canonical `all` and `dedup` findings simultaneously while eliding the second SHA-256
/// until the first duplicate is observed (cloning the exact running digest state on divergence).
pub(crate) struct DualFindingStream {
    all: FindingStream,
    dedup_dump: Option<BufWriter<fs::File>>,
    dedup_hasher: Option<Sha256>,
    dedup_chunk: Vec<u8>,
}

impl DualFindingStream {
    pub(crate) fn new(all_path: Option<&Path>, dedup_path: Option<&Path>) -> Result<Self, String> {
        let all = FindingStream::new(all_path)?;
        let dedup_dump = dedup_path
            .map(|path| {
                fs::File::create(path).map(BufWriter::new).map_err(|err| {
                    format_error(format_args!("failed to create {}: {err}", path.display()))
                })
            })
            .transpose()?;
        Ok(Self {
            all,
            dedup_dump,
            dedup_hasher: None,
            dedup_chunk: Vec::new(),
        })
    }

    pub(crate) fn flush_dedup_chunk(&mut self) -> std::io::Result<()> {
        if self.dedup_chunk.is_empty() {
            return Ok(());
        }
        if let Some(hasher) = &mut self.dedup_hasher {
            hasher.update(&self.dedup_chunk);
        }
        if let Some(writer) = &mut self.dedup_dump {
            writer.write_all(&self.dedup_chunk)?;
        }
        self.dedup_chunk.clear();
        if self.dedup_chunk.capacity() > FindingStream::CHUNK_CAPACITY {
            self.dedup_chunk.shrink_to(FindingStream::CHUNK_CAPACITY);
        }
        Ok(())
    }

    pub(crate) fn push_unique(&mut self, line: &[u8]) -> std::io::Result<()> {
        self.all.push(line)?;
        if self.dedup_hasher.is_some() {
            if self.dedup_chunk.len() + line.len() + 1 > FindingStream::CHUNK_CAPACITY {
                self.flush_dedup_chunk()?;
            }
            if line.len() + 1 > FindingStream::CHUNK_CAPACITY {
                if let Some(hasher) = &mut self.dedup_hasher {
                    hasher.update(line);
                    hasher.update(b"\n");
                }
                if let Some(writer) = &mut self.dedup_dump {
                    writer.write_all(line)?;
                    writer.write_all(b"\n")?;
                }
            } else {
                self.dedup_chunk.extend_from_slice(line);
                self.dedup_chunk.push(b'\n');
            }
        } else if let Some(writer) = &mut self.dedup_dump {
            writer.write_all(line)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    }

    pub(crate) fn push_duplicate(&mut self, line: &[u8]) -> std::io::Result<()> {
        if self.dedup_hasher.is_none() {
            self.all.flush_chunk()?;
            self.dedup_hasher = Some(self.all.hasher.clone());
            self.dedup_chunk = Vec::with_capacity(FindingStream::CHUNK_CAPACITY);
        }
        self.all.push(line)
    }

    pub(crate) fn finish(mut self) -> Result<(String, String), String> {
        self.flush_dedup_chunk().map_err(|err| err.to_string())?;
        let sha256_all = self.all.finish()?;
        let sha256_dedup = if let Some(hasher) = self.dedup_hasher.take() {
            if let Some(writer) = &mut self.dedup_dump {
                writer.flush().map_err(|err| err.to_string())?;
            }
            hex_digest(&hasher.finalize())
        } else {
            if let Some(writer) = &mut self.dedup_dump {
                writer.flush().map_err(|err| err.to_string())?;
            }
            String::from(sha256_all.as_str())
        };
        Ok((sha256_all, sha256_dedup))
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CompactFinding {
    rule_idx: u32,
    file_idx: u32,
    start: u32,
    end: u32,
}

#[cfg(test)]
const _: () = assert!(std::mem::size_of::<CompactFinding>() == 16);

const POW10: [u64; 10] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];

#[inline]
pub(crate) fn decimal_digits_u32(n: u32) -> usize {
    match n.checked_ilog10() {
        Some(p) => (p as usize) + 1,
        None => 1,
    }
}

/// Compare ASCII decimal encodings of `a` and `b` followed by a fixed JSON delimiter byte.
/// - `shorter_is_less == true` (e.g. `,` after `"start":<n>`, `0x2C < '0'`): `"1," < "10,"`.
/// - `shorter_is_less == false` (e.g. `}` after `"end":<n>`, `0x7D > '9'`): `"1}" > "10}"`.
#[inline]
pub(crate) fn cmp_u32_json_decimal(a: u32, b: u32, shorter_is_less: bool) -> std::cmp::Ordering {
    if a == b {
        return std::cmp::Ordering::Equal;
    }
    let da = decimal_digits_u32(a);
    let db = decimal_digits_u32(b);
    if da == db {
        return a.cmp(&b);
    }
    if da < db {
        let pow = POW10[db - da];
        let a_scaled = u64::from(a) * pow;
        let b64 = u64::from(b);
        if b64 < a_scaled {
            std::cmp::Ordering::Greater
        } else if b64 >= a_scaled + pow || shorter_is_less {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Greater
        }
    } else {
        let pow = POW10[da - db];
        let b_scaled = u64::from(b) * pow;
        let a64 = u64::from(a);
        if a64 < b_scaled {
            std::cmp::Ordering::Less
        } else if a64 >= b_scaled + pow || shorter_is_less {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    }
}

#[inline]
pub(crate) fn u32_decimal_bytes(n: u32) -> ([u8; 10], usize) {
    let mut d = [0_u8; 10];
    d[9] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 9);
    }
    let n = n / 10;
    d[8] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 8);
    }
    let n = n / 10;
    d[7] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 7);
    }
    let n = n / 10;
    d[6] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 6);
    }
    let n = n / 10;
    d[5] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 5);
    }
    let n = n / 10;
    d[4] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 4);
    }
    let n = n / 10;
    d[3] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 3);
    }
    let n = n / 10;
    d[2] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 2);
    }
    let n = n / 10;
    d[1] = b'0' + (n % 10) as u8;
    if n < 10 {
        return (d, 1);
    }
    d[0] = b'0' + (n / 10) as u8;
    (d, 0)
}

pub(crate) struct JsonLineBuilder {
    buf: Vec<u8>,
    prefix_len: usize,
}

impl JsonLineBuilder {
    const RETAIN_CAP: usize = 4 * 1024;

    pub(crate) fn new() -> Self {
        Self {
            buf: Vec::with_capacity(256),
            prefix_len: 0,
        }
    }

    #[inline]
    pub(crate) fn set_prefix(&mut self, json_rule: &[u8], json_file: &[u8]) {
        self.buf.clear();
        if self.buf.capacity() > Self::RETAIN_CAP {
            self.buf.shrink_to(Self::RETAIN_CAP);
        }
        self.buf.extend_from_slice(br#"{"rule":"#);
        self.buf.extend_from_slice(json_rule);
        self.buf.extend_from_slice(br#","file":"#);
        self.buf.extend_from_slice(json_file);
        self.buf.extend_from_slice(br#","start":"#);
        self.prefix_len = self.buf.len();
    }

    #[inline]
    pub(crate) fn finish_span(&mut self, start: u32, end: u32) -> &[u8] {
        self.buf.truncate(self.prefix_len);
        if self.buf.capacity() > Self::RETAIN_CAP {
            self.buf.shrink_to(Self::RETAIN_CAP);
        }
        let (sd, sp) = u32_decimal_bytes(start);
        self.buf.extend_from_slice(&sd[sp..]);
        self.buf.extend_from_slice(br#","end":"#);
        let (ed, ep) = u32_decimal_bytes(end);
        self.buf.extend_from_slice(&ed[ep..]);
        self.buf.push(b'}');
        &self.buf
    }

    #[inline]
    pub(crate) fn write_full(
        &mut self,
        json_rule: &[u8],
        json_file: &[u8],
        start: u32,
        end: u32,
    ) -> &[u8] {
        self.set_prefix(json_rule, json_file);
        self.finish_span(start, end)
    }

    #[inline]
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.buf
    }
}

pub(crate) struct CanonicalEmitter {
    streams: DualFindingStream,
    stderr_writer: Option<BufWriter<std::io::StderrLock<'static>>>,
    line_builder: JsonLineBuilder,
    dedup_count: usize,
}

impl CanonicalEmitter {
    pub(crate) fn new(
        all_path: Option<&Path>,
        dedup_path: Option<&Path>,
        emit_stderr: bool,
    ) -> Result<Self, String> {
        let streams = DualFindingStream::new(all_path, dedup_path)?;
        let stderr_writer = emit_stderr.then(|| BufWriter::new(std::io::stderr().lock()));
        Ok(Self {
            streams,
            stderr_writer,
            line_builder: JsonLineBuilder::new(),
            dedup_count: 0,
        })
    }

    #[inline]
    pub(crate) fn set_prefix(&mut self, json_rule: &[u8], json_file: &[u8]) {
        self.line_builder.set_prefix(json_rule, json_file);
    }

    #[inline]
    pub(crate) fn emit_span(&mut self, start: u32, end: u32, is_new: bool) -> std::io::Result<()> {
        if is_new {
            self.dedup_count += 1;
            let line = self.line_builder.finish_span(start, end);
            self.streams.push_unique(line)?;
        } else {
            self.streams.push_duplicate(self.line_builder.as_bytes())?;
        }
        if let Some(err) = self.stderr_writer.as_mut() {
            err.write_all(self.line_builder.as_bytes())?;
            err.write_all(b"\n")?;
        }
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<(usize, String, String), String> {
        if let Some(mut err) = self.stderr_writer {
            err.flush().map_err(|e| e.to_string())?;
        }
        let (sha256_all, sha256_dedup) = self.streams.finish()?;
        Ok((self.dedup_count, sha256_all, sha256_dedup))
    }
}

pub(crate) fn partition_three_way<T, F>(slice: &mut [T], cmp: &F) -> (usize, usize)
where
    T: Copy,
    F: Fn(&T, &T) -> std::cmp::Ordering,
{
    let len = slice.len();
    let mid = len / 2;
    if cmp(&slice[mid], &slice[0]) == std::cmp::Ordering::Less {
        slice.swap(0, mid);
    }
    if cmp(&slice[len - 1], &slice[mid]) == std::cmp::Ordering::Less {
        slice.swap(mid, len - 1);
        if cmp(&slice[mid], &slice[0]) == std::cmp::Ordering::Less {
            slice.swap(0, mid);
        }
    }
    let pivot = slice[mid];
    let mut lt = 0_usize;
    let mut i = 0_usize;
    let mut gt = len;
    while i < gt {
        match cmp(&slice[i], &pivot) {
            std::cmp::Ordering::Less => {
                slice.swap(lt, i);
                lt += 1;
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                gt -= 1;
                slice.swap(i, gt);
            }
            std::cmp::Ordering::Equal => {
                i += 1;
            }
        }
    }
    (lt, gt)
}

/// Zero-auxiliary-buffer in-place parallel unstable sort bounded to `max_threads`.
pub(crate) fn par_sort_slice<T, F>(slice: &mut [T], max_threads: usize, cmp: &F)
where
    T: Copy + Send,
    F: Fn(&T, &T) -> std::cmp::Ordering + Sync,
{
    const SEQ_THRESHOLD: usize = 32_768;
    if max_threads <= 1 || slice.len() < SEQ_THRESHOLD {
        slice.sort_unstable_by(cmp);
        return;
    }
    let mut queue: VecDeque<&mut [T]> = VecDeque::with_capacity(max_threads * 2);
    let mut ready: Vec<&mut [T]> = Vec::with_capacity(max_threads * 2);
    queue.push_back(slice);
    for _ in 0..max_threads.saturating_mul(2) {
        if queue.len() + ready.len() >= max_threads {
            break;
        }
        let Some(sub) = queue.pop_front() else {
            break;
        };
        if sub.len() < SEQ_THRESHOLD {
            ready.push(sub);
            continue;
        }
        let (lt, gt) = partition_three_way(sub, cmp);
        let (left, mid_and_right) = sub.split_at_mut(lt);
        let (_, right) = mid_and_right.split_at_mut(gt - lt);
        if left.len() >= SEQ_THRESHOLD {
            queue.push_back(left);
        } else if left.len() > 1 {
            ready.push(left);
        }
        if right.len() >= SEQ_THRESHOLD {
            queue.push_back(right);
        } else if right.len() > 1 {
            ready.push(right);
        }
    }
    ready.extend(queue);
    std::thread::scope(|scope| {
        ready.into_iter().for_each(|part| {
            drop(scope.spawn(move || part.sort_unstable_by(cmp)));
        });
    });
}

pub(crate) fn compute_json_ranks(encoded: &[Vec<u8>]) -> (Vec<u32>, usize) {
    if encoded.is_empty() {
        return (Vec::new(), 0);
    }
    let mut order: Vec<usize> = (0..encoded.len()).collect();
    order.sort_unstable_by(|&a, &b| encoded[a].cmp(&encoded[b]));
    let mut ranks = vec![0_u32; encoded.len()];
    let mut rank = 0_u32;
    ranks[order[0]] = 0;
    for pair in order.windows(2) {
        if encoded[pair[1]] != encoded[pair[0]] {
            rank += 1;
        }
        ranks[pair[1]] = rank;
    }
    (ranks, (rank as usize) + 1)
}

/// Compact per-file hit list `(file_idx, ChunkHits)`.
type HitTuple = (u32, u32, u32);

#[derive(Clone)]
pub(crate) enum ChunkHits {
    Owned(Vec<HitTuple>),
    #[cfg(test)]
    Shared(Arc<Vec<HitTuple>>),
    Disk(spill::DiskHitSlice),
}

impl ChunkHits {
    #[inline]
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Owned(hits) => hits.len(),
            #[cfg(test)]
            Self::Shared(hits) => hits.len(),
            Self::Disk(slice) => slice.len(),
        }
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub(crate) fn is_disk(&self) -> bool {
        matches!(self, Self::Disk(_))
    }

    /// Stream hits in chunked slices without materializing full vectors for disk-backed slices.
    pub(crate) fn for_each_slice(
        &self,
        mut f: impl FnMut(&[HitTuple]) -> Result<(), String>,
    ) -> Result<(), String> {
        match self {
            Self::Owned(hits) => f(hits.as_slice()),
            #[cfg(test)]
            Self::Shared(hits) => f(hits.as_slice()),
            Self::Disk(slice) => slice.for_each_chunk(f),
        }
    }

    /// Transfer ownership of an in-memory chunk strictly zero-copy (fail-closed if `Arc` is still shared),
    /// or decode a single disk-backed file slice into an owned `Vec<HitTuple>`.
    pub(crate) fn into_owned_vec(self) -> Result<Vec<HitTuple>, String> {
        match self {
            Self::Owned(hits) => Ok(hits),
            #[cfg(test)]
            Self::Shared(arc) => Arc::try_unwrap(arc).map_err(|shared| {
                format_error(format_args!(
                    "zero-copy ownership invariant violated: chunk Arc still has strong_count={}",
                    Arc::strong_count(&shared)
                ))
            }),
            Self::Disk(slice) => {
                let mut out = Vec::with_capacity(slice.len());
                slice.decode_into(&mut out).map_err(|e| {
                    format_error(format_args!("failed to decode disk hit slice: {e}"))
                })?;
                Ok(out)
            }
        }
    }
}

pub(crate) type FileHitChunk = (u32, ChunkHits);

/// Streaming cursor holding at most one chunk of a sorted run.
pub(crate) struct SpillRunCursor {
    file_rank: u32,
    slice: spill::DiskHitSlice,
    next_disk_idx: usize,
    buf: Vec<HitTuple>,
    buf_pos: usize,
}

impl SpillRunCursor {
    pub(crate) fn open(file_rank: u32, slice: spill::DiskHitSlice) -> Result<Self, String> {
        let mut cursor = Self {
            file_rank,
            buf: Vec::with_capacity(slice.len().min(STREAM_MERGE_BUF_HITS)),
            slice,
            next_disk_idx: 0,
            buf_pos: 0,
        };
        cursor.refill()?;
        Ok(cursor)
    }

    pub(crate) fn refill(&mut self) -> Result<(), String> {
        self.buf_pos = 0;
        let read = self
            .slice
            .read_range(self.next_disk_idx, &mut self.buf, STREAM_MERGE_BUF_HITS)
            .map_err(|e| format_error(format_args!("spill merge read failed: {e}")))?;
        self.next_disk_idx += read;
        if read == 0 {
            self.buf.clear();
            self.buf.shrink_to_fit();
        }
        Ok(())
    }

    #[inline]
    pub(crate) fn peek(&self) -> Option<HitTuple> {
        self.buf.get(self.buf_pos).copied()
    }

    pub(crate) fn advance(&mut self) -> Result<Option<HitTuple>, String> {
        let Some(&hit) = self.buf.get(self.buf_pos) else {
            return Ok(None);
        };
        self.buf_pos += 1;
        if self.buf_pos >= self.buf.len() {
            self.refill()?;
        }
        Ok(Some(hit))
    }
}

pub(crate) fn intern_table(dst: &mut Vec<String>, src: Vec<String>) -> (Vec<u32>, bool) {
    let mut existing: BTreeMap<&str, u32> = BTreeMap::new();
    for (idx, item) in dst.iter().enumerate() {
        let idx_u32 = u32::try_from(idx).expect("intern table exceeds u32::MAX");
        existing.entry(item.as_str()).or_insert(idx_u32);
    }
    let base_len = dst.len();
    let mut added: BTreeMap<&str, u32> = BTreeMap::new();
    let mut new_positions: Vec<usize> = Vec::with_capacity(src.len());
    let mut remap: Vec<u32> = Vec::with_capacity(src.len());
    let mut identity = true;
    for (old_idx, item) in src.as_slice().iter().enumerate() {
        let mapped = if let Some(&idx) = existing.get(item.as_str()) {
            idx
        } else if let Some(&idx) = added.get(item.as_str()) {
            idx
        } else {
            let idx = u32::try_from(base_len + new_positions.len())
                .expect("intern table exceeds u32::MAX");
            added.insert(item.as_str(), idx);
            new_positions.push(old_idx);
            idx
        };
        if mapped as usize != old_idx {
            identity = false;
        }
        remap.push(mapped);
    }
    drop(existing);
    drop(added);
    if !new_positions.is_empty() {
        let mut slots: Vec<Option<String>> = src.into_iter().map(Some).collect();
        dst.reserve(new_positions.len());
        for pos in new_positions {
            if let Some(item) = slots[pos].take() {
                dst.push(item);
            }
        }
    }
    (remap, identity)
}

#[derive(Default)]
pub(crate) struct NativeBatch {
    rules: Vec<String>,
    files: Vec<String>,
    /// Actual paths processed (live-evaluated or cache-replayed) by workers during execution.
    processed_paths: Vec<String>,
    /// Exact subset of `processed_paths` evaluated live by workers (disjoint from `replayed_paths`).
    live_paths: Vec<String>,
    /// Exact subset of `processed_paths` replayed from warm cache (disjoint from `live_paths`).
    replayed_paths: Vec<String>,
    /// Per-file hit chunks `(file_idx, ChunkHits)` in exact publication order.
    chunks: Vec<FileHitChunk>,
    workers: usize,
    files_processed: usize,
    cache_replayed: usize,
    source_bytes: u64,
    unread: usize,
    unread_samples: Vec<String>,
    refused: usize,
    live_refused: usize,
    refused_files: Vec<String>,
    warm_cache_loaded: usize,
    warm_cache_created: usize,
    wall_ms: f64,
    cpu_ms: f64,
}

impl NativeBatch {
    #[cfg(test)]
    fn chunks_from_compact(findings: Vec<CompactFinding>) -> Vec<FileHitChunk> {
        let mut grouped: Vec<(u32, Vec<HitTuple>)> = Vec::new();
        for hit in findings {
            if let Some((last_file, last_hits)) = grouped.last_mut()
                && *last_file == hit.file_idx
            {
                last_hits.push((hit.rule_idx, hit.start, hit.end));
            } else {
                grouped.push((hit.file_idx, vec![(hit.rule_idx, hit.start, hit.end)]));
            }
        }
        grouped
            .into_iter()
            .map(|(file_idx, hits)| (file_idx, ChunkHits::Owned(hits)))
            .collect()
    }

    pub(crate) fn merge(&mut self, other: Self) -> Result<(), String> {
        self.workers = self.workers.max(other.workers);
        self.files_processed += other.files_processed;
        self.cache_replayed += other.cache_replayed;
        self.source_bytes = self.source_bytes.saturating_add(other.source_bytes);
        self.processed_paths.extend(other.processed_paths);
        self.live_paths.extend(other.live_paths);
        self.replayed_paths.extend(other.replayed_paths);
        self.unread += other.unread;
        for sample in other.unread_samples {
            if self.unread_samples.len() < 16 {
                self.unread_samples.push(sample);
            }
        }
        self.refused += other.refused;
        self.live_refused += other.live_refused;
        self.refused_files.extend(other.refused_files);
        self.refused_files.sort_unstable();
        self.refused_files.dedup();
        self.warm_cache_loaded += other.warm_cache_loaded;
        self.warm_cache_created += other.warm_cache_created;
        self.wall_ms += other.wall_ms;
        self.cpu_ms += other.cpu_ms;

        if self.rules.is_empty() && self.files.is_empty() && self.chunks.is_empty() {
            self.rules = other.rules;
            self.files = other.files;
            self.chunks = other.chunks;
            return Ok(());
        }
        if other.chunks.is_empty() {
            return Ok(());
        }

        let (rule_remap, rule_identity) = intern_table(&mut self.rules, other.rules);
        let (file_remap, _) = intern_table(&mut self.files, other.files);

        // Remap rule ordinals strictly IN-PLACE after transferring ownership (zero secondary-batch
        // hit-vector cloning!).
        self.chunks.reserve(other.chunks.len());
        other
            .chunks
            .into_iter()
            .try_for_each(|(file_idx, hits)| -> Result<(), String> {
                let mapped_file = file_remap[file_idx as usize];
                if rule_identity {
                    self.chunks.push((mapped_file, hits));
                } else {
                    let mut owned = hits.into_owned_vec()?;
                    owned
                        .iter_mut()
                        .for_each(|hit| hit.0 = rule_remap[hit.0 as usize]);
                    self.chunks.push((mapped_file, ChunkHits::Owned(owned)));
                }
                Ok(())
            })
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct HeapHit {
    start: u32,
    end: u32,
    cursor_idx: usize,
}

impl Ord for HeapHit {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        cmp_u32_json_decimal(other.start, self.start, true)
            .then_with(|| cmp_u32_json_decimal(other.end, self.end, false))
            .then_with(|| other.cursor_idx.cmp(&self.cursor_idx))
    }
}

impl PartialOrd for HeapHit {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

pub(crate) struct ExternalSpillStage<'a> {
    sorted_spill: spill::HitSpillStore,
    publication: FindingStream,
    line_builder: JsonLineBuilder,
    seen_file: Vec<bool>,
    productive: usize,
    rows_emitted: usize,
    workers: usize,
    json_rules: &'a [Vec<u8>],
    json_files: &'a [Vec<u8>],
    rule_rank: &'a [u32],
    file_rank: &'a [u32],
}

impl<'a> ExternalSpillStage<'a> {
    pub(crate) fn spill_one_file(
        &mut self,
        file_idx: u32,
        chunk_hits: ChunkHits,
    ) -> Result<(u32, spill::DiskHitSlice), String> {
        let fr = self.file_rank[file_idx as usize];
        let fr_usize = fr as usize;
        if !self.seen_file[fr_usize] {
            self.seen_file[fr_usize] = true;
            self.productive += 1;
        }
        self.rows_emitted += chunk_hits.len();
        let json_file = &self.json_files[file_idx as usize];

        let mut file_hits = chunk_hits.into_owned_vec()?;
        let mut prev_rule: Option<u32> = None;
        let mut err_buf = String::with_capacity(64);
        for &(rule_idx, start, end) in &file_hits {
            if prev_rule != Some(rule_idx) {
                prev_rule = Some(rule_idx);
                self.line_builder
                    .set_prefix(&self.json_rules[rule_idx as usize], json_file);
            }
            let line = self.line_builder.finish_span(start, end);
            if let Err(err) = self.publication.push(line) {
                err_buf.clear();
                write!(&mut err_buf, "{err}").unwrap_or(());
                return Err(err_buf);
            }
        }
        if file_hits.len() > 1 {
            let rr = self.rule_rank;
            let cmp_hit = |a: &HitTuple, b: &HitTuple| {
                rr[a.0 as usize]
                    .cmp(&rr[b.0 as usize])
                    .then_with(|| cmp_u32_json_decimal(a.1, b.1, true))
                    .then_with(|| cmp_u32_json_decimal(a.2, b.2, false))
            };
            if self.workers > 1 && file_hits.len() >= 65_536 {
                par_sort_slice(&mut file_hits, self.workers, &cmp_hit);
            } else {
                file_hits.sort_unstable_by(cmp_hit);
            }
        }
        let run_slice = self.sorted_spill.append_hits(&file_hits)?;
        drop(file_hits);
        Ok((fr, run_slice))
    }
}

pub(crate) struct SpillMerger<'a> {
    cursors: Vec<SpillRunCursor>,
    active_by_rule: Vec<BTreeSet<usize>>,
    run_pairs_buf: Vec<(usize, u32)>,
    heap: std::collections::BinaryHeap<HeapHit>,
    emitter: CanonicalEmitter,
    json_rules: &'a [Vec<u8>],
    json_files: &'a [Vec<u8>],
    rule_rank: &'a [u32],
    rank_to_rule: &'a [usize],
    rank_to_file: &'a [usize],
}

impl<'a> SpillMerger<'a> {
    const RUN_IDS_CAP: usize = 4 * 1024;
    const HEAP_CAP: usize = 256;

    pub(crate) fn drain_single_cursor(
        &mut self,
        c_idx: usize,
        r_rank: usize,
    ) -> Result<(), String> {
        let mut prev_span: Option<(u32, u32)> = None;
        let mut err_buf = String::with_capacity(64);
        let cursor = &mut self.cursors[c_idx];
        while let Some((rule_idx, start, end)) = cursor.peek() {
            if self.rule_rank[rule_idx as usize] as usize != r_rank {
                break;
            }
            if cursor.advance()?.is_none() {
                break;
            }
            let span = (start, end);
            let is_new = prev_span != Some(span);
            if is_new {
                prev_span = Some(span);
            }
            if let Err(e) = self.emitter.emit_span(start, end, is_new) {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        }
        if let Some((next_rule, _, _)) = cursor.peek() {
            self.active_by_rule[self.rule_rank[next_rule as usize] as usize].insert(c_idx);
        }
        Ok(())
    }

    pub(crate) fn drain_multi_cursor_group(
        &mut self,
        group: &[(usize, u32)],
        r_rank: usize,
    ) -> Result<(), String> {
        self.heap.clear();
        if self.heap.capacity() > Self::HEAP_CAP {
            self.heap.shrink_to(Self::HEAP_CAP);
        }
        group.iter().for_each(|&(c_idx, _)| {
            if let Some((rule_idx, start, end)) = self.cursors[c_idx].peek()
                && self.rule_rank[rule_idx as usize] as usize == r_rank
            {
                self.heap.push(HeapHit {
                    start,
                    end,
                    cursor_idx: c_idx,
                });
            }
        });
        let mut prev_span: Option<(u32, u32)> = None;
        let mut err_buf = String::with_capacity(64);
        while let Some(HeapHit {
            start,
            end,
            cursor_idx,
        }) = self.heap.pop()
        {
            if self.cursors[cursor_idx].advance()?.is_none() {
                continue;
            }
            if let Some((next_rule, next_start, next_end)) = self.cursors[cursor_idx].peek()
                && self.rule_rank[next_rule as usize] as usize == r_rank
            {
                self.heap.push(HeapHit {
                    start: next_start,
                    end: next_end,
                    cursor_idx,
                });
            }
            let span = (start, end);
            let is_new = prev_span != Some(span);
            if is_new {
                prev_span = Some(span);
            }
            if let Err(e) = self.emitter.emit_span(start, end, is_new) {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        }
        group.iter().for_each(|&(c_idx, _)| {
            if let Some((next_rule, _, _)) = self.cursors[c_idx].peek() {
                self.active_by_rule[self.rule_rank[next_rule as usize] as usize].insert(c_idx);
            }
        });
        Ok(())
    }

    pub(crate) fn drain_rule_bucket(&mut self, r_rank: usize) -> Result<(), String> {
        let bucket = std::mem::take(&mut self.active_by_rule[r_rank]);
        if bucket.is_empty() {
            return Ok(());
        }
        self.run_pairs_buf.clear();
        if self.run_pairs_buf.capacity() > Self::RUN_IDS_CAP {
            self.run_pairs_buf.shrink_to(Self::RUN_IDS_CAP);
        }
        self.run_pairs_buf.extend(
            bucket
                .into_iter()
                .map(|c_idx| (c_idx, self.cursors[c_idx].file_rank)),
        );
        let run_pairs = std::mem::take(&mut self.run_pairs_buf);
        let json_rules = self.json_rules;
        let json_files = self.json_files;
        let rank_to_file = self.rank_to_file;
        let json_rule = &json_rules[self.rank_to_rule[r_rank]];
        let result =
            run_pairs
                .chunk_by(|a, b| a.1 == b.1)
                .try_for_each(|group| -> Result<(), String> {
                    let fr = group[0].1;
                    let json_file = &json_files[rank_to_file[fr as usize]];
                    self.emitter.set_prefix(json_rule, json_file);
                    if group.len() == 1 {
                        self.drain_single_cursor(group[0].0, r_rank)
                    } else {
                        self.drain_multi_cursor_group(group, r_rank)
                    }
                });
        self.run_pairs_buf = run_pairs;
        result
    }
}

pub(crate) struct PublicationStage<'a> {
    publication: FindingStream,
    line_builder: JsonLineBuilder,
    seen_file: Vec<bool>,
    productive: usize,
    rows_emitted: usize,
    json_rules: &'a [Vec<u8>],
    json_files: &'a [Vec<u8>],
    file_rank: &'a [u32],
}

impl<'a> PublicationStage<'a> {
    pub(crate) fn push_chunk(&mut self, file_idx: u32, hits: &ChunkHits) -> Result<(), String> {
        if hits.is_empty() {
            return Ok(());
        }
        let fr = self.file_rank[file_idx as usize];
        let fr_usize = fr as usize;
        if !self.seen_file[fr_usize] {
            self.seen_file[fr_usize] = true;
            self.productive += 1;
        }
        self.rows_emitted += hits.len();
        let json_rules = self.json_rules;
        let json_file = &self.json_files[file_idx as usize];
        let mut prev_rule: Option<u32> = None;
        let mut err_buf = String::with_capacity(64);
        hits.for_each_slice(|slice| {
            for &(rule_idx, start, end) in slice {
                if prev_rule != Some(rule_idx) {
                    prev_rule = Some(rule_idx);
                    self.line_builder
                        .set_prefix(&json_rules[rule_idx as usize], json_file);
                }
                let line = self.line_builder.finish_span(start, end);
                if let Err(err) = self.publication.push(line) {
                    err_buf.clear();
                    write!(&mut err_buf, "{err}").unwrap_or(());
                    return Err(std::mem::take(&mut err_buf));
                }
            }
            Ok(())
        })
    }
}

pub(crate) struct InMemoryMerger<'a> {
    coalesced: Vec<(u32, Vec<HitTuple>)>,
    cursors: Vec<usize>,
    active_by_rule: Vec<BTreeSet<usize>>,
    emitter: CanonicalEmitter,
    json_rules: &'a [Vec<u8>],
    json_files: &'a [Vec<u8>],
    rule_rank: &'a [u32],
    rank_to_rule: &'a [usize],
    rank_to_file: &'a [usize],
}

impl<'a> InMemoryMerger<'a> {
    pub(crate) fn drain_chunk_for_rule(
        &mut self,
        c_idx: usize,
        r_rank: usize,
        json_rule: &[u8],
    ) -> Result<(), String> {
        let (fr, hits) = &mut self.coalesced[c_idx];
        let json_file = &self.json_files[self.rank_to_file[*fr as usize]];
        let mut cursor = self.cursors[c_idx];
        self.emitter.set_prefix(json_rule, json_file);
        let mut prev_span: Option<(u32, u32)> = None;
        let mut err_buf = String::with_capacity(64);
        while cursor < hits.len() {
            let (rule_idx, start, end) = hits[cursor];
            if self.rule_rank[rule_idx as usize] as usize != r_rank {
                break;
            }
            cursor += 1;
            let span = (start, end);
            let is_new = prev_span != Some(span);
            if is_new {
                prev_span = Some(span);
            }
            if let Err(e) = self.emitter.emit_span(start, end, is_new) {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        }
        self.cursors[c_idx] = cursor;
        if cursor < hits.len() {
            let next_rule = self.rule_rank[hits[cursor].0 as usize] as usize;
            self.active_by_rule[next_rule].insert(c_idx);
        } else {
            hits.clear();
            hits.shrink_to_fit();
        }
        Ok(())
    }

    pub(crate) fn drain_rule(&mut self, r_rank: usize) -> Result<(), String> {
        let chunk_ids = std::mem::take(&mut self.active_by_rule[r_rank]);
        if chunk_ids.is_empty() {
            return Ok(());
        }
        let json_rules = self.json_rules;
        let json_rule = &json_rules[self.rank_to_rule[r_rank]];
        chunk_ids
            .into_iter()
            .try_for_each(|c_idx| self.drain_chunk_for_rule(c_idx, r_rank, json_rule))
    }
}

struct BatchTelemetry {
    workers: usize,
    source_bytes: u64,
    wall_ms: f64,
    cpu_ms: f64,
    unread: usize,
    unread_samples: Vec<String>,
    files_processed: usize,
    live_refused: usize,
    cache_replayed: usize,
    refused: usize,
    refused_files: Vec<String>,
}

struct SummaryCounts {
    rows_emitted: usize,
    canonical_dedup_findings: usize,
    productive: usize,
    sha256_unsorted: String,
    sha256_all: String,
    sha256_dedup: String,
    selected_paths_sha256: String,
    live_paths_sha256: String,
    replayed_paths_sha256: String,
}

fn build_pass_summary(
    telemetry: BatchTelemetry,
    meta: &PassMeta<'_>,
    counts: SummaryCounts,
) -> PassSummary {
    let source_mb = (telemetry.source_bytes as f64) / (1024.0 * 1024.0);
    let wall_mb_per_s = if telemetry.wall_ms > 0.0 {
        source_mb / (telemetry.wall_ms / 1_000.0)
    } else {
        0.0
    };
    let cpu_mb_per_s = if telemetry.cpu_ms > 0.0 {
        source_mb / (telemetry.cpu_ms / 1_000.0)
    } else {
        0.0
    };
    PassSummary {
        pass_name: meta.pass_name.to_owned(),
        effective_workers: telemetry.workers,
        rules_loaded: meta.rules_loaded,
        files_listed: meta.files_listed,
        files_selected: meta.files_selected,
        source_bytes: telemetry.source_bytes,
        selected_paths_sha256: counts.selected_paths_sha256,
        live_paths_sha256: counts.live_paths_sha256,
        replayed_paths_sha256: counts.replayed_paths_sha256,
        wall_ms: telemetry.wall_ms,
        cpu_ms: telemetry.cpu_ms,
        wall_mb_per_s,
        cpu_mb_per_s,
        rows_emitted: counts.rows_emitted,
        canonical_findings: counts.rows_emitted,
        canonical_dedup_findings: counts.canonical_dedup_findings,
        sha256_unsorted: counts.sha256_unsorted,
        sha256_all: counts.sha256_all,
        sha256_dedup: counts.sha256_dedup,
        unread: telemetry.unread,
        unread_samples: telemetry.unread_samples,
        tally_reads: telemetry.files_processed,
        tally_files: telemetry.files_processed,
        tally_evaluated: telemetry
            .files_processed
            .saturating_sub(telemetry.live_refused),
        cache_replayed: telemetry.cache_replayed,
        tally_productive: counts.productive,
        tally_refused_files: telemetry.refused,
        tally_refused: telemetry.refused,
        refused_files: telemetry.refused_files,
        ..PassSummary::default()
    }
}

pub(crate) fn summarize_batch(
    native: NativeBatch,
    meta: &PassMeta<'_>,
) -> Result<PassSummary, String> {
    ensure_unique_paths(native.processed_paths.iter().map(String::as_str))?;
    if native.processed_paths.len() != meta.files_selected {
        return Err(format_error(format_args!(
            "processed path count mismatch: processed={} != files_selected={}",
            native.processed_paths.len(),
            meta.files_selected
        )));
    }
    if native
        .live_paths
        .len()
        .saturating_add(native.replayed_paths.len())
        != native.processed_paths.len()
    {
        return Err(format_error(format_args!(
            "live/replayed path partition mismatch: live({}) + replayed({}) != processed({})",
            native.live_paths.len(),
            native.replayed_paths.len(),
            native.processed_paths.len()
        )));
    }
    ensure_unique_paths(
        native
            .live_paths
            .iter()
            .chain(native.replayed_paths.iter())
            .map(String::as_str),
    )?;
    let selected_paths_sha256 =
        sha256_sorted_paths(native.processed_paths.iter().map(String::as_str));
    let live_paths_sha256 = sha256_sorted_paths(native.live_paths.iter().map(String::as_str));
    let replayed_paths_sha256 =
        sha256_sorted_paths(native.replayed_paths.iter().map(String::as_str));

    let json_rules: Vec<Vec<u8>> = native
        .rules
        .iter()
        .map(|rule| serde_json::to_vec(rule).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let json_files: Vec<Vec<u8>> = native
        .files
        .iter()
        .map(|file| serde_json::to_vec(file).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    let (rule_rank, unique_rules) = compute_json_ranks(&json_rules);
    let (file_rank, unique_files) = compute_json_ranks(&json_files);

    let mut rank_to_rule = vec![0_usize; unique_rules];
    for (idx, &rank) in rule_rank.iter().enumerate() {
        rank_to_rule[rank as usize] = idx;
    }
    let mut rank_to_file = vec![0_usize; unique_files];
    for (idx, &rank) in file_rank.iter().enumerate() {
        rank_to_file[rank as usize] = idx;
    }

    let workers = native.workers.max(1);
    let telemetry = BatchTelemetry {
        workers: native.workers,
        source_bytes: native.source_bytes,
        wall_ms: native.wall_ms,
        cpu_ms: native.cpu_ms,
        unread: native.unread,
        unread_samples: native.unread_samples,
        files_processed: native.files_processed,
        live_refused: native.live_refused,
        cache_replayed: native.cache_replayed,
        refused: native.refused,
        refused_files: native.refused_files,
    };

    // Single-chunk fast path: stream publication without extra copies; fail closed if Arc is shared.
    if native.chunks.len() == 1 {
        let (file_idx, chunk_hits) = native.chunks.into_iter().next().expect("len == 1");
        let rows_emitted = chunk_hits.len();
        let productive = usize::from(!chunk_hits.is_empty());
        let json_file = &json_files[file_idx as usize];

        let mut publication = FindingStream::new(meta.dump_unsorted_jsonl)?;
        let mut line_builder = JsonLineBuilder::new();
        let mut owned_hits = chunk_hits.into_owned_vec()?;
        let mut err_buf = String::with_capacity(64);
        for &(rule_idx, start, end) in &owned_hits {
            let line =
                line_builder.write_full(&json_rules[rule_idx as usize], json_file, start, end);
            if let Err(e) = publication.push(line) {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        }
        let sha256_unsorted = publication.finish()?;

        let cmp_hit = |a: &HitTuple, b: &HitTuple| {
            rule_rank[a.0 as usize]
                .cmp(&rule_rank[b.0 as usize])
                .then_with(|| cmp_u32_json_decimal(a.1, b.1, true))
                .then_with(|| cmp_u32_json_decimal(a.2, b.2, false))
        };
        let already_sorted = owned_hits
            .windows(2)
            .all(|pair| cmp_hit(&pair[0], &pair[1]) != std::cmp::Ordering::Greater);
        if !already_sorted {
            par_sort_slice(&mut owned_hits, workers, &cmp_hit);
        }

        let mut emitter = CanonicalEmitter::new(
            meta.dump_jsonl,
            meta.dump_dedup_jsonl,
            meta.emit_findings_stderr,
        )?;
        let mut prev_rule_rank: Option<u32> = None;
        let mut prev_key: Option<(u32, u32, u32)> = None;
        for &(rule_idx, start, end) in &owned_hits {
            let rr = rule_rank[rule_idx as usize];
            let key = (rr, start, end);
            let is_new = prev_key != Some(key);
            if is_new {
                prev_key = Some(key);
                if prev_rule_rank != Some(rr) {
                    prev_rule_rank = Some(rr);
                    emitter.set_prefix(&json_rules[rank_to_rule[rr as usize]], json_file);
                }
            }
            if let Err(e) = emitter.emit_span(start, end, is_new) {
                err_buf.clear();
                write!(&mut err_buf, "{e}").unwrap_or(());
                return Err(err_buf);
            }
        }
        drop(owned_hits);
        let (canonical_dedup_findings, sha256_all, sha256_dedup) = emitter.finish()?;

        return Ok(build_pass_summary(
            telemetry,
            meta,
            SummaryCounts {
                rows_emitted,
                canonical_dedup_findings,
                productive,
                sha256_unsorted,
                sha256_all,
                sha256_dedup,
                selected_paths_sha256,
                live_paths_sha256,
                replayed_paths_sha256,
            },
        ));
    }

    let cmp_file_hit = |a: &HitTuple, b: &HitTuple| {
        rule_rank[a.0 as usize]
            .cmp(&rule_rank[b.0 as usize])
            .then_with(|| cmp_u32_json_decimal(a.1, b.1, true))
            .then_with(|| cmp_u32_json_decimal(a.2, b.2, false))
    };

    let total_hits: usize = native.chunks.iter().map(|(_, h)| h.len()).sum();
    let has_disk_chunks = native.chunks.iter().any(|(_, h)| h.is_disk());

    // Bounded-RAM streaming external merge path for high-hit corpora (e.g. 31M+ hits on
    // github-rest-api) and disk-backed warm-cache slices: processes ONE file at a time into
    // `sha256_unsorted`, sorts that file in-place, spills sorted runs to a temporary binary file,
    // and buffers only the first chunk of each run for the k-way merge in Pass 2.
    if has_disk_chunks || total_hits > HIT_RAM_SPILL_THRESHOLD {
        let mut spill_stage = ExternalSpillStage {
            sorted_spill: spill::HitSpillStore::new()?,
            publication: FindingStream::new(meta.dump_unsorted_jsonl)?,
            line_builder: JsonLineBuilder::new(),
            seen_file: vec![false; unique_files],
            productive: 0,
            rows_emitted: 0,
            workers,
            json_rules: &json_rules,
            json_files: &json_files,
            rule_rank: &rule_rank,
            file_rank: &file_rank,
        };
        let mut sorted_runs: Vec<(u32, spill::DiskHitSlice)> = native
            .chunks
            .into_iter()
            .filter(|(_, chunk_hits)| !chunk_hits.is_empty())
            .map(|(file_idx, chunk_hits)| spill_stage.spill_one_file(file_idx, chunk_hits))
            .collect::<Result<Vec<_>, _>>()?;
        let productive = spill_stage.productive;
        let rows_emitted = spill_stage.rows_emitted;
        let sha256_unsorted = spill_stage.publication.finish()?;

        sorted_runs.sort_unstable_by_key(|(fr, _)| *fr);
        let cursors: Vec<SpillRunCursor> = sorted_runs
            .into_iter()
            .map(|(fr, slice)| SpillRunCursor::open(fr, slice))
            .collect::<Result<Vec<_>, _>>()?;

        let mut active_by_rule: Vec<BTreeSet<usize>> =
            (0..unique_rules).map(|_| BTreeSet::new()).collect();
        for (c_idx, cursor) in cursors.iter().enumerate() {
            if let Some((first_rule, _, _)) = cursor.peek() {
                active_by_rule[rule_rank[first_rule as usize] as usize].insert(c_idx);
            }
        }
        let mut merger = SpillMerger {
            cursors,
            active_by_rule,
            run_pairs_buf: Vec::with_capacity(64),
            heap: std::collections::BinaryHeap::with_capacity(16),
            emitter: CanonicalEmitter::new(
                meta.dump_jsonl,
                meta.dump_dedup_jsonl,
                meta.emit_findings_stderr,
            )?,
            json_rules: &json_rules,
            json_files: &json_files,
            rule_rank: &rule_rank,
            rank_to_rule: &rank_to_rule,
            rank_to_file: &rank_to_file,
        };
        (0..unique_rules).try_for_each(|r_rank| merger.drain_rule_bucket(r_rank))?;
        let (canonical_dedup_findings, sha256_all, sha256_dedup) = merger.emitter.finish()?;

        return Ok(build_pass_summary(
            telemetry,
            meta,
            SummaryCounts {
                rows_emitted,
                canonical_dedup_findings,
                productive,
                sha256_unsorted,
                sha256_all,
                sha256_dedup,
                selected_paths_sha256,
                live_paths_sha256,
                replayed_paths_sha256,
            },
        ));
    }

    // In-memory multi-chunk path (small/medium batches <= HIT_RAM_SPILL_THRESHOLD):
    // Pass 1 streams `sha256_unsorted` directly from `native.chunks` with ZERO duplicate buffer.
    let mut pub_stage = PublicationStage {
        publication: FindingStream::new(meta.dump_unsorted_jsonl)?,
        line_builder: JsonLineBuilder::new(),
        seen_file: vec![false; unique_files],
        productive: 0,
        rows_emitted: 0,
        json_rules: &json_rules,
        json_files: &json_files,
        file_rank: &file_rank,
    };
    native
        .chunks
        .iter()
        .try_for_each(|(file_idx, hits)| pub_stage.push_chunk(*file_idx, hits))?;
    let productive = pub_stage.productive;
    let rows_emitted = pub_stage.rows_emitted;
    let sha256_unsorted = pub_stage.publication.finish()?;

    // Convert chunks to owned `Vec<HitTuple>` via mandatory fail-closed `Arc::try_unwrap` (after
    // streaming warm-cache flush dropped cache-side references), group by `file_rank`, and sort
    // each file's hits IN-PLACE in parallel across `workers` threads (ZERO duplicate allocation!).
    let mut ranked_chunks: Vec<(u32, Vec<HitTuple>)> = native
        .chunks
        .into_iter()
        .filter(|(_, hits)| !hits.is_empty())
        .map(|(file_idx, hits)| Ok((file_rank[file_idx as usize], hits.into_owned_vec()?)))
        .collect::<Result<Vec<_>, String>>()?;
    ranked_chunks.sort_unstable_by_key(|(fr, _)| *fr);

    // Coalesce any duplicate chunks sharing the same `file_rank` strictly IN-PLACE.
    let mut write_idx = 0_usize;
    for read_idx in 0..ranked_chunks.len() {
        if write_idx > 0 && ranked_chunks[write_idx - 1].0 == ranked_chunks[read_idx].0 {
            let extra = std::mem::take(&mut ranked_chunks[read_idx].1);
            ranked_chunks[write_idx - 1].1.extend(extra);
        } else {
            if write_idx != read_idx {
                ranked_chunks.swap(write_idx, read_idx);
            }
            write_idx += 1;
        }
    }
    ranked_chunks.truncate(write_idx);
    let mut coalesced = ranked_chunks;

    if workers == 1 {
        coalesced.iter_mut().for_each(|(_, hits)| {
            if hits.len() > 1 {
                hits.sort_unstable_by(cmp_file_hit);
            }
        });
    } else {
        let large_threshold = (rows_emitted / workers).max(65_536);
        let (large_slices, mut small_slices): (Vec<&mut [HitTuple]>, Vec<&mut [HitTuple]>) =
            coalesced
                .iter_mut()
                .filter(|(_, hits)| hits.len() > 1)
                .map(|(_, hits)| hits.as_mut_slice())
                .partition(|slice| slice.len() >= large_threshold);
        if !small_slices.is_empty() {
            // Longest-processing-time (LPT) assignment across worker buckets without lock contention.
            small_slices.sort_unstable_by_key(|slice| std::cmp::Reverse(slice.len()));
            let num_threads = workers.min(small_slices.len());
            let mut buckets: Vec<Vec<&mut [HitTuple]>> = (0..num_threads)
                .map(|_| Vec::with_capacity(small_slices.len().div_ceil(num_threads)))
                .collect();
            small_slices
                .into_iter()
                .enumerate()
                .for_each(|(idx, slice)| {
                    buckets[idx % num_threads].push(slice);
                });
            std::thread::scope(|scope| {
                buckets.into_iter().for_each(|bucket| {
                    drop(scope.spawn(move || {
                        bucket
                            .into_iter()
                            .for_each(|slice| slice.sort_unstable_by(cmp_file_hit));
                    }));
                });
            });
        }
        large_slices
            .into_iter()
            .for_each(|large| par_sort_slice(large, workers, &cmp_file_hit));
    }

    // Pass 2: stream in exact canonical `(rule_rank, file_rank, start_dec, end_dec)` order using
    // per-file cursors and an active-chunk-per-rule index (~4 B/active file), dropping each file's
    // hit vector immediately once its final rule finishes.
    let cursors = vec![0_usize; coalesced.len()];
    let mut active_by_rule: Vec<BTreeSet<usize>> =
        (0..unique_rules).map(|_| BTreeSet::new()).collect();
    for (c_idx, (_, hits)) in coalesced.iter().enumerate() {
        if let Some(&(first_rule, _, _)) = hits.first() {
            active_by_rule[rule_rank[first_rule as usize] as usize].insert(c_idx);
        }
    }
    let mut merger = InMemoryMerger {
        coalesced,
        cursors,
        active_by_rule,
        emitter: CanonicalEmitter::new(
            meta.dump_jsonl,
            meta.dump_dedup_jsonl,
            meta.emit_findings_stderr,
        )?,
        json_rules: &json_rules,
        json_files: &json_files,
        rule_rank: &rule_rank,
        rank_to_rule: &rank_to_rule,
        rank_to_file: &rank_to_file,
    };
    (0..unique_rules).try_for_each(|r_rank| merger.drain_rule(r_rank))?;
    let (canonical_dedup_findings, sha256_all, sha256_dedup) = merger.emitter.finish()?;

    Ok(build_pass_summary(
        telemetry,
        meta,
        SummaryCounts {
            rows_emitted,
            canonical_dedup_findings,
            productive,
            sha256_unsorted,
            sha256_all,
            sha256_dedup,
            selected_paths_sha256,
            live_paths_sha256,
            replayed_paths_sha256,
        },
    ))
}

fn build_python_request(cli: &Cli) -> Result<(PackRequest, usize, usize, String), String> {
    let pack = all_packs::resolve_pack_dir(cli, PackLanguage::Python);
    let pack = pack.as_path();
    let mut req_json = load_request_json(cli.request_json.as_deref())?;

    let py_target = req_json
        .as_mut()
        .and_then(|r| r.parser_configuration.take())
        .unwrap_or_else(|| String::from(cli.py_target.as_str()));

    let mut rule_names = match &mut req_json {
        Some(r) if !r.selected_rules.is_empty() => std::mem::take(&mut r.selected_rules),
        _ => discover_rule_names(pack)?,
    };
    if !cli.include_ruf100 {
        rule_names.retain(|r| r != "RUF100");
    }
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let rules = load_rules_map(pack, &rule_names)?;
    let rules_loaded = rules.len();

    let mut files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files
            .iter()
            .map(|p| normalize_rel_path(p))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), &["py", "pyi"])?
    };
    if matches!(cli.mode.as_str(), "mixed-single" | "mixed-batch") {
        files.retain(|file| {
            matches!(
                Path::new(file).extension().and_then(|ext| ext.to_str()),
                Some("py" | "pyi")
            )
        });
    }
    let files_count = files.len();

    Ok((
        PackRequest {
            root: cli.repo_root.clone(),
            files,
            rules,
            beside: Vec::new(),
            tastemaker_meta: None,
        },
        rules_loaded,
        files_count,
        py_target,
    ))
}

fn build_rust_request(cli: &Cli) -> Result<(PackRequest, usize, usize), String> {
    let pack = all_packs::resolve_pack_dir(cli, PackLanguage::Rust);
    let pack = pack.as_path();
    let mut req_json = load_request_json(cli.request_json.as_deref())?;

    let mut rule_names = match &mut req_json {
        Some(r) if !r.selected_rules.is_empty() => std::mem::take(&mut r.selected_rules),
        _ => discover_rule_names(pack)?,
    };
    rule_names.retain(|rule| !cli.exclude_rules.contains(rule));

    let rules = load_rules_map(pack, &rule_names)?;
    let rules_loaded = rules.len();

    let mut files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files
            .iter()
            .map(|p| normalize_rel_path(p))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), &["rs"])?
    };
    if matches!(cli.mode.as_str(), "mixed-single" | "mixed-batch") {
        files.retain(|file| {
            matches!(
                Path::new(file).extension().and_then(|ext| ext.to_str()),
                Some("rs")
            )
        });
    }
    let files_count = files.len();

    Ok((
        PackRequest {
            root: cli.repo_root.clone(),
            files,
            rules,
            beside: Vec::new(),
            tastemaker_meta: None,
        },
        rules_loaded,
        files_count,
    ))
}

fn build_typescript_request(cli: &Cli) -> Result<(PackRequest, usize, usize), String> {
    let pack = all_packs::resolve_pack_dir(cli, PackLanguage::Typescript);
    let pack = pack.as_path();
    let mut req_json = load_request_json(cli.request_json.as_deref())?;

    let mut rule_names = match &mut req_json {
        Some(r) if !r.selected_rules.is_empty() => std::mem::take(&mut r.selected_rules),
        _ => discover_rule_names(pack)?,
    };
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let rules = load_rules_map(pack, &rule_names)?;
    let rules_loaded = rules.len();

    let files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files
            .iter()
            .map(|p| normalize_rel_path(p))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        walk_matching_files(
            &cli.repo_root,
            cli.subdir.as_deref(),
            &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        )?
    };
    let files_count = files.len();

    Ok((
        PackRequest {
            root: cli.repo_root.clone(),
            files,
            rules,
            beside: Vec::new(),
            tastemaker_meta: None,
        },
        rules_loaded,
        files_count,
    ))
}

fn build_tastemaker_request(cli: &Cli) -> Result<(PackRequest, usize, usize), String> {
    let pack = all_packs::resolve_pack_dir(cli, PackLanguage::Tastemaker);
    let pack = pack.as_path();
    if !pack.exists() {
        return Err(format_error(format_args!(
            "tastemaker pack not found: {}",
            pack.display()
        )));
    }
    let mut req_json = load_request_json(cli.request_json.as_deref())?;
    let subset = cli.subset.as_deref().unwrap_or("placed");

    if pack.is_file() {
        if !matches!(
            subset,
            "all" | "placed" | "placed-and-cond" | "no-contracts"
        ) {
            return Err(format_error(format_args!(
                "invalid --subset `{subset}` (expected `all`, `placed`, `placed-and-cond`, or `no-contracts`)"
            )));
        }
        let raw = read_to_string_capped(pack)
            .map_err(|e| format_error(format_args!("read {}: {e}", pack.display())))?;
        let exported: ExportedPack = serde_json::from_str(&raw)
            .map_err(|e| format_error(format_args!("parse {}: {e}", pack.display())))?;
        let mut rules = BTreeMap::new();
        let mut rule_specs = BTreeMap::new();
        exported.rules.into_iter().for_each(|rule| {
            let keep_subset = match subset {
                "all" => true,
                "placed" => rule.category == "rule",
                "placed-and-cond" => rule.category == "rule" || rule.category == "condition",
                "no-contracts" => rule.category != "builtin_contracts",
                _ => false,
            };
            if !keep_subset || cli.exclude_rules.contains(&rule.id) {
                return;
            }
            let languages = if !rule.languages.is_empty() {
                rule.languages
            } else if let Some(lang) = rule.language {
                vec![lang]
            } else {
                rule.languages
            };
            rule_specs.insert(
                String::from(rule.id.as_str()),
                tastemaker_p3::TastemakerRuleSpec {
                    languages,
                    parameters: rule.parameters,
                    include: rule.include,
                    exclude: rule.exclude,
                },
            );
            rules.insert(rule.id, rule.query);
        });
        let rules_loaded = rules.len();
        let files = if let Some(list_path) = &cli.files_list {
            load_files_list(&cli.repo_root, list_path)?
        } else if let Some(r) = &req_json
            && !r.files.is_empty()
        {
            r.files
                .iter()
                .map(|p| normalize_rel_path(p))
                .collect::<Result<Vec<_>, _>>()?
        } else if !exported.corpus_files.is_empty() {
            exported
                .corpus_files
                .iter()
                .map(|p| normalize_rel_path(p))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            return Err(format_error(format_args!(
                "exported tastemaker pack {} has empty `corpus_files` (refusing to silently substitute a workspace walk)",
                pack.display()
            )));
        };
        let beside = if subset == "all" {
            exported
                .beside
                .into_iter()
                .map(|b| Ok((normalize_rel_path(&b.path)?, b.text)))
                .collect::<Result<Vec<_>, String>>()?
        } else {
            Vec::new()
        };
        let files_count = files.len();
        return Ok((
            PackRequest {
                root: cli.repo_root.clone(),
                files,
                rules,
                beside,
                tastemaker_meta: Some(tastemaker_p3::TastemakerPackMeta {
                    rule_specs,
                    placed: exported.placed,
                }),
            },
            rules_loaded,
            files_count,
        ));
    }

    let mut rule_names = match &mut req_json {
        Some(r) if !r.selected_rules.is_empty() => std::mem::take(&mut r.selected_rules),
        _ => discover_rule_names(pack)?,
    };
    rule_names.retain(|rule| !cli.exclude_rules.contains(rule));

    let rules = load_rules_map(pack, &rule_names)?;
    let rules_loaded = rules.len();

    let files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files
            .iter()
            .map(|p| normalize_rel_path(p))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), &["rs"])?
    };
    let files_count = files.len();

    Ok((
        PackRequest {
            root: cli.repo_root.clone(),
            files,
            rules,
            beside: Vec::new(),
            tastemaker_meta: None,
        },
        rules_loaded,
        files_count,
    ))
}

pub(crate) fn incremental_comment_for(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension().and_then(|s| s.to_str())?;
    match ext {
        "py" | "pyi" => Some("# ryo-incremental-edit"),
        "rs" | "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" | "go" => {
            Some("// ryo-incremental-edit")
        }
        _ => None,
    }
}

fn append_harmless_comment(original: &str, comment: &str) -> String {
    let mut edited = String::with_capacity(original.len() + comment.len() + 4);
    edited.push_str(original);
    if original.ends_with("\r\n") {
        edited.push_str(comment);
        edited.push_str("\r\n");
    } else if original.ends_with('\n') || original.is_empty() {
        edited.push_str(comment);
        edited.push('\n');
    } else if original.contains("\r\n") {
        edited.push_str("\r\n");
        edited.push_str(comment);
    } else {
        edited.push('\n');
        edited.push_str(comment);
    }
    edited
}

fn pick_incremental_target_file(
    root: &Path,
    paths: &[String],
    explicit: Option<&str>,
) -> Result<(String, String, &'static str), String> {
    if let Some(rel) = explicit {
        let comment = incremental_comment_for(rel).ok_or_else(|| {
            format_error(format_args!(
                "unsupported extension for --incremental-file `{rel}`"
            ))
        })?;
        if !paths.iter().any(|p| p == rel) {
            return Err(format_error(format_args!(
                "--incremental-file `{rel}` is not in corpus file list"
            )));
        }
        let full = root.join(rel);
        let original = read_to_string_capped(&full).map_err(|e| {
            format_error(format_args!(
                "read --incremental-file {}: {e}",
                full.display()
            ))
        })?;
        return Ok((rel.to_owned(), original, comment));
    }

    let mut chosen: Option<(&str, String, &'static str)> = None;
    for rel in paths {
        let Some(comment) = incremental_comment_for(rel) else {
            continue;
        };
        let full = root.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(original) = read_to_string_capped(&full) else {
            continue;
        };
        if meta.len() >= 1 && meta.len() <= 16_384 {
            chosen = Some((rel.as_str(), original, comment));
            break;
        }
        if chosen.is_none() {
            chosen = Some((rel.as_str(), original, comment));
        }
    }
    chosen
        .map(|(rel, original, comment)| (rel.to_owned(), original, comment))
        .ok_or_else(|| {
            format_error(format_args!(
                "no readable UTF-8 source file found under {} for --incremental-edit-one-file",
                root.display()
            ))
        })
}

pub(crate) fn apply_incremental_edit(
    cli: &Cli,
    requests: &mut [(PackLanguage, PackRequest)],
) -> Result<(String, String), String> {
    if requests.len() > 1 {
        return Err(
            "--incremental-edit-one-file is not supported for multi-request batches".into(),
        );
    }
    let Some((_, req)) = requests.first_mut() else {
        return Err("no disk corpus request available for --incremental-edit-one-file".into());
    };
    if req.files.is_empty() {
        return Err("no disk corpus request available for --incremental-edit-one-file".into());
    }
    let (rel, original, comment) =
        pick_incremental_target_file(&req.root, &req.files, cli.incremental_file.as_deref())?;
    let edited = append_harmless_comment(&original, comment);
    req.beside.retain(|(path, _)| path != &rel);
    req.beside.push((String::from(rel.as_str()), edited));
    if cli.incremental_scope == "file" {
        req.files = vec![String::from(rel.as_str())];
    }
    Ok((rel, String::from(cli.incremental_scope.as_str())))
}

fn run_cli_pass(
    meta: &PassMeta<'_>,
    cli: &Cli,
    py_target: &str,
    requests: &[(PackLanguage, PackRequest)],
    tsv: Option<&mut Vec<u8>>,
    write_header: bool,
) -> Result<PassSummary, String> {
    let profile = cli.profile_stages || cli.profile_ryoql || tsv.is_some();
    let kit = WarmCacheInstruments {
        profiler: profile.then(ExclusiveProfiler::default),
        ..WarmCacheInstruments::default()
    };
    let proc_alloc_before = alloc_tracking_enabled().then(process_alloc_totals);
    let mut combined = NativeBatch::default();
    requests
        .iter()
        .try_for_each(|(language, request)| -> Result<(), String> {
            let batch = if profile {
                structural::run(cli, *language, py_target, request, kit.clone())?
            } else {
                structural::run(cli, *language, py_target, request, InstrumentsOff)?
            };
            combined.merge(batch)
        })?;
    let warm_cache_loaded = combined.warm_cache_loaded;
    let warm_cache_created = combined.warm_cache_created;
    let mut summary = summarize_batch(combined, meta)?;
    if cli.incremental_edit_one_file || cli.cache_dir.is_some() {
        summary.warm_cache_loaded = Some(warm_cache_loaded);
        summary.warm_cache_created = Some(warm_cache_created);
    }
    if let Some(profiler) = kit.profiler {
        let report = profiler.snapshot().map_err(|err| err.to_string())?;
        for (point, calls) in report.hot_points() {
            eprintln!(
                "warning: {point} recorded {calls} calls, above 1,000,000. Check for inner-loop spans."
            );
        }
        if cli.profile_stages {
            for (&stage, total) in &report.stages {
                summary
                    .stages
                    .insert(stage, total.self_wall_ns as f64 / 1_000_000.0);
            }
            if let Some((before_count, before_bytes)) = proc_alloc_before {
                let (after_count, after_bytes) = process_alloc_totals();
                let proc_alloc_count = after_count.wrapping_sub(before_count);
                let proc_alloc_bytes = after_bytes.wrapping_sub(before_bytes);
                let mut stage_alloc_bytes = BTreeMap::new();
                let mut stage_count = 0_u128;
                let mut stage_bytes = 0_u128;
                let mut err_buf = String::with_capacity(64);
                for (&stage, total) in &report.stages {
                    let key = stage.strip_suffix("_ms").unwrap_or(stage);
                    let alloc_bytes_u64 = match u64::try_from(total.self_alloc_bytes) {
                        Ok(v) => v,
                        Err(e) => {
                            err_buf.clear();
                            write!(&mut err_buf, "stage alloc bytes overflow: {e}").unwrap_or(());
                            return Err(err_buf);
                        }
                    };
                    stage_alloc_bytes.insert(key, alloc_bytes_u64);
                    stage_count = stage_count.saturating_add(total.self_alloc_count);
                    stage_bytes = stage_bytes.saturating_add(total.self_alloc_bytes);
                }
                let stage_count_u64 = u64::try_from(stage_count)
                    .map_err(|e| format_error(format_args!("stage alloc count overflow: {e}")))?;
                let stage_bytes_u64 = u64::try_from(stage_bytes)
                    .map_err(|e| format_error(format_args!("stage alloc bytes overflow: {e}")))?;
                // Instrumented-stage breakdown labeled separately from process-wide totals.
                summary.stage_alloc_bytes = Some(stage_alloc_bytes);
                summary.stage_alloc_count = Some(stage_count_u64);
                summary.stage_alloc_bytes_total = Some(stage_bytes_u64);
                // Process-wide totals cover fs::read, warm cache, parse, match, and publish.
                let total_count_u64 = proc_alloc_count.max(stage_count_u64);
                let total_bytes_u64 = proc_alloc_bytes.max(stage_bytes_u64);
                summary.total_alloc_count = Some(total_count_u64);
                summary.total_alloc_bytes = Some(total_bytes_u64);
                if summary.source_bytes > 0 {
                    summary.stage_alloc_bytes_per_source_byte =
                        Some((stage_bytes_u64 as f64) / (summary.source_bytes as f64));
                    summary.alloc_bytes_per_source_byte =
                        Some((total_bytes_u64 as f64) / (summary.source_bytes as f64));
                }
            }
        }
        if let Some(out) = tsv {
            let mut corpus = String::with_capacity(64);
            write!(
                &mut corpus,
                "{}:{}",
                cli.repo_root.display(),
                meta.pass_name
            )
            .unwrap_or(());
            report
                .write_tsv(out, &corpus, write_header)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(summary)
}

pub(crate) fn run_cli_args_to_json(args: &[String]) -> Result<Vec<String>, String> {
    let proc_start = Instant::now();
    let proc_cpu_start = ProcessTime::now();
    let cli = parse_cli(args).map_err(|e| format_error(format_args!("CLI error: {e}")))?;
    let _alloc_guard =
        (cli.profile_stages || cli.profile_self_time.is_some()).then(AllocTrackingGuard::enable);
    let (mut requests, rules_loaded, files_listed, py_target_override) = match cli.mode.as_str() {
        "python" => {
            let (req, r, f, tgt) = build_python_request(&cli)?;
            (vec![(PackLanguage::Python, req)], r, f, Some(tgt))
        }
        "rust" => {
            let (req, r, f) = build_rust_request(&cli)?;
            (vec![(PackLanguage::Rust, req)], r, f, None)
        }
        "typescript" => {
            let (req, r, f) = build_typescript_request(&cli)?;
            (vec![(PackLanguage::Typescript, req)], r, f, None)
        }
        "mixed-single" | "mixed-batch" => {
            let (py_req, pr, pf, tgt) = build_python_request(&cli)?;
            let (rs_req, rr, rf) = build_rust_request(&cli)?;
            (
                vec![(PackLanguage::Python, py_req), (PackLanguage::Rust, rs_req)],
                pr + rr,
                pf + rf,
                Some(tgt),
            )
        }
        "tastemaker" => {
            let (req, r, f) = build_tastemaker_request(&cli)?;
            (vec![(PackLanguage::Tastemaker, req)], r, f, None)
        }
        other => {
            let lang = all_packs::parse_single_pack_mode(other)
                .ok_or_else(|| format_error(format_args!("unknown mode {other}")))?;
            let (req, r, f) = all_packs::build_generic_request(&cli, lang)?;
            (vec![(lang, req)], r, f, None)
        }
    };
    let py_target = py_target_override
        .as_deref()
        .unwrap_or(cli.py_target.as_str());

    ensure_unique_paths_in_root(
        &cli.repo_root,
        requests
            .iter()
            .flat_map(|(_, req)| req.files.iter().map(String::as_str)),
    )?;

    if cli.print_workload {
        if cli.incremental_edit_one_file {
            return Err("--print-workload requires an unedited corpus".into());
        }
        let workloads: Vec<_> = requests
            .iter()
            .map(|(_, req)| Workload::from_request(req))
            .collect();
        let line = serde_json::to_string(&workloads).map_err(|error| error.to_string())?;
        return Ok(vec![line]);
    }

    let incremental_info = if cli.incremental_edit_one_file {
        Some(apply_incremental_edit(&cli, &mut requests)?)
    } else {
        None
    };
    let files_selected: usize = requests.iter().map(|(_, req)| req.files.len()).sum();

    let pass1_name = if let Some((_, ref scope)) = incremental_info {
        if scope == "file" {
            "inc-1f"
        } else {
            "inc-full"
        }
    } else if cli.cache_dir.is_some() && !cli.warm_second_pass {
        "single"
    } else {
        "cold"
    };

    let pass1_meta = PassMeta {
        pass_name: pass1_name,
        rules_loaded,
        files_listed,
        files_selected,
        emit_findings_stderr: cli.emit_findings_stderr,
        dump_unsorted_jsonl: cli.dump_unsorted_jsonl.as_deref(),
        dump_jsonl: cli.dump_jsonl.as_deref(),
        dump_dedup_jsonl: cli.dump_dedup_jsonl.as_deref(),
    };
    let mut tsv_buf: Option<Vec<u8>> = cli.profile_self_time.as_ref().map(|_| Vec::new());
    let mut pass1 = run_cli_pass(
        &pass1_meta,
        &cli,
        py_target,
        &requests,
        tsv_buf.as_mut(),
        true,
    )?;
    if let Some((ref edited_file, ref scope)) = incremental_info {
        pass1.edited_file = Some(String::from(edited_file.as_str()));
        pass1.incremental_scope = Some(String::from(scope.as_str()));
    }
    pass1.proc_wall_s = proc_start.elapsed().as_secs_f64();
    pass1.proc_cpu_s = proc_cpu_start.elapsed().as_secs_f64();
    pass1.peak_rss_mb = gate::current_peak_rss_mb();
    let mut lines = vec![serde_json::to_string(&pass1).map_err(|error| error.to_string())?];

    if cli.warm_second_pass {
        let pass2_meta = PassMeta {
            pass_name: "warm",
            rules_loaded,
            files_listed,
            files_selected,
            emit_findings_stderr: false,
            dump_unsorted_jsonl: None,
            dump_jsonl: None,
            dump_dedup_jsonl: None,
        };
        let mut pass2 = run_cli_pass(
            &pass2_meta,
            &cli,
            py_target,
            &requests,
            tsv_buf.as_mut(),
            false,
        )?;
        if let Some((edited_file, scope)) = incremental_info {
            pass2.edited_file = Some(edited_file);
            pass2.incremental_scope = Some(scope);
        }
        pass2.proc_wall_s = proc_start.elapsed().as_secs_f64();
        pass2.proc_cpu_s = proc_cpu_start.elapsed().as_secs_f64();
        pass2.peak_rss_mb = gate::current_peak_rss_mb();
        lines.push(serde_json::to_string(&pass2).map_err(|error| error.to_string())?);
    }
    if let (Some(path), Some(bytes)) = (cli.profile_self_time.as_ref(), tsv_buf) {
        fs::write(path, bytes).map_err(|error| error.to_string())?;
    }
    Ok(lines)
}

fn main() -> Result<(), String> {
    if std::env::args().nth(1).as_deref() == Some("gate") {
        let gate_args: Vec<String> = std::env::args().skip(2).collect();
        return gate::run_gate(gate_args);
    }
    if std::env::args().nth(1).as_deref() == Some("torture") {
        let torture_args: Vec<String> = std::env::args().skip(2).collect();
        return torture_suite::run_torture_suite(&torture_args);
    }
    if std::env::args().nth(1).as_deref() == Some("edge-gate") {
        let edge_args: Vec<String> = std::env::args().skip(2).collect();
        return edge_gate::run_edge_gate(&edge_args);
    }
    if std::env::args().nth(1).as_deref() == Some("pack-hygiene") {
        let hygiene_args: Vec<String> = std::env::args().skip(2).collect();
        return pack_hygiene::run_pack_hygiene(&hygiene_args);
    }
    if std::env::args().nth(1).as_deref() == Some("bmf-ratchet") {
        let bmf_args: Vec<String> = std::env::args().skip(2).collect();
        return bmf_ratchet::run_bmf_ratchet(&bmf_args);
    }
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    for line in run_cli_args_to_json(&cli_args)? {
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn print_workload_rejects_profile_requests() {
        for flags in [
            vec!["--profile-stages"],
            vec!["--profile-self-time", "report.tsv"],
        ] {
            let args = ["--print-workload"]
                .into_iter()
                .chain(flags)
                .map(String::from)
                .collect::<Vec<_>>();
            assert!(parse_cli(&args).is_err_and(|error| error.contains("--print-workload")));
        }
    }

    #[test]
    fn self_time_rejects_overlapping_dump_destinations() {
        for flag in [
            "--dump-jsonl",
            "--dump-unsorted-jsonl",
            "--dump-dedup-jsonl",
        ] {
            let args = [
                "--mode",
                "rust",
                "--repo-root",
                ".",
                "--profile-self-time",
                "out.dat",
                flag,
                "out.dat",
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
            assert!(parse_cli(&args).is_err_and(|error| error.contains("--profile-self-time")));
        }
    }

    #[test]
    fn warm_cache_counted_measurement_closes_on_unwind() {
        let profiler = ExclusiveProfiler::default();
        let kit = WarmCacheInstruments {
            profiler: Some(profiler.clone()),
            ..WarmCacheInstruments::default()
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kit.measure_with_counts("guarded".into(), &[], || panic!("operation failed"));
        }));
        assert!(result.is_err());
        assert_eq!(kit.counts(), (0, 0));
        assert_eq!(profiler.snapshot().unwrap().points["guarded"].calls, 1);
    }

    #[test]
    fn counting_alloc_records_thread_allocs_when_enabled() {
        let _guard = AllocTrackingGuard::enable();
        let (before_count, before_bytes) = exclusive::thread_alloc_totals();
        let buf: Vec<u8> = std::hint::black_box(Vec::with_capacity(8192));
        let (after_count, after_bytes) = exclusive::thread_alloc_totals();
        drop(buf);
        assert!(
            after_count.wrapping_sub(before_count) >= 1,
            "expected at least one recorded allocation"
        );
        assert!(
            after_bytes.wrapping_sub(before_bytes) >= 8192,
            "expected at least 8192 recorded allocated bytes"
        );
    }

    #[test]
    fn publication_preserves_order_before_sort_and_dedup() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let a = CompactFinding {
            rule_idx: 0,
            file_idx: 0,
            start: 17,
            end: 23,
        };
        let b1 = CompactFinding {
            rule_idx: 1,
            file_idx: 0,
            start: 17,
            end: 23,
        };
        let b2 = CompactFinding {
            rule_idx: 1,
            file_idx: 0,
            start: 17,
            end: 23,
        };
        let summary = summarize_batch(
            NativeBatch {
                rules: vec!["a".to_owned(), "b".to_owned()],
                files: vec!["lib.rs".to_owned()],
                processed_paths: vec!["lib.rs".to_owned()],
                live_paths: vec!["lib.rs".to_owned()],
                replayed_paths: Vec::new(),
                chunks: NativeBatch::chunks_from_compact(vec![b1, a, b2]),
                workers: 1,
                files_processed: 1,
                cache_replayed: 0,
                source_bytes: 0,
                refused: 0,
                live_refused: 0,
                refused_files: Vec::new(),
                unread: 0,
                unread_samples: Vec::new(),
                warm_cache_loaded: 0,
                warm_cache_created: 0,
                wall_ms: 0.0,
                cpu_ms: 0.0,
            },
            &PassMeta {
                pass_name: "publication",
                rules_loaded: 2,
                files_listed: 1,
                files_selected: 1,
                emit_findings_stderr: false,
                dump_unsorted_jsonl: Some(&tmp.path().join("publication")),
                dump_jsonl: Some(&tmp.path().join("sorted")),
                dump_dedup_jsonl: Some(&tmp.path().join("dedup")),
            },
        )
        .expect("summarize batch");
        let a = r#"{"rule":"a","file":"lib.rs","start":17,"end":23}"#;
        let b = r#"{"rule":"b","file":"lib.rs","start":17,"end":23}"#;
        for (name, digest, expected) in [
            (
                "publication",
                summary.sha256_unsorted,
                format!("{b}\n{a}\n{b}\n"),
            ),
            ("sorted", summary.sha256_all, format!("{a}\n{b}\n{b}\n")),
            ("dedup", summary.sha256_dedup, format!("{a}\n{b}\n")),
        ] {
            assert_eq!(
                fs::read_to_string(tmp.path().join(name)).expect("dump"),
                expected
            );
            assert_eq!(digest, format!("{:x}", Sha256::digest(expected.as_bytes())));
        }
    }

    #[test]
    fn cmp_u32_json_decimal_matches_json_byte_order_exhaustively() {
        let mut values: Vec<u32> = (0..=120).collect();
        values.extend([
            199,
            200,
            999,
            1_000,
            1_001,
            1_999,
            9_999,
            10_000,
            99_999,
            100_000,
            999_999,
            1_000_000,
            4_294_967,
            429_496_729,
            999_999_999,
            1_000_000_000,
            u32::MAX - 1,
            u32::MAX,
        ]);
        for &a in &values {
            let a_comma = format!("{a},");
            let a_brace = format!("{a}}}");
            for &b in &values {
                let b_comma = format!("{b},");
                let b_brace = format!("{b}}}");
                assert_eq!(
                    cmp_u32_json_decimal(a, b, true),
                    a_comma.as_bytes().cmp(b_comma.as_bytes()),
                    "start delimiter mismatch for a={a}, b={b}"
                );
                assert_eq!(
                    cmp_u32_json_decimal(a, b, false),
                    a_brace.as_bytes().cmp(b_brace.as_bytes()),
                    "end delimiter mismatch for a={a}, b={b}"
                );
            }
        }
    }

    #[test]
    fn compact_streaming_matches_naive_json_line_reference_bit_for_bit() {
        // Tricky edge cases:
        // - Multi-digit start/end (`9` vs `10`, `1` vs `10` vs `100` vs `19` vs `2`, `u32::MAX` vs `4`/`5`)
        // - Same `(rule, file, start)` with prefix-colliding `end` (`1` vs `10` vs `100`: `100}` < `10}` < `1}`)
        // - Escaped quotes, backslashes, control chars, ASCII chars `< '"'` (`!`, space)
        // - Prefix paths (`a.py` vs `a/b.py` vs `a!b.py` vs `a"b.py` vs `a\b.py`)
        // - Prefix rules (`E1` vs `E10` vs `E1!` vs `E1/sub`)
        // - Duplicates within and across merged batches, plus empty-findings batch merge.
        let batch1_raw: Vec<(&str, &str, u32, u32)> = vec![
            ("E1", "a/b.py", 9, 10),
            ("E1", "a/b.py", 10, 11),
            ("E1", "a/b.py", 1, 1),
            ("E1", "a/b.py", 1, 10),
            ("E1", "a/b.py", 1, 100),
            ("E1", "a/b.py", 1, 19),
            ("E1", "a/b.py", 1, 2),
            ("E1", "a/b.py", 1, 9),
            ("E1", "a/b.py", 0, 0),
            ("E1", "a/b.py", 0, 10),
            ("E1", "a/b.py", 4, u32::MAX),
            ("E1", "a/b.py", 5, 4),
            ("E1", "a/b.py", u32::MAX, u32::MAX),
            ("E1", "a.py", 9, 20),
            ("E1", "a!b.py", 9, 20),
            ("E1", "a b.py", 9, 20),
            ("E1", r#"a"b.py"#, 10, 20),
            ("E1", r"a\b.py", 10, 20),
            ("E1", "a\nb.py", 10, 20),
            ("E1", "a\tb.py", 10, 20),
            ("E10", "a.py", 1, 2),
            ("E1!", "a.py", 1, 2),
            ("E1/sub", "a.py", 1, 2),
            ("E1", "a/b.py", 9, 10), // duplicate inside batch 1
        ];
        let batch2_raw: Vec<(&str, &str, u32, u32)> = vec![
            ("E1", "a/b.py", 10, 11), // cross-batch duplicate
            ("E1", "a.py", 10, 100),  // shared rule & file, new span
            ("E1", "a.py", 10, 10),   // prefix end vs 100
            ("E1", "a.py", 10, 1),    // prefix end vs 10
            ("Z9", r#"dir\"q\x.rs"#, 2, 1000),
            ("Z9", r#"dir\"q\x.rs"#, 20, 1000),
            ("E10", "a.py", 1, 2), // cross-batch duplicate
        ];

        let make_batch =
            |items: &[(&str, &str, u32, u32)], files_processed: usize, refused: usize| {
                let mut rules: Vec<String> = Vec::new();
                let mut files: Vec<String> = Vec::new();
                let mut rule_map: HashMap<&str, u32> = HashMap::new();
                let mut file_map: HashMap<&str, u32> = HashMap::new();
                let mut findings = Vec::with_capacity(items.len());
                for &(rule, file, start, end) in items {
                    let rule_idx = *rule_map.entry(rule).or_insert_with(|| {
                        let idx = rules.len() as u32;
                        rules.push(rule.to_owned());
                        idx
                    });
                    let file_idx = *file_map.entry(file).or_insert_with(|| {
                        let idx = files.len() as u32;
                        files.push(file.to_owned());
                        idx
                    });
                    findings.push(CompactFinding {
                        rule_idx,
                        file_idx,
                        start,
                        end,
                    });
                }
                let processed_paths: Vec<String> = (0..files_processed)
                    .map(|idx| format!("batch_{files_processed}_{refused}_{idx}.rs"))
                    .collect();
                NativeBatch {
                    rules,
                    files,
                    processed_paths: processed_paths.clone(),
                    live_paths: processed_paths,
                    replayed_paths: Vec::new(),
                    chunks: NativeBatch::chunks_from_compact(findings),
                    workers: 2,
                    files_processed,
                    cache_replayed: 0,
                    source_bytes: 0,
                    refused,
                    live_refused: refused,
                    refused_files: Vec::new(),
                    unread: 0,
                    unread_samples: Vec::new(),
                    warm_cache_loaded: 0,
                    warm_cache_created: 0,
                    wall_ms: 1.5,
                    cpu_ms: 1.0,
                }
            };

        let mut combined = NativeBatch::default();
        combined
            .merge(make_batch(&batch1_raw, 10, 1))
            .expect("merge 1");
        combined.merge(make_batch(&[], 3, 1)).expect("merge empty"); // empty-findings batch
        combined
            .merge(make_batch(&batch2_raw, 5, 0))
            .expect("merge 2");

        let tmp = tempfile::tempdir().expect("tempdir");
        let dump_unsorted = tmp.path().join("unsorted.jsonl");
        let dump_all = tmp.path().join("sorted.jsonl");
        let dump_dedup = tmp.path().join("dedup.jsonl");
        let summary = summarize_batch(
            combined,
            &PassMeta {
                pass_name: "edge-cases",
                rules_loaded: 5,
                files_listed: 18,
                files_selected: 18,
                emit_findings_stderr: false,
                dump_unsorted_jsonl: Some(&dump_unsorted),
                dump_jsonl: Some(&dump_all),
                dump_dedup_jsonl: Some(&dump_dedup),
            },
        )
        .expect("summarize_batch");

        // Naive JSON-line reference implementation.
        let mut all_raw = Vec::with_capacity(batch1_raw.len() + batch2_raw.len());
        all_raw.extend_from_slice(&batch1_raw);
        all_raw.extend_from_slice(&batch2_raw);
        let ref_productive = all_raw
            .iter()
            .map(|(_, file, _, _)| *file)
            .collect::<BTreeSet<_>>()
            .len();
        let mut ref_lines: Vec<Vec<u8>> = all_raw
            .iter()
            .map(|&(rule, file, start, end)| {
                serde_json::to_vec(&CanonicalFinding {
                    rule: rule.to_owned(),
                    file: file.to_owned(),
                    start,
                    end,
                })
                .expect("serialize")
            })
            .collect();
        let join_jsonl = |lines: &[Vec<u8>]| -> Vec<u8> {
            let mut out = Vec::new();
            for line in lines {
                out.extend_from_slice(line);
                out.push(b'\n');
            }
            out
        };
        let ref_unsorted_bytes = join_jsonl(&ref_lines);
        ref_lines.sort_unstable();
        let ref_all_count = ref_lines.len();
        let ref_all_bytes = join_jsonl(&ref_lines);
        ref_lines.dedup();
        let ref_dedup_count = ref_lines.len();
        let ref_dedup_bytes = join_jsonl(&ref_lines);

        assert_eq!(summary.rows_emitted, all_raw.len());
        assert_eq!(summary.canonical_findings, ref_all_count);
        assert_eq!(summary.canonical_dedup_findings, ref_dedup_count);
        assert_eq!(summary.tally_productive, ref_productive);
        assert_eq!(summary.tally_files, 18);
        assert_eq!(summary.tally_reads, 18);
        assert_eq!(summary.tally_refused, 2);
        assert_eq!(summary.tally_evaluated, 16);

        assert_eq!(fs::read(&dump_unsorted).unwrap(), ref_unsorted_bytes);
        assert_eq!(fs::read(&dump_all).unwrap(), ref_all_bytes);
        assert_eq!(fs::read(&dump_dedup).unwrap(), ref_dedup_bytes);

        assert_eq!(
            summary.sha256_unsorted,
            format!("{:x}", Sha256::digest(&ref_unsorted_bytes))
        );
        assert_eq!(
            summary.sha256_all,
            format!("{:x}", Sha256::digest(&ref_all_bytes))
        );
        assert_eq!(
            summary.sha256_dedup,
            format!("{:x}", Sha256::digest(&ref_dedup_bytes))
        );
    }

    #[test]
    fn spill_cursor_buffers_only_available_rows_and_refills_in_order() -> Result<(), String> {
        let store = spill::HitSpillStore::new()?;
        for count in [1, STREAM_MERGE_BUF_HITS, STREAM_MERGE_BUF_HITS + 1] {
            let rows: Vec<HitTuple> = (0..u32::try_from(count).map_err(|e| e.to_string())?)
                .map(|i| (0, i, i + 1))
                .collect();
            let mut cursor = SpillRunCursor::open(0, store.append_hits(&rows)?)?;
            assert_eq!(cursor.buf.capacity(), count.min(STREAM_MERGE_BUF_HITS));
            for row in rows {
                assert_eq!(cursor.advance()?, Some(row));
            }
            assert_eq!(cursor.peek(), None);
            assert_eq!(cursor.buf.capacity(), 0);
        }
        Ok(())
    }

    #[test]
    fn summarize_batch_parallel_compact_finding_matches_single_worker_bit_for_bit() {
        // Exercises both single-chunk and multi-chunk paths above par_sort_slice's 32K threshold,
        // with both unique-only and duplicate-heavy workloads across 1w and 4w.
        let rules: Vec<String> = (0..12).map(|i| format!("R{i}")).collect();
        let files: Vec<String> = (0..6).map(|i| format!("dir/file_{i}.json")).collect();

        // Deterministic xorshift64 sequence spanning multi-digit offsets and duplicates.
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next_u32 = || -> u32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed as u32) % 200_000
        };

        // 1. Multi-chunk workload with large bucket (> 65,536 hits in rule 0) + small buckets + dups.
        let mut multi_raw: Vec<(u32, Vec<HitTuple>)> = Vec::new();
        for f_idx in 0_u32..6_u32 {
            let mut hits = Vec::with_capacity(16_000);
            for i in 0..16_000 {
                let r_idx = if i % 2 == 0 {
                    0_u32
                } else {
                    1 + (i as u32 % 11)
                };
                let start = if i % 17 == 0 { 42 } else { next_u32() };
                let end = start.saturating_add(1 + (next_u32() % 50));
                hits.push((r_idx, start, end));
            }
            multi_raw.push((f_idx, hits));
        }
        let make_unique_shared = |raw: &[(u32, Vec<HitTuple>)]| -> Vec<FileHitChunk> {
            raw.iter()
                .map(|(f_idx, hits)| (*f_idx, ChunkHits::Shared(Arc::new(hits.clone()))))
                .collect()
        };

        let run_case = |chunks: Vec<FileHitChunk>, workers: usize| {
            summarize_batch(
                NativeBatch {
                    rules: rules.clone(),
                    files: files.clone(),
                    processed_paths: files.clone(),
                    live_paths: files.clone(),
                    replayed_paths: Vec::new(),
                    chunks,
                    workers,
                    files_processed: 6,
                    cache_replayed: 0,
                    source_bytes: 0,
                    unread: 0,
                    unread_samples: Vec::new(),
                    refused: 0,
                    live_refused: 0,
                    refused_files: Vec::new(),
                    warm_cache_loaded: 0,
                    warm_cache_created: 0,
                    wall_ms: 1.0,
                    cpu_ms: 1.0,
                },
                &PassMeta {
                    pass_name: "par",
                    rules_loaded: rules.len(),
                    files_listed: files.len(),
                    files_selected: files.len(),
                    emit_findings_stderr: false,
                    dump_unsorted_jsonl: None,
                    dump_jsonl: None,
                    dump_dedup_jsonl: None,
                },
            )
            .expect("summarize")
        };

        let multi_1w = run_case(make_unique_shared(&multi_raw), 1);
        let multi_4w = run_case(make_unique_shared(&multi_raw), 4);
        assert_eq!(multi_1w.rows_emitted, multi_4w.rows_emitted);
        assert_eq!(multi_1w.canonical_findings, multi_4w.canonical_findings);
        assert_eq!(
            multi_1w.canonical_dedup_findings,
            multi_4w.canonical_dedup_findings
        );
        assert_eq!(multi_1w.sha256_unsorted, multi_4w.sha256_unsorted);
        assert_eq!(multi_1w.sha256_all, multi_4w.sha256_all);
        assert_eq!(multi_1w.sha256_dedup, multi_4w.sha256_dedup);
        assert!(multi_1w.canonical_dedup_findings < multi_1w.canonical_findings);

        // Verify disk-backed streaming external merge matches in-memory bit-for-bit!
        let spill = spill::HitSpillStore::new().expect("spill store");
        let disk_chunks: Vec<FileHitChunk> = multi_raw
            .iter()
            .map(|(f_idx, hits)| {
                let slice = spill.append_hits(hits).expect("append spill");
                (*f_idx, ChunkHits::Disk(slice))
            })
            .collect();
        let multi_disk = run_case(disk_chunks, 4);
        assert_eq!(multi_disk.rows_emitted, multi_1w.rows_emitted);
        assert_eq!(multi_disk.canonical_findings, multi_1w.canonical_findings);
        assert_eq!(
            multi_disk.canonical_dedup_findings,
            multi_1w.canonical_dedup_findings
        );
        assert_eq!(multi_disk.sha256_unsorted, multi_1w.sha256_unsorted);
        assert_eq!(multi_disk.sha256_all, multi_1w.sha256_all);
        assert_eq!(multi_disk.sha256_dedup, multi_1w.sha256_dedup);

        // 2. Single-chunk zero-duplicate workload (> 40K hits) exercising par_sort_slice + elided dedup SHA.
        let single_raw: Vec<(u32, u32, u32)> = (0_u32..40_000_u32)
            .map(|i| (i % 12, i * 3 + (i % 7), i * 3 + 20))
            .collect();
        let single_1w = run_case(
            vec![(0, ChunkHits::Shared(Arc::new(single_raw.clone())))],
            1,
        );
        let single_4w = run_case(vec![(0, ChunkHits::Shared(Arc::new(single_raw)))], 4);
        assert_eq!(single_1w.sha256_unsorted, single_4w.sha256_unsorted);
        assert_eq!(single_1w.sha256_all, single_4w.sha256_all);
        assert_eq!(single_1w.sha256_dedup, single_4w.sha256_dedup);
        assert_eq!(single_4w.sha256_all, single_4w.sha256_dedup);
        assert_eq!(single_4w.canonical_dedup_findings, 40_000);
    }

    #[test]
    fn sha256_sorted_paths_distinguishes_duplicate_substitution() {
        let ab = sha256_sorted_paths(["a.rs", "b.rs"]);
        let ba = sha256_sorted_paths(["b.rs", "a.rs"]);
        let aa = sha256_sorted_paths(["a.rs", "a.rs"]);
        assert_eq!(ab, ba, "order-independent for identical multiset");
        assert_ne!(
            ab, aa,
            "substituting duplicate a.rs for b.rs must change digest"
        );
    }

    #[test]
    fn missing_python_file_in_files_list_reports_unread_count() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo_dir = tmp.path().join("repo");
        fs::create_dir_all(&repo_dir).expect("mkdir repo");
        let list_path = tmp.path().join("files.list");
        fs::write(&list_path, "missing_input.py\n").expect("write files.list");
        let pack_root = gate::locate_repo_root().expect("repo root").join(
            "projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
        );
        let args = vec![
            String::from("--mode"),
            String::from("python"),
            String::from("--repo-root"),
            repo_dir.display().to_string(),
            String::from("--python-pack"),
            pack_root.display().to_string(),
            String::from("--files-list"),
            list_path.display().to_string(),
            String::from("--workers"),
            String::from("1"),
        ];
        let lines = run_cli_args_to_json(&args).expect("run missing python file");
        let parsed: serde_json::Value =
            serde_json::from_str(&lines[0]).expect("parse pass summary");
        assert_eq!(
            parsed["unread"].as_u64(),
            Some(1),
            "missing Python input must report unread == 1, got {parsed}"
        );
        assert_eq!(
            parsed["unread_samples"],
            serde_json::json!(["missing_input.py"])
        );
        assert!(
            parsed["rows_emitted"].as_u64().unwrap_or(0) >= 1,
            "missing Python input should still emit E902, got {parsed}"
        );
    }

    #[test]
    fn append_harmless_comment_preserves_eol_and_empty() {
        assert_eq!(
            append_harmless_comment("fn main() {}\n", "// ryo-incremental-edit"),
            "fn main() {}\n// ryo-incremental-edit\n"
        );
        assert_eq!(
            append_harmless_comment("fn main() {}\r\n", "// ryo-incremental-edit"),
            "fn main() {}\r\n// ryo-incremental-edit\r\n"
        );
        assert_eq!(
            append_harmless_comment("fn main() {}", "// ryo-incremental-edit"),
            "fn main() {}\n// ryo-incremental-edit"
        );
        assert_eq!(
            append_harmless_comment("a = 1\r\nb = 2", "# ryo-incremental-edit"),
            "a = 1\r\nb = 2\r\n# ryo-incremental-edit"
        );
        assert_eq!(
            append_harmless_comment("", "# ryo-incremental-edit"),
            "# ryo-incremental-edit\n"
        );
    }

    #[test]
    fn incremental_comment_for_recognizes_source_extensions() {
        assert_eq!(
            incremental_comment_for("pkg/mod.py"),
            Some("# ryo-incremental-edit")
        );
        assert_eq!(
            incremental_comment_for("src/lib.rs"),
            Some("// ryo-incremental-edit")
        );
        assert_eq!(
            incremental_comment_for("src/app.tsx"),
            Some("// ryo-incremental-edit")
        );
        assert_eq!(incremental_comment_for("Cargo.lock"), None);
    }

    #[test]
    fn every_supported_target_builds_python_registrations() {
        for target in [
            "3.7",
            "3.8",
            "3.9",
            "3.10",
            "python-target=3.10",
            "3.11",
            "3.12",
            "3.13",
            "latest",
        ] {
            let tv = python_target(target)
                .unwrap_or_else(|error| panic!("{target} parse failed: {error}"));
            let _worker =
                ryo_python::factory::new(InstrumentsOff, ryo_python::settings::Settings::new(tv));
        }
        assert!(python_target("unknown").is_err());
    }

    #[test]
    fn duplicate_selected_paths_fail_closed_in_cli_and_summarize() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).expect("mkdir repo");
        fs::write(repo.join("a.rs"), "fn main() {}\n").expect("write a.rs");
        let files_list = tmp.path().join("dup.files");
        fs::write(&files_list, "a.rs\na.rs\n").expect("write dup.files");

        let pack = all_packs::canonical_pack_dir("rust", "clippy");
        let args: Vec<String> = [
            "--mode",
            "rust",
            "--repo-root",
            &repo.display().to_string(),
            "--rust-pack",
            &pack.display().to_string(),
            "--files-list",
            &files_list.display().to_string(),
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let err = run_cli_args_to_json(&args).expect_err("duplicate paths must fail closed");
        assert!(
            err.contains("duplicate") && err.contains("a.rs"),
            "unexpected error: {err}"
        );

        // `summarize_batch` computes `selected_paths_sha256` strictly from actual `processed_paths`
        // and rejects duplicates or count mismatches.
        let dup_batch = NativeBatch {
            rules: vec!["R".to_owned()],
            files: vec!["a.rs".to_owned(), "b.rs".to_owned()],
            processed_paths: vec!["a.rs".to_owned(), "a.rs".to_owned()],
            live_paths: vec!["a.rs".to_owned(), "a.rs".to_owned()],
            replayed_paths: Vec::new(),
            chunks: Vec::new(),
            workers: 1,
            files_processed: 2,
            ..NativeBatch::default()
        };
        let meta = PassMeta {
            pass_name: "cold",
            rules_loaded: 1,
            files_listed: 2,
            files_selected: 2,
            emit_findings_stderr: false,
            dump_unsorted_jsonl: None,
            dump_jsonl: None,
            dump_dedup_jsonl: None,
        };
        let sum_err = summarize_batch(dup_batch, &meta)
            .err()
            .expect("duplicate processed_paths must fail");
        assert!(sum_err.contains("duplicate"), "{sum_err}");

        let short_batch = NativeBatch {
            rules: vec!["R".to_owned()],
            files: vec!["a.rs".to_owned(), "b.rs".to_owned()],
            processed_paths: vec!["a.rs".to_owned()],
            live_paths: vec!["a.rs".to_owned()],
            replayed_paths: Vec::new(),
            chunks: Vec::new(),
            workers: 1,
            files_processed: 1,
            ..NativeBatch::default()
        };
        let short_err = summarize_batch(short_batch, &meta)
            .err()
            .expect("short processed_paths must fail");
        assert!(
            short_err.contains("processed path count mismatch"),
            "{short_err}"
        );
    }

    #[test]
    fn tastemaker_pack_json_loads_rules_and_honors_subset_without_not_a_directory() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        fs::create_dir_all(&repo).expect("mkdir repo");
        fs::write(repo.join("lib.rs"), "pub fn demo() { let _ = 1; }\n").expect("write lib.rs");

        // Build an ExportedPack request.json containing all 3 Tastemaker categories.
        let pack_json = tmp.path().join("request.json");
        let rule_query = "match n: \"fn\"; emit n;";
        let cond_query = "match n: let_stmt; emit n;";
        let contract_query = "match n: block_expr; emit n;";
        fs::write(
            &pack_json,
            serde_json::json!({
                "corpus_files": ["lib.rs"],
                "placed": [],
                "beside": [{"path": "extra.rs", "text": "pub fn extra() {}\n"}],
                "rules": [
                    {"id": "tm/placed-rule", "category": "rule", "query": rule_query},
                    {"id": "tm/cond-rule", "category": "condition", "query": cond_query},
                    {"id": "tm/contract-rule", "category": "builtin_contracts", "query": contract_query}
                ]
            })
            .to_string(),
        )
        .expect("write request.json");

        let workload_rules = |subset: &str| -> Vec<String> {
            let args: Vec<String> = [
                "--mode",
                "tastemaker",
                "--repo-root",
                &repo.display().to_string(),
                "--tastemaker-pack",
                &pack_json.display().to_string(),
                "--subset",
                subset,
                "--print-workload",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            let lines = run_cli_args_to_json(&args)
                .unwrap_or_else(|e| panic!("subset={subset} failed: {e}"));
            let parsed: serde_json::Value =
                serde_json::from_str(&lines[0]).expect("parse workload JSON");
            parsed[0]["rules"]
                .as_array()
                .expect("rules array")
                .iter()
                .map(|v| v.as_str().expect("str").to_owned())
                .collect()
        };

        assert_eq!(workload_rules("placed"), vec!["tm/placed-rule"]);
        assert_eq!(
            workload_rules("placed-and-cond"),
            vec!["tm/cond-rule", "tm/placed-rule"]
        );
        assert_eq!(
            workload_rules("no-contracts"),
            vec!["tm/cond-rule", "tm/placed-rule"]
        );
        assert_eq!(
            workload_rules("all"),
            vec!["tm/cond-rule", "tm/contract-rule", "tm/placed-rule"]
        );

        // Execute end-to-end (not just --print-workload) on the JSON request pack.
        let run_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &repo.display().to_string(),
            "--tastemaker-pack",
            &pack_json.display().to_string(),
            "--subset",
            "placed",
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let summary_lines = run_cli_args_to_json(&run_args).expect("execute tastemaker request");
        let summary: serde_json::Value =
            serde_json::from_str(&summary_lines[0]).expect("parse pass summary");
        assert_eq!(summary["rules_loaded"].as_u64(), Some(1));
        assert_eq!(summary["files_selected"].as_u64(), Some(1));
        assert_eq!(summary["rows_emitted"].as_u64(), Some(1));
        assert_eq!(
            summary["selected_paths_sha256"].as_str(),
            Some(sha256_sorted_paths(["lib.rs"]).as_str())
        );

        // Invalid --subset value must fail closed.
        let bad_subset_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &repo.display().to_string(),
            "--tastemaker-pack",
            &pack_json.display().to_string(),
            "--subset",
            "bogus-subset",
            "--print-workload",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let bad_err =
            run_cli_args_to_json(&bad_subset_args).expect_err("invalid --subset must fail");
        assert!(bad_err.contains("invalid --subset"), "{bad_err}");

        // --subset on non-tastemaker mode must fail closed instead of silently discarding it.
        let wrong_mode_args: Vec<String> = [
            "--mode",
            "rust",
            "--repo-root",
            &repo.display().to_string(),
            "--subset",
            "placed",
            "--print-workload",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let wrong_err = run_cli_args_to_json(&wrong_mode_args)
            .expect_err("--subset on non-tastemaker mode must fail");
        assert!(
            wrong_err.contains("only supported in --mode tastemaker"),
            "{wrong_err}"
        );

        // Non-pack JSON file fails with JSON parse error, NOT `Not a directory (os error 20)`.
        let bogus_json = tmp.path().join("not-a-pack.json");
        fs::write(&bogus_json, "[]").expect("write bogus json");
        let bogus_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &repo.display().to_string(),
            "--tastemaker-pack",
            &bogus_json.display().to_string(),
            "--subset",
            "placed",
            "--print-workload",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let bogus_err =
            run_cli_args_to_json(&bogus_args).expect_err("non-pack JSON must fail cleanly");
        assert!(
            !bogus_err.contains("Not a directory"),
            "must not fail with Not a directory: {bogus_err}"
        );
        assert!(bogus_err.contains("parse"), "{bogus_err}");
    }

    #[test]
    fn r6_07_tastemaker_p3_executes_all_five_torture_queries_and_rejects_legacy_relational() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let (tm_repo, tm_pack) =
            torture::generate_tastemaker_torture(tmp.path()).expect("generate tm torture");
        let dump_1w = tmp.path().join("tm_1w.jsonl");
        let dump_2w = tmp.path().join("tm_2w.jsonl");

        let run_tm = |workers: &str, dump: &Path| -> serde_json::Value {
            let args: Vec<String> = [
                "--mode",
                "tastemaker",
                "--repo-root",
                &tm_repo.display().to_string(),
                "--tastemaker-pack",
                &tm_pack.display().to_string(),
                "--subset",
                "placed",
                "--workers",
                workers,
                "--dump-jsonl",
                &dump.display().to_string(),
            ]
            .into_iter()
            .map(String::from)
            .collect();
            let lines = run_cli_args_to_json(&args)
                .unwrap_or_else(|err| panic!("tastemaker torture ({workers}w) failed: {err}"));
            serde_json::from_str(&lines[0]).expect("parse summary")
        };

        let s1 = run_tm("1", &dump_1w);
        let s2 = run_tm("2", &dump_2w);
        assert_eq!(s1["rules_loaded"].as_u64(), Some(5));
        assert_eq!(s1["files_selected"].as_u64(), Some(109));
        assert_eq!(s1["tally_refused_files"].as_u64(), Some(0));
        // 100 barrel-fanin + 1 hub-fanin + 100 placed-functions + 1 line-budget + 3 multi-lang comments = 205
        assert_eq!(s1["rows_emitted"].as_u64(), Some(205));
        assert_eq!(s1["sha256_all"], s2["sha256_all"]);
        assert_eq!(s1["sha256_dedup"], s2["sha256_dedup"]);

        // Verify all 5 distinct rules emitted findings in the dump!
        let dump_text = fs::read_to_string(&dump_1w).expect("read dump");
        let mut counts_by_rule: BTreeMap<String, usize> = BTreeMap::new();
        for line in dump_text.lines() {
            let rec: serde_json::Value = serde_json::from_str(line).expect("parse finding");
            let rule = rec["rule"].as_str().expect("rule").to_owned();
            *counts_by_rule.entry(rule).or_insert(0) += 1;
        }
        assert_eq!(
            counts_by_rule.get("torture/barrel-fanin-reexports"),
            Some(&100)
        );
        assert_eq!(
            counts_by_rule.get("torture/barrel-hub-fanin-limit"),
            Some(&1)
        );
        assert_eq!(counts_by_rule.get("torture/placed-functions"), Some(&100));
        assert_eq!(counts_by_rule.get("torture/line-budget"), Some(&1));
        assert_eq!(counts_by_rule.get("torture/multi-lang-comments"), Some(&3));

        // Verify include/exclude globs filter rule findings cleanly.
        let glob_pack = tmp.path().join("glob_pack.json");
        fs::write(
            &glob_pack,
            serde_json::json!({
                "corpus_files": ["src/rs/lib.rs", "src/py/app.py", "src/go/main.go"],
                "placed": [],
                "beside": [],
                "rules": [{
                    "id": "tm/only-go-comments",
                    "category": "rule",
                    "languages": ["rust", "python", "go"],
                    "query": "match c: token comment; emit c;",
                    "include": ["src/**"],
                    "exclude": ["**/*.rs", "**/*.py"]
                }]
            })
            .to_string(),
        )
        .expect("write glob pack");
        let glob_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &tm_repo.display().to_string(),
            "--tastemaker-pack",
            &glob_pack.display().to_string(),
            "--subset",
            "placed",
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let glob_summary: serde_json::Value =
            serde_json::from_str(&run_cli_args_to_json(&glob_args).expect("run glob pack")[0])
                .expect("parse");
        assert_eq!(glob_summary["rows_emitted"].as_u64(), Some(1));

        // Legacy pre-P3 relational `let ... = select ...` syntax fails loudly with an explicit
        // diagnostic (never cryptic `Syntax(Rule(ByteOffset(0)))`).
        let legacy_pack = tmp.path().join("legacy_pack.json");
        fs::write(
            &legacy_pack,
            serde_json::json!({
                "corpus_files": ["src/rs/lib.rs"],
                "placed": [],
                "beside": [],
                "rules": [{
                    "id": "legacy/relational",
                    "category": "rule",
                    "query": "let tree = select id from \"syntax-tree\"; emit tree subject file key(id);"
                }]
            })
            .to_string(),
        )
        .expect("write legacy pack");
        let legacy_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &tm_repo.display().to_string(),
            "--tastemaker-pack",
            &legacy_pack.display().to_string(),
            "--subset",
            "placed",
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let legacy_err =
            run_cli_args_to_json(&legacy_args).expect_err("legacy relational syntax must fail");
        assert!(
            legacy_err.contains("legacy pre-P3 relational RyoQL"),
            "expected explicit legacy relational error, got: {legacy_err}"
        );
    }

    #[test]
    fn r6_07_tastemaker_p3_executes_all_checked_in_canonical_rules() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join("src")).expect("mkdir");
        fs::write(
            repo.join("src/lib.rs"),
            "// TODO: clean this up\n#[allow(dead_code)]\n#[allow(unused)]\n#[allow(clippy::all)]\npub fn f(x: Option<u32>) -> u32 {\n    x.unwrap_or_default()\n}\n",
        )
        .expect("write lib.rs");

        let args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &repo.display().to_string(),
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let lines = run_cli_args_to_json(&args).expect("execute canonical tastemaker pack");
        let summary: serde_json::Value = serde_json::from_str(&lines[0]).expect("parse");
        assert!(
            summary["rules_loaded"].as_u64().unwrap_or(0) >= 56,
            "expected >= 56 canonical P3 tastemaker rules, got {:?}",
            summary["rules_loaded"]
        );
        assert_eq!(summary["files_selected"].as_u64(), Some(1));
        assert_eq!(summary["tally_refused_files"].as_u64(), Some(0));
        assert!(
            summary["rows_emitted"].as_u64().unwrap_or(0) >= 2,
            "expected canonical tastemaker findings on violating Rust fixture, got {:?}",
            summary["rows_emitted"]
        );
    }

    #[test]
    fn r6_08_rejected_python_preserves_refusal_accounting_with_ple2502_findings_and_warm_cache() {
        // Codex R6.08 reproduction:
        //   1. `if True print(1)` -> refused=1, evaluated=0, rows=0
        //   2. `if True print(1) # \u{202e}` -> refused=1, evaluated=0, rows=1 (PLE2502!)
        //   3. `if True print(1) # \u{202e} # noqa: PLE2502` -> refused=1, evaluated=0, rows=0
        // Verified identically on BOTH cold run AND warm-cache replay!
        let cases = [
            ("plain_syntax_error", "if True print(1)\n", 0_u64),
            (
                "syntax_error_with_ple2502",
                "if True print(1) # \u{202e}x\n",
                1_u64,
            ),
            (
                "syntax_error_with_suppressed_ple2502",
                "if True print(1) # \u{202e}x  # noqa: PLE2502\n",
                0_u64,
            ),
        ];

        for (label, source, expected_rows) in cases {
            let tmp = tempfile::tempdir().expect("tempdir");
            let repo = tmp.path().join("repo");
            let cache_dir = tmp.path().join("cache");
            fs::create_dir_all(&repo).expect("mkdir");
            fs::write(repo.join("bad.py"), source).expect("write bad.py");

            let req_path = tmp.path().join("req.json");
            fs::write(
                &req_path,
                serde_json::json!({
                    "selected_rules": ["PLE2502"],
                    "files": ["bad.py"]
                })
                .to_string(),
            )
            .expect("write req");

            let args: Vec<String> = [
                "--mode",
                "python",
                "--repo-root",
                &repo.display().to_string(),
                "--request-json",
                &req_path.display().to_string(),
                "--cache-dir",
                &cache_dir.display().to_string(),
                "--warm-second-pass",
                "--workers",
                "1",
            ]
            .into_iter()
            .map(String::from)
            .collect();

            let lines =
                run_cli_args_to_json(&args).unwrap_or_else(|err| panic!("{label}: failed: {err}"));
            assert_eq!(lines.len(), 2, "{label}: expected cold + warm summaries");

            let cold: serde_json::Value = serde_json::from_str(&lines[0]).expect("parse cold");
            let warm: serde_json::Value = serde_json::from_str(&lines[1]).expect("parse warm");

            for (pass, summary) in [("cold", &cold), ("warm", &warm)] {
                assert_eq!(
                    summary["tally_refused_files"].as_u64(),
                    Some(1),
                    "{label}/{pass}: refused files must be 1 regardless of lexical hits/suppression"
                );
                assert_eq!(
                    summary["tally_refused"].as_u64(),
                    Some(1),
                    "{label}/{pass}: tally_refused must be 1"
                );
                assert_eq!(
                    summary["tally_evaluated"].as_u64(),
                    Some(0),
                    "{label}/{pass}: rejected file must never count as evaluated"
                );
                assert_eq!(
                    summary["refused_files"],
                    serde_json::json!(["bad.py"]),
                    "{label}/{pass}: refused_files must contain bad.py"
                );
                assert_eq!(
                    summary["rows_emitted"].as_u64(),
                    Some(expected_rows),
                    "{label}/{pass}: unexpected finding count"
                );
            }
            assert_eq!(warm["cache_replayed"].as_u64(), Some(1));
            assert_eq!(cold["sha256_all"], warm["sha256_all"]);
            assert_eq!(cold["sha256_dedup"], warm["sha256_dedup"]);
        }
    }

    #[test]
    fn r6_25_rejects_aliased_duplicate_paths_and_empty_exported_corpus() {
        // Direct ensure_unique_paths rejects lexical aliases (`./foo.rs`, `a//b.rs`, `a/./b.rs`).
        assert!(ensure_unique_paths(["foo.rs", "./foo.rs"]).is_err());
        assert!(ensure_unique_paths(["a/b.rs", "a//b.rs"]).is_err());
        assert!(ensure_unique_paths(["a/b.rs", "a/c/../b.rs"]).is_err());

        // CLI `--files-list` rejects `gate.rs` + `./gate.rs` (exact Codex R6.25 repro).
        let tmp = tempfile::tempdir().expect("tempdir");
        let repo = tmp.path().join("repo");
        fs::create_dir_all(repo.join("src")).expect("mkdir");
        fs::write(repo.join("src/gate.rs"), "pub fn f() {}\n").expect("write");
        let list = tmp.path().join("files.list");
        fs::write(&list, "src/gate.rs\n./src/gate.rs\n").expect("write list");
        let args: Vec<String> = [
            "--mode",
            "rust",
            "--repo-root",
            &repo.display().to_string(),
            "--files-list",
            &list.display().to_string(),
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let dup_err = run_cli_args_to_json(&args).expect_err("aliased duplicate must fail");
        assert!(
            dup_err.contains("duplicate") && dup_err.contains("src/gate.rs"),
            "unexpected error: {dup_err}"
        );

        // Exported tastemaker pack with empty `corpus_files` must fail loudly (never fall back
        // to walking `.rs` files in `repo_root`).
        let empty_pack = tmp.path().join("empty_corpus.json");
        fs::write(
            &empty_pack,
            serde_json::json!({
                "corpus_files": [],
                "placed": [],
                "beside": [],
                "rules": [{
                    "id": "tm/r",
                    "category": "rule",
                    "query": "match n: \"fn\"; emit n;"
                }]
            })
            .to_string(),
        )
        .expect("write empty pack");
        let empty_args: Vec<String> = [
            "--mode",
            "tastemaker",
            "--repo-root",
            &repo.display().to_string(),
            "--tastemaker-pack",
            &empty_pack.display().to_string(),
            "--subset",
            "placed",
            "--workers",
            "1",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let empty_err =
            run_cli_args_to_json(&empty_args).expect_err("empty exported corpus_files must fail");
        assert!(
            empty_err.contains("empty `corpus_files`"),
            "unexpected empty corpus error: {empty_err}"
        );
    }

    #[test]
    fn r6_28_summarize_batch_fails_closed_on_shared_arc_and_merge_remaps_in_place() {
        // 1. Leaked Arc (`strong_count == 2`) in `ChunkHits::Shared` MUST fail closed in both
        //    single-chunk and multi-chunk paths (never silently clone!).
        let shared = Arc::new(vec![(0_u32, 10_u32, 15_u32), (0_u32, 0_u32, 5_u32)]);
        let _extra_ref = Arc::clone(&shared);
        let meta_one = PassMeta {
            pass_name: "fail-closed",
            rules_loaded: 1,
            files_listed: 1,
            files_selected: 1,
            emit_findings_stderr: false,
            dump_unsorted_jsonl: None,
            dump_jsonl: None,
            dump_dedup_jsonl: None,
        };
        let err_single = summarize_batch(
            NativeBatch {
                rules: vec!["R0".to_owned()],
                files: vec!["a.rs".to_owned()],
                processed_paths: vec!["a.rs".to_owned()],
                live_paths: vec!["a.rs".to_owned()],
                replayed_paths: Vec::new(),
                chunks: vec![(0, ChunkHits::Shared(Arc::clone(&shared)))],
                workers: 1,
                files_processed: 1,
                ..NativeBatch::default()
            },
            &meta_one,
        )
        .err()
        .expect("shared Arc in single-chunk summarize_batch must fail closed");
        assert!(
            err_single.contains("zero-copy ownership invariant violated"),
            "{err_single}"
        );

        let meta_two = PassMeta {
            files_listed: 2,
            files_selected: 2,
            ..meta_one
        };
        let err_multi = summarize_batch(
            NativeBatch {
                rules: vec!["R0".to_owned()],
                files: vec!["a.rs".to_owned(), "b.rs".to_owned()],
                processed_paths: vec!["a.rs".to_owned(), "b.rs".to_owned()],
                live_paths: vec!["a.rs".to_owned(), "b.rs".to_owned()],
                replayed_paths: Vec::new(),
                chunks: vec![
                    (0, ChunkHits::Owned(vec![(0, 0, 2)])),
                    (1, ChunkHits::Shared(shared)),
                ],
                workers: 1,
                files_processed: 2,
                ..NativeBatch::default()
            },
            &meta_two,
        )
        .err()
        .expect("shared Arc in multi-chunk summarize_batch must fail closed");
        assert!(
            err_multi.contains("zero-copy ownership invariant violated"),
            "{err_multi}"
        );
        drop(_extra_ref);

        // 2. `NativeBatch::merge` remaps secondary-batch chunks IN-PLACE without cloning the
        //    100,000-hit vector (~1.2 MiB).
        let big_hits: Vec<HitTuple> = (0_u32..100_000_u32)
            .map(|i| (0, i * 4, i * 4 + 2))
            .collect();
        let mut first = NativeBatch {
            rules: vec!["PY001".to_owned()],
            files: vec!["a.py".to_owned()],
            processed_paths: vec!["a.py".to_owned()],
            live_paths: vec!["a.py".to_owned()],
            replayed_paths: Vec::new(),
            chunks: vec![(0, ChunkHits::Owned(vec![(0, 0, 1)]))],
            workers: 1,
            files_processed: 1,
            ..NativeBatch::default()
        };
        let second = NativeBatch {
            rules: vec!["RS001".to_owned()],
            files: vec!["b.rs".to_owned()],
            processed_paths: vec!["b.rs".to_owned()],
            live_paths: vec!["b.rs".to_owned()],
            replayed_paths: Vec::new(),
            chunks: vec![(0, ChunkHits::Shared(Arc::new(big_hits)))],
            workers: 1,
            files_processed: 1,
            ..NativeBatch::default()
        };
        let merge_alloc_bytes = {
            let _guard = AllocTrackingGuard::enable();
            let (_, before) = exclusive::thread_alloc_totals();
            first.merge(second).expect("in-place merge");
            let (_, after) = exclusive::thread_alloc_totals();
            after.wrapping_sub(before)
        };
        assert!(
            merge_alloc_bytes < 64 * 1024,
            "NativeBatch::merge allocated {merge_alloc_bytes} bytes when remapping a 1.2 MiB secondary chunk; expected < 64 KiB (in-place zero-copy remap)"
        );
        // Verify rule ordinal was remapped in-place from 0 -> 1.
        match &first.chunks[1].1 {
            ChunkHits::Owned(hits) => {
                assert_eq!(hits.len(), 100_000);
                assert_eq!(hits[0].0, 1);
                assert_eq!(hits[99_999].0, 1);
            }
            _ => panic!("expected owned remapped chunk"),
        }
    }
}

macro_rules! run_structural_pack {
    ($cli:expr, $request:expr, $provider:expr, $language:expr, $pack:expr, $prefix:expr, $kit:expr) => {{
        let provider = $provider;
        let beside_map: std::collections::BTreeMap<&str, &str> = $request
            .beside
            .iter()
            .map(|(p, text)| (p.as_str(), text.as_str()))
            .collect();
        let prep = $crate::structural::prepare_pack(
            $cli,
            $request,
            &beside_map,
            $language,
            $pack,
            $prefix,
        )?;
        let runner = prep
            .sdk_settings
            .bind_instrumented(&provider, &prep.loader, &prep.sink, $kit);
        let exec = $crate::structural::execute_pack(
            $cli,
            $request,
            &runner,
            prep.pack_spec,
            prep.stream_files,
            &prep.loader,
            &prep.sink,
        );
        drop(runner);
        $crate::structural::finalize_pack(
            $request,
            prep.owners,
            prep.workers,
            (prep.start, prep.cpu),
            exec?,
            prep.loader,
            prep.sink,
        )
    }};
}
pub(crate) use run_structural_pack;

/// Exercise parser through publication with a registered production provider.
pub(crate) mod structural {
    use super::*;
    use ryo_python::settings::Settings;
    use ryo_sdk::query::{
        BatchBytes, BatchCache, BatchPath, CacheDisposition, CacheLoadOutcome, ExecutionWorkers,
        FileContextMeta, FileDelivery, FileIndex, FileLoaderServicePort, Flag, LoadedSourceFile,
        ProfileRecording, ProgramProfile, ProviderName, QueryModule, QueryPackSpec, QuerySetting,
        QuerySinkServicePort, RecordedProfile, RuleSource, RunEntryServicePort, RunError,
        ScreeningPolicy, SdkByteCount, SdkFileModule, SdkHitChunk, SdkModuleName, SdkModuleSource,
        SdkRuleName, SdkRuleSource, SdkSettingKey, SdkSettingValue, SdkSettings, StreamFileEntry,
        StreamRunReport, StreamRunRequest, SyntaxAcceptance,
    };

    fn current_binary_digest_hex() -> Result<String, String> {
        static DIGEST: OnceLock<Result<String, String>> = OnceLock::new();
        DIGEST
            .get_or_init(|| {
                let exe = std::env::current_exe().map_err(|err| {
                    format_error(format_args!("failed to resolve current_exe: {err}"))
                })?;
                let mut file = fs::File::open(&exe).map_err(|err| {
                    format_error(format_args!("failed to open {}: {err}", exe.display()))
                })?;
                let mut hasher = Sha256::new();
                std::io::copy(&mut file, &mut hasher).map_err(|err| {
                    format_error(format_args!("failed to hash {}: {err}", exe.display()))
                })?;
                Ok(hex_digest(&hasher.finalize()))
            })
            .clone()
    }

    pub(super) fn run<K: Instruments>(
        cli: &Cli,
        language: PackLanguage,
        py_target: &str,
        request: &PackRequest,
        kit: K,
    ) -> Result<NativeBatch, String> {
        match language {
            PackLanguage::Typescript => run_structural_pack!(
                cli,
                request,
                ryo_typescript::factory::new(kit.clone()),
                "typescript",
                &all_packs::resolve_pack_dir(cli, PackLanguage::Typescript),
                "typescript/oxlint",
                kit
            ),
            PackLanguage::Python => run_structural_pack!(
                cli,
                request,
                ryo_python::factory::new(kit.clone(), Settings::new(python_target(py_target)?)),
                "python",
                &all_packs::resolve_pack_dir(cli, PackLanguage::Python),
                "python/ruff",
                kit
            ),
            PackLanguage::Rust => run_structural_pack!(
                cli,
                request,
                ryo_rust::factory::new(kit.clone()),
                "rust",
                &all_packs::resolve_pack_dir(cli, PackLanguage::Rust),
                "rust/clippy",
                kit
            ),
            PackLanguage::Tastemaker => {
                let module_dir = all_packs::resolve_pack_module_dir(cli, PackLanguage::Tastemaker);
                if tastemaker_p3::requires_p3_multi_stage(request)? {
                    tastemaker_p3::run_tastemaker_p3(cli, py_target, request, &module_dir, kit)
                } else {
                    run_structural_pack!(
                        cli,
                        request,
                        ryo_rust::factory::new(kit.clone()),
                        "rust",
                        &module_dir,
                        "rust/tastemaker",
                        kit
                    )
                }
            }
            other => all_packs::run_extended_language(cli, other, request, kit),
        }
    }

    pub(crate) struct DiskPackLoader<'a, 'b> {
        root: &'a Path,
        beside: &'b BTreeMap<&'a str, &'a str>,
        is_python_ruff: bool,
        init_cache: Mutex<BTreeMap<PathBuf, bool>>,
        unread: Mutex<(usize, Vec<String>)>,
        io_error: Mutex<Option<String>>,
    }

    impl DiskPackLoader<'_, '_> {
        fn python_module_path(&self, rel_file: &str) -> String {
            let full = self.root.join(rel_file);
            let stem = match full.file_stem().and_then(|s| s.to_str()) {
                Some(s) if !s.is_empty() => s,
                _ => return String::new(),
            };
            let Some(parent_dir) = full.parent() else {
                return String::new();
            };
            let mut cache = self
                .init_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let mut parts: Vec<&str> = Vec::with_capacity(8);
            parts.push(stem);
            let mut init_probe = PathBuf::with_capacity(full.as_os_str().len() + 16);
            for dir in parent_dir.ancestors() {
                let has_init = if let Some(&cached) = cache.get(dir) {
                    cached
                } else {
                    init_probe.clear();
                    init_probe.push(dir);
                    init_probe.push("__init__.py");
                    let present = init_probe.is_file();
                    cache.insert(dir.to_path_buf(), present);
                    present
                };
                if !has_init {
                    break;
                }
                if let Some(name) = dir.file_name().and_then(|s| s.to_str()) {
                    parts.push(name);
                } else {
                    break;
                }
                if dir == self.root {
                    break;
                }
            }
            if parts.len() <= 1 {
                return String::new();
            }
            parts.reverse();
            parts.join(".")
        }
    }

    impl FileLoaderServicePort for &DiskPackLoader<'_, '_> {
        fn load_file(
            &self,
            _index: FileIndex,
            path: &BatchPath,
        ) -> Result<LoadedSourceFile, RunError> {
            let file = path.0.as_str();
            let full_path = self.root.join(file);
            let mut executable = Flag::Lowered;
            let mut readable = Flag::Raised;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                if let Ok(meta) = fs::metadata(&full_path)
                    && (meta.permissions().mode() & 0o111) != 0
                {
                    executable = Flag::Raised;
                }
            }
            let bytes = if let Some(&edited) = self.beside.get(file) {
                edited.as_bytes().to_vec()
            } else {
                match read_bytes_capped(&full_path) {
                    Ok(content) => content,
                    Err(_) if self.is_python_ruff => {
                        readable = Flag::Lowered;
                        let mut guard = self.unread.lock().unwrap_or_else(PoisonError::into_inner);
                        guard.0 += 1;
                        if guard.1.len() < 16 {
                            guard.1.push(file.to_owned());
                        }
                        Vec::new()
                    }
                    Err(err) => {
                        let mut guard =
                            self.io_error.lock().unwrap_or_else(PoisonError::into_inner);
                        if guard.is_none() {
                            *guard = Some(format_error(format_args!("{file}: {err}")));
                        }
                        return Err(RunError::LoaderFailed);
                    }
                }
            };
            let module = if self.is_python_ruff {
                self.python_module_path(file)
            } else {
                String::new()
            };
            Ok(LoadedSourceFile {
                loaded_source: BatchBytes(bytes),
                loaded_meta: FileContextMeta {
                    executable,
                    readable,
                    module: SdkFileModule(module.into_boxed_str()),
                },
            })
        }
    }

    #[derive(Default)]
    struct SinkState {
        chunks: Vec<(usize, FileHitChunk)>,
        source_bytes: u64,
        refused_files: Vec<String>,
        file_stats: Vec<(String, f64, usize, usize, usize)>,
    }

    impl SinkState {
        /// Each file streams its chunks in order, even when workers interleave files.
        fn record_chunk(&mut self, chunk: FileHitChunk) {
            self.chunks.push((self.chunks.len(), chunk));
        }

        /// Preserve publication order within each file when grouping worker output.
        fn ordered_chunks(&mut self) -> Vec<FileHitChunk> {
            let mut chunks = std::mem::take(&mut self.chunks);
            chunks.sort_unstable_by_key(|(ordinal, (file, _))| (*file, *ordinal));
            chunks.into_iter().map(|(_, chunk)| chunk).collect()
        }
    }

    pub(crate) struct Sha256SpillSink {
        buffered_hits: AtomicUsize,
        spill_store: OnceLock<Result<spill::HitSpillStore, String>>,
        state: Mutex<SinkState>,
        profile_ryoql: bool,
        sink_error: Mutex<Option<String>>,
    }

    impl Sha256SpillSink {
        fn record_error(&self, msg: String) -> RunError {
            let mut guard = self
                .sink_error
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if guard.is_none() {
                *guard = Some(msg);
            }
            RunError::SinkFailed
        }

        fn spill_or_buffer_hits(
            &self,
            file_idx_u32: u32,
            hits: SdkHitChunk<'_>,
        ) -> Result<Option<FileHitChunk>, RunError> {
            if hits.0.is_empty() {
                return Ok(None);
            }
            let mut compact: Vec<HitTuple> = Vec::with_capacity(hits.0.len());
            let mut overflow = false;
            for hit in hits.0 {
                match u32::try_from(hit.rule.0) {
                    Ok(rule_idx) => compact.push((rule_idx, hit.start.0, hit.end.0)),
                    Err(_) => {
                        overflow = true;
                        break;
                    }
                }
            }
            if overflow {
                return Err(self.record_error(String::from("rule index exceeds u32::MAX")));
            }
            let prev_buf = self
                .buffered_hits
                .fetch_add(compact.len(), Ordering::Relaxed);
            if prev_buf.saturating_add(compact.len()) > HIT_RAM_SPILL_THRESHOLD {
                let store = self
                    .spill_store
                    .get_or_init(spill::HitSpillStore::new)
                    .as_ref()
                    .map_err(|err| self.record_error(err.clone()))?;
                let slice = store
                    .append_hits(&compact)
                    .map_err(|err| self.record_error(err))?;
                drop(compact);
                Ok(Some((file_idx_u32, ChunkHits::Disk(slice))))
            } else {
                Ok(Some((file_idx_u32, ChunkHits::Owned(compact))))
            }
        }
    }

    impl QuerySinkServicePort for &Sha256SpillSink {
        fn on_file_chunk(
            &self,
            file_index: FileIndex,
            hits: SdkHitChunk<'_>,
        ) -> Result<(), RunError> {
            let file_idx_u32 = u32::try_from(file_index.0)
                .map_err(|_| self.record_error(String::from("file index exceeds u32::MAX")))?;
            if let Some(item) = self.spill_or_buffer_hits(file_idx_u32, hits)? {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                state.record_chunk(item);
            }
            Ok(())
        }

        fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
            let file_idx_u32 = u32::try_from(delivery.delivery_index.0)
                .map_err(|_| self.record_error(String::from("file index exceeds u32::MAX")))?;
            let chunk =
                self.spill_or_buffer_hits(file_idx_u32, SdkHitChunk(&delivery.delivery_hits))?;
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.source_bytes = state.source_bytes.saturating_add(delivery.source_bytes.0);
            if delivery.acceptance == SyntaxAcceptance::Rejected {
                state.refused_files.push(delivery.delivery_path.0.clone());
            }
            if self.profile_ryoql && delivery.cache_disposition == CacheDisposition::Live {
                state.file_stats.push((
                    delivery.delivery_path.0,
                    delivery.wall_ns.0 as f64 / 1_000_000.0,
                    delivery.delivery_nodes.0,
                    delivery.delivery_dispatches.0,
                    delivery.delivery_structural_hits.0,
                ));
            }
            if let Some(item) = chunk {
                state.record_chunk(item);
            }
            Ok(())
        }
    }

    pub(crate) struct PreparedPack<'a, 'b> {
        pub(crate) sdk_settings: SdkSettings,
        pub(crate) pack_spec: QueryPackSpec,
        pub(crate) owners: Vec<String>,
        pub(crate) workers: usize,
        pub(crate) start: Instant,
        pub(crate) cpu: ProcessTime,
        pub(crate) stream_files: Vec<StreamFileEntry>,
        pub(crate) loader: DiskPackLoader<'a, 'b>,
        pub(crate) sink: Sha256SpillSink,
    }

    pub(crate) enum ExecutedPack {
        Empty,
        Streamed {
            report: Box<StreamRunReport>,
            program_profile: Box<ProgramProfile>,
            kind_names: Vec<String>,
        },
    }

    pub(crate) fn prepare_pack<'a, 'b>(
        cli: &Cli,
        request: &'a PackRequest,
        beside_map: &'b BTreeMap<&'a str, &'a str>,
        language: &str,
        pack: &Path,
        prefix: &str,
    ) -> Result<PreparedPack<'a, 'b>, String> {
        let paths: Vec<&str> = request.files.iter().map(String::as_str).collect();
        ensure_unique_paths(paths.iter().copied())?;
        if cli.workers == 0 {
            return Err("workers must be positive".into());
        }
        let workers = cli.workers.min(paths.len().max(1));
        let overrides = load_request_json(cli.request_json.as_deref())?;
        let module_map = module_paths(
            pack,
            overrides.as_ref().and_then(|r| r.query_modules.as_ref()),
            Some(prefix),
        )?;
        let mut modules: Vec<QueryModule> = Vec::with_capacity(module_map.len());
        let mut mod_err_buf = String::with_capacity(96);
        for (name, path) in module_map {
            let file = pack.join(path);
            let body = match read_to_string_capped(&file) {
                Ok(body) => body,
                Err(err) => {
                    mod_err_buf.clear();
                    write!(&mut mod_err_buf, "{} {err}", file.display()).unwrap_or(());
                    return Err(mod_err_buf);
                }
            };
            modules.push(QueryModule {
                module_name: SdkModuleName(name),
                module_source: SdkModuleSource(body),
            });
        }
        modules.sort_unstable_by(|a, b| a.module_name.0.cmp(&b.module_name.0));
        let start = Instant::now();
        let cpu = ProcessTime::now();
        let mut settings = vec![QuerySetting {
            setting_key: SdkSettingKey(String::from("pack_prefix")),
            setting_value: SdkSettingValue(prefix.to_owned()),
        }];
        if cli.cache_dir.is_some() {
            settings.push(QuerySetting {
                setting_key: SdkSettingKey(String::from("binary_sha256")),
                setting_value: SdkSettingValue(current_binary_digest_hex().map_err(|err| {
                    format_error(format_args!("warm cache binary digest failed: {err}"))
                })?),
            });
        }
        let owners: Vec<String> = request.rules.keys().cloned().collect();
        let pack_spec = QueryPackSpec {
            pack_rules: request
                .rules
                .iter()
                .map(|(name, source)| RuleSource {
                    rule_name: SdkRuleName(String::from(name.as_str())),
                    rule_source: SdkRuleSource(String::from(source.as_str())),
                })
                .collect(),
            pack_settings: settings,
        };
        let exec_workers = if workers <= 1 {
            ExecutionWorkers::Single
        } else {
            let nz =
                NonZeroUsize::new(workers).ok_or_else(|| String::from("workers must be > 0"))?;
            ExecutionWorkers::Parallel(nz)
        };
        let cache = match cli.cache_dir.as_deref() {
            Some(dir) => BatchCache::Directory(dir.to_path_buf()),
            None => BatchCache::Off,
        };
        let stream_files: Vec<StreamFileEntry> = paths
            .iter()
            .map(|&file| {
                let estimated_bytes = if let Some(&edited) = beside_map.get(file) {
                    u64::try_from(edited.len())
                        .map_err(|e| format_error(format_args!("edited file size overflow: {e}")))?
                } else if workers > 1 {
                    fs::metadata(request.root.join(file))
                        .map(|m| m.len())
                        .unwrap_or(0)
                } else {
                    0
                };
                Ok(StreamFileEntry {
                    stream_path: BatchPath(file.to_owned()),
                    estimated_bytes: SdkByteCount(estimated_bytes),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let sdk_settings = SdkSettings {
            provider_name: ProviderName(language.to_owned()),
            workers: exec_workers,
            cache,
            // Refusal counts cover every selected file, including files with no admitted rules.
            screening: ScreeningPolicy::Diagnosed,
            modules,
        };
        let loader = DiskPackLoader {
            root: &request.root,
            beside: beside_map,
            is_python_ruff: prefix == "python/ruff",
            init_cache: Mutex::new(BTreeMap::new()),
            unread: Mutex::new((0, Vec::new())),
            io_error: Mutex::new(None),
        };
        let sink = Sha256SpillSink {
            buffered_hits: AtomicUsize::new(0),
            spill_store: OnceLock::new(),
            state: Mutex::new(SinkState::default()),
            profile_ryoql: cli.profile_ryoql,
            sink_error: Mutex::new(None),
        };
        Ok(PreparedPack {
            sdk_settings,
            pack_spec,
            owners,
            workers,
            start,
            cpu,
            stream_files,
            loader,
            sink,
        })
    }

    pub(crate) fn execute_pack<R: RunEntryServicePort>(
        cli: &Cli,
        request: &PackRequest,
        runner: &R,
        pack_spec: QueryPackSpec,
        stream_files: Vec<StreamFileEntry>,
        loader: &DiskPackLoader<'_, '_>,
        sink: &Sha256SpillSink,
    ) -> Result<ExecutedPack, String> {
        let compiled = runner
            .compile(pack_spec)
            .map_err(|err| format_error(format_args!("compile {err}")))?;
        let program_profile = compiled.compiled_profile.clone();
        let kind_names: Vec<String> = compiled
            .compiled_kind_names
            .iter()
            .map(|name| name.0.as_ref().to_owned())
            .collect();
        if request.files.is_empty() {
            return Ok(ExecutedPack::Empty);
        }
        let stream_req = StreamRunRequest {
            stream_program: compiled,
            stream_files,
            stream_recording: if cli.profile_ryoql {
                ProfileRecording::On
            } else {
                ProfileRecording::Off
            },
        };
        let report = match runner.run_stream(stream_req) {
            Ok(report) => report,
            Err(RunError::LoaderFailed) => {
                if let Some(msg) = loader
                    .io_error
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
                {
                    return Err(msg);
                }
                return Err(String::from("file loader failed"));
            }
            Err(RunError::SinkFailed) => {
                if let Some(msg) = sink
                    .sink_error
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone()
                {
                    return Err(msg);
                }
                return Err(String::from("streaming sink failed"));
            }
            Err(err) => return Err(err.to_string()),
        };
        Ok(ExecutedPack::Streamed {
            report: Box::new(report),
            program_profile: Box::new(program_profile),
            kind_names,
        })
    }

    pub(crate) fn finalize_pack(
        request: &PackRequest,
        owners: Vec<String>,
        workers: usize,
        (start, cpu): (Instant, ProcessTime),
        executed: ExecutedPack,
        loader: DiskPackLoader<'_, '_>,
        sink: Sha256SpillSink,
    ) -> Result<NativeBatch, String> {
        let (report, program_profile, kind_names) = match executed {
            ExecutedPack::Empty => {
                return Ok(NativeBatch {
                    rules: owners,
                    files: Vec::new(),
                    processed_paths: Vec::new(),
                    live_paths: Vec::new(),
                    replayed_paths: Vec::new(),
                    chunks: Vec::new(),
                    workers,
                    files_processed: 0,
                    cache_replayed: 0,
                    source_bytes: 0,
                    unread: 0,
                    unread_samples: Vec::new(),
                    refused: 0,
                    live_refused: 0,
                    refused_files: Vec::new(),
                    warm_cache_loaded: 0,
                    warm_cache_created: 0,
                    wall_ms: start.elapsed().as_secs_f64() * 1000.,
                    cpu_ms: cpu.elapsed().as_secs_f64() * 1000.,
                });
            }
            ExecutedPack::Streamed {
                report,
                program_profile,
                kind_names,
            } => (*report, *program_profile, kind_names),
        };

        let paths = &request.files;
        let (warm_cache_loaded, warm_cache_created) = match report.stream_cache_load {
            CacheLoadOutcome::Disabled => (0, 0),
            CacheLoadOutcome::Created => (0, 1),
            CacheLoadOutcome::Loaded => (1, 0),
        };
        let (unread, unread_samples) = loader
            .unread
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let mut state = sink
            .state
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let all_chunks = state.ordered_chunks();
        let SinkState {
            source_bytes,
            mut refused_files,
            file_stats: mut all_file_stats,
            ..
        } = state;

        let mut seen_indices = vec![false; paths.len()];
        let mut idx_err_buf = String::with_capacity(128);
        for idx in &report.stream_live_indices {
            if idx.0 >= paths.len() || seen_indices[idx.0] {
                idx_err_buf.clear();
                write!(
                    &mut idx_err_buf,
                    "worker processed invalid or duplicate live file index {} (len={})",
                    idx.0,
                    paths.len()
                )
                .unwrap_or(());
                return Err(idx_err_buf);
            }
            seen_indices[idx.0] = true;
        }
        for idx in &report.stream_replayed_indices {
            if idx.0 >= paths.len() || seen_indices[idx.0] {
                idx_err_buf.clear();
                write!(
                    &mut idx_err_buf,
                    "worker processed invalid or duplicate replayed file index {} (len={})",
                    idx.0,
                    paths.len()
                )
                .unwrap_or(());
                return Err(idx_err_buf);
            }
            seen_indices[idx.0] = true;
        }
        let total_seen = report.stream_live_indices.len() + report.stream_replayed_indices.len();
        if total_seen != paths.len() {
            return Err(format_error(format_args!(
                "incomplete worker execution: processed {} of {} selected files",
                total_seen,
                paths.len()
            )));
        }
        let mut live_paths: Vec<String> = report
            .stream_live_indices
            .iter()
            .map(|idx| String::from(request.files[idx.0].as_str()))
            .collect();
        let mut replayed_paths: Vec<String> = report
            .stream_replayed_indices
            .iter()
            .map(|idx| String::from(request.files[idx.0].as_str()))
            .collect();
        let mut processed_paths: Vec<String> = report
            .stream_live_indices
            .iter()
            .chain(report.stream_replayed_indices.iter())
            .map(|idx| String::from(request.files[idx.0].as_str()))
            .collect();
        processed_paths.sort_unstable();
        live_paths.sort_unstable();
        replayed_paths.sort_unstable();
        refused_files.sort_unstable();
        refused_files.dedup();

        if let RecordedProfile::Recorded(total_prof) = &report.stream_profile {
            let sp = &program_profile;
            eprintln!(
                "[RYOQL EXPLAIN] rules={} clauses={} screened={} unscreened={} token_roots={} keyed_sibs={} unkeyed_sibs={} descendants={} ancestors={} cfg={} max_anchor_fanout={} pushed_facts={} unpushed_facts={}",
                sp.rules.0,
                sp.clauses.0,
                sp.screened_clauses.0,
                sp.unscreened_clauses.0,
                sp.token_root_clauses.0,
                sp.keyed_sibling_edges.0,
                sp.unkeyed_sibling_edges.0,
                sp.descendant_edges.0,
                sp.ancestor_edges.0,
                sp.cfg_needing_clauses.0,
                sp.max_anchor_fanout.0,
                sp.pushed_fact_predicates.0,
                sp.unpushed_fact_predicates.0
            );
            let fanout_summary: Vec<String> = sp
                .high_fanout_kinds
                .iter()
                .map(|f| {
                    let name = match kind_names.get(usize::from(u16::from(f.kind))) {
                        Some(s) => s.as_str(),
                        None => "?",
                    };
                    let mut entry = String::with_capacity(name.len() + 16);
                    write!(&mut entry, "{name}:{}", f.clauses.0).unwrap_or(());
                    entry
                })
                .collect();
            eprintln!("[RYOQL EXPLAIN] high_fanout_kinds: {:?}", fanout_summary);
            let shared_summary: Vec<String> = sp
                .shared_prefix_groups
                .iter()
                .map(|g| {
                    let name = match kind_names.get(usize::from(u16::from(g.root_kind))) {
                        Some(s) => s.as_str(),
                        None => "?",
                    };
                    let mut entry = String::with_capacity(name.len() + 32);
                    write!(&mut entry, "{name}:{:?}:{}", g.first_step, g.clause_count.0)
                        .unwrap_or(());
                    entry
                })
                .collect();
            eprintln!("[RYOQL EXPLAIN] shared_prefix_groups: {:?}", shared_summary);
            let sc = sp.screen_summary;
            eprintln!(
                "[RYOQL EXPLAIN] screen_roi: screened={} unscreened={} lit_lanes={} (chunks={} bytes={} finders={}) gen_rx_chunks={} (pats={}) ci_rx_chunks={} pruned_lit={} lazy_rec={} pruned_rx={}",
                sc.screened_clauses.0,
                sc.unscreened_clauses.0,
                sc.literal_lanes.0,
                sc.literal_chunks.0,
                sc.literal_single_bytes.0,
                sc.literal_finders.0,
                sc.general_regex_chunks.0,
                sc.general_regex_patterns.0,
                sc.ci_regex_chunks.0,
                sc.pruned_literal_clauses.0,
                sc.lazy_recovered_clauses.0,
                sc.pruned_regex_clauses.0,
            );
            let dc = &sp.dag_coverage;
            let unfused_summary: Vec<String> = dc
                .unfused_dag_required
                .iter()
                .map(|entry| {
                    let rule = match owners.get(entry.rule.0) {
                        Some(s) => s.as_str(),
                        None => "?",
                    };
                    let mut label = String::with_capacity(rule.len() + 32);
                    write!(
                        &mut label,
                        "{rule}[{}]:{:?}",
                        entry.clause_in_rule.0, entry.op
                    )
                    .unwrap_or(());
                    label
                })
                .collect();
            eprintln!(
                "[RYOQL EXPLAIN] dag_coverage: direct={} resume={} matcher={} unfused_dag_required({})={:?}",
                dc.direct_leaf_entries.0,
                dc.resume_leaf_entries.0,
                dc.matcher_leaf_entries.0,
                dc.unfused_dag_required.len(),
                unfused_summary,
            );
            eprintln!(
                "[RYOQL EXPLAIN] compiled_rules({}): {:?}",
                owners.len(),
                owners
            );
            eprintln!(
                "[RYOQL EXPLAIN] unscreened_rules({}): {:?}",
                sp.unscreened_rules.len(),
                sp.unscreened_rules
                    .iter()
                    .map(|i| owners[i.0].as_str())
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "[RYOQL EXPLAIN] token_root_rules({}): {:?}",
                sp.token_root_rules.len(),
                sp.token_root_rules
                    .iter()
                    .map(|i| owners[i.0].as_str())
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "[RYOQL EXPLAIN] unkeyed_sib_rules({}): {:?}",
                sp.unkeyed_sibling_rules.len(),
                sp.unkeyed_sibling_rules
                    .iter()
                    .map(|i| owners[i.0].as_str())
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "[RYOQL EXPLAIN] descendant_rules({}): {:?}",
                sp.descendant_rules.len(),
                sp.descendant_rules
                    .iter()
                    .map(|i| owners[i.0].as_str())
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "[RYOQL EXPLAIN] cfg_rules({}): {:?}",
                sp.cfg_rules.len(),
                sp.cfg_rules
                    .iter()
                    .map(|i| owners[i.0].as_str())
                    .collect::<Vec<_>>()
            );
            eprintln!(
                "[RYOQL EXEC] files_seen={} screened_out={} parsed={} nodes={} dispatches={} hits={} emitted={}",
                total_prof.files_seen.0,
                total_prof.files_screened_out.0,
                total_prof.files_parsed.0,
                total_prof.nodes_visited.0,
                total_prof.anchor_dispatches.0,
                total_prof.structural_hits.0,
                total_prof.emitted_hits.0,
            );
            all_file_stats.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
            eprintln!("[RYOQL TOP FILES BY WALL_MS]");
            for (path, ms, nodes, d, h) in all_file_stats.iter().take(10) {
                eprintln!(
                    "  {:8.2}ms  nodes={:7} dispatches={:8} hits={:7}  {}",
                    ms, nodes, d, h, path
                );
            }
            all_file_stats.sort_unstable_by(|a, b| b.4.cmp(&a.4).then_with(|| b.1.total_cmp(&a.1)));
            eprintln!("[RYOQL TOP FILES BY HITS]");
            for (path, ms, nodes, d, h) in all_file_stats.iter().take(10) {
                eprintln!(
                    "  hits={:8} {:8.2}ms  nodes={:7} dispatches={:8}  {}",
                    h, ms, nodes, d, path
                );
            }
        }
        Ok(NativeBatch {
            rules: owners,
            files: request
                .files
                .iter()
                .map(|s| String::from(s.as_str()))
                .collect(),
            processed_paths,
            live_paths,
            replayed_paths,
            chunks: all_chunks,
            workers,
            files_processed: report.stream_stats.files_executed.0,
            cache_replayed: report.stream_stats.files_from_cache.0,
            source_bytes,
            unread,
            unread_samples,
            refused: report.stream_stats.files_rejected.0,
            live_refused: report.stream_stats.files_rejected_live.0,
            refused_files,
            warm_cache_loaded,
            warm_cache_created,
            wall_ms: start.elapsed().as_secs_f64() * 1000.,
            cpu_ms: cpu.elapsed().as_secs_f64() * 1000.,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use ryo_sdk::query::{CompiledQuery, DiagnosticSpan, MatchHit};
        use std::sync::Arc;

        fn standard_meta() -> FileContextMeta {
            FileContextMeta {
                executable: Flag::Lowered,
                readable: Flag::Raised,
                module: SdkFileModule(Box::from("")),
            }
        }

        #[test]
        fn file_order_preserves_each_workers_stream_across_chunk_boundaries() {
            let mut state = SinkState::default();
            for start in 0..64 {
                for file in [2, 0, 3, 1] {
                    state.record_chunk((file, ChunkHits::Owned(vec![(0, start, start + 1)])));
                }
            }
            let mut ordered = state.ordered_chunks().into_iter();
            for file in 0..4 {
                for start in 0..64 {
                    let Some((index, ChunkHits::Owned(rows))) = ordered.next() else {
                        panic!("missing file {file} chunk {start}");
                    };
                    assert_eq!(
                        (index, rows.as_slice()),
                        (file, [(0, start, start + 1)].as_slice())
                    );
                }
            }
            assert!(ordered.next().is_none());
        }

        struct SharedFileLoader {
            slot: Mutex<(Vec<u8>, FileContextMeta)>,
        }

        impl SharedFileLoader {
            fn new() -> Self {
                Self {
                    slot: Mutex::new((Vec::new(), standard_meta())),
                }
            }

            fn set(&self, bytes: &[u8], meta: FileContextMeta) {
                let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
                *guard = (bytes.to_vec(), meta);
            }
        }

        #[derive(Clone)]
        struct SharedFileLoaderHandle(Arc<SharedFileLoader>);

        impl FileLoaderServicePort for SharedFileLoaderHandle {
            fn load_file(
                &self,
                _index: FileIndex,
                _path: &BatchPath,
            ) -> Result<LoadedSourceFile, RunError> {
                let guard = self.0.slot.lock().unwrap_or_else(PoisonError::into_inner);
                Ok(LoadedSourceFile {
                    loaded_source: BatchBytes(guard.0.clone()),
                    loaded_meta: guard.1.clone(),
                })
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        struct TestHit {
            rule: usize,
            start: u32,
            end: u32,
        }

        type SingleFileResult = (SyntaxAcceptance, Vec<TestHit>, Vec<DiagnosticSpan>);

        #[derive(Default)]
        struct SharedFileSink {
            chunks: Mutex<Vec<TestHit>>,
            result: Mutex<Option<SingleFileResult>>,
        }

        #[derive(Clone)]
        struct SharedFileSinkHandle(Arc<SharedFileSink>);

        impl QuerySinkServicePort for SharedFileSinkHandle {
            fn on_file_chunk(
                &self,
                _file_index: FileIndex,
                hits: SdkHitChunk<'_>,
            ) -> Result<(), RunError> {
                let mut guard = self.0.chunks.lock().unwrap_or_else(PoisonError::into_inner);
                guard.extend(hits.0.iter().map(|h| TestHit {
                    rule: h.rule.0,
                    start: h.start.0,
                    end: h.end.0,
                }));
                Ok(())
            }

            fn on_file(&self, delivery: FileDelivery) -> Result<(), RunError> {
                let mut all_hits = std::mem::take(
                    &mut *self.0.chunks.lock().unwrap_or_else(PoisonError::into_inner),
                );
                all_hits.extend(
                    delivery
                        .delivery_hits
                        .into_iter()
                        .map(|h: MatchHit| TestHit {
                            rule: h.rule.0,
                            start: h.start.0,
                            end: h.end.0,
                        }),
                );
                *self.0.result.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some((delivery.acceptance, all_hits, delivery.delivery_diagnostics));
                Ok(())
            }
        }

        struct BoundTestRunner<R> {
            runner: R,
            compiled: CompiledQuery,
            loader: SharedFileLoaderHandle,
            sink: SharedFileSinkHandle,
        }

        impl<R: RunEntryServicePort> BoundTestRunner<R> {
            fn run_single(
                &self,
                path: &str,
                bytes: &[u8],
                meta: FileContextMeta,
            ) -> Result<SingleFileResult, RunError> {
                self.loader.0.set(bytes, meta);
                self.sink
                    .0
                    .chunks
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
                *self
                    .sink
                    .0
                    .result
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = None;
                let _report = self.runner.run_stream(StreamRunRequest {
                    stream_program: self.compiled.clone(),
                    stream_files: vec![StreamFileEntry {
                        stream_path: BatchPath(path.to_owned()),
                        estimated_bytes: SdkByteCount(
                            u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                        ),
                    }],
                    stream_recording: ProfileRecording::Off,
                })?;
                self.sink
                    .0
                    .result
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                    .ok_or(RunError::SinkFailed)
            }
        }

        macro_rules! compile_test_runner {
            ($worker:expr, $language:expr, $rules:expr, $modules:expr, $screening:expr) => {{
                let loader = SharedFileLoaderHandle(Arc::new(SharedFileLoader::new()));
                let sink = SharedFileSinkHandle(Arc::new(SharedFileSink::default()));
                let runner = ryo_sdk::factory::new(
                    SdkSettings {
                        provider_name: ProviderName($language.to_owned()),
                        workers: ExecutionWorkers::Single,
                        cache: BatchCache::Off,
                        screening: $screening,
                        modules: $modules,
                    },
                    &$worker,
                    loader.clone(),
                    sink.clone(),
                );
                let compiled = runner.compile(QueryPackSpec {
                    pack_rules: $rules
                        .iter()
                        .map(|(name, source): &(&str, &str)| RuleSource {
                            rule_name: SdkRuleName((*name).to_owned()),
                            rule_source: SdkRuleSource((*source).to_owned()),
                        })
                        .collect(),
                    pack_settings: Vec::new(),
                });
                compiled.map(|compiled| BoundTestRunner {
                    runner,
                    compiled,
                    loader,
                    sink,
                })
            }};
            ($worker:expr, $language:expr, $rules:expr, $modules:expr, $screening:expr, $kit:expr) => {{
                let loader = SharedFileLoaderHandle(Arc::new(SharedFileLoader::new()));
                let sink = SharedFileSinkHandle(Arc::new(SharedFileSink::default()));
                let runner = SdkSettings {
                    provider_name: ProviderName($language.to_owned()),
                    workers: ExecutionWorkers::Single,
                    cache: BatchCache::Off,
                    screening: $screening,
                    modules: $modules,
                }
                .bind_instrumented(&$worker, loader.clone(), sink.clone(), $kit);
                let compiled = runner.compile(QueryPackSpec {
                    pack_rules: $rules
                        .iter()
                        .map(|(name, source): &(&str, &str)| RuleSource {
                            rule_name: SdkRuleName((*name).to_owned()),
                            rule_source: SdkRuleSource((*source).to_owned()),
                        })
                        .collect(),
                    pack_settings: Vec::new(),
                });
                compiled.map(|compiled| BoundTestRunner {
                    runner,
                    compiled,
                    loader,
                    sink,
                })
            }};
        }

        struct TestPack<R> {
            pack: PathBuf,
            rules: Vec<String>,
            owners: Vec<String>,
            failures: Vec<String>,
            runner: R,
        }

        macro_rules! compile_cases_pack {
            ($worker:expr, $provider_lang:expr, $language:expr, $linter:expr, $kit:expr) => {{
                let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../../../projects/ryo/crates/languages/providers/adapters")
                    .join($language)
                    .join("benchmarks/linters")
                    .join($linter);
                let rules = discover_rule_names(&pack).unwrap();
                let mut modules = Vec::new();
                for entry in fs::read_dir(pack.join("fragments")).unwrap() {
                    let file = entry.unwrap().path();
                    let key = format!(
                        "{}/{}/{}",
                        $language,
                        $linter,
                        file.file_stem().unwrap().to_str().unwrap()
                    );
                    modules.push(QueryModule {
                        module_name: SdkModuleName(key),
                        module_source: SdkModuleSource(fs::read_to_string(&file).unwrap()),
                    });
                }
                let rule_texts: Vec<(String, String)> = rules
                    .iter()
                    .map(|name| {
                        (
                            name.clone(),
                            fs::read_to_string(pack.join("rules").join(name).join("query.ryoql"))
                                .unwrap(),
                        )
                    })
                    .collect();
                let rule_refs: Vec<(&str, &str)> = rule_texts
                    .iter()
                    .map(|(n, s)| (n.as_str(), s.as_str()))
                    .collect();
                let runner = compile_test_runner!(
                    *$worker,
                    $provider_lang,
                    &rule_refs,
                    modules,
                    ScreeningPolicy::Screened,
                    $kit
                )
                .expect("valid pack");
                TestPack {
                    pack,
                    owners: rules.clone(),
                    rules,
                    failures: Vec::new(),
                    runner,
                }
            }};
        }

        fn run_single_with_meta<R: RunEntryServicePort>(
            runner: &mut BoundTestRunner<R>,
            path: &str,
            bytes: &[u8],
            meta: FileContextMeta,
        ) -> Result<SingleFileResult, RunError> {
            runner.run_single(path, bytes, meta)
        }

        #[test]
        fn json_text_root_forbids_direct_and_expanded_ancestor_scans() {
            let worker = ryo_json::factory::new(InstrumentsOff);
            for query in [
                r#"match x: member { ancestor "json-text" { contains member } }; emit x;"#,
                r#"pattern scope = "json-text" { contains member }; match x: member { ancestor @scope }; emit x;"#,
                r#"pattern scope = "json-text"; match x: member { ancestor @scope { contains member } }; emit x;"#,
            ] {
                let err = match compile_test_runner!(
                    worker,
                    "json",
                    &[("bad", query)],
                    Vec::new(),
                    ScreeningPolicy::Screened
                ) {
                    Ok(_) => panic!("{query}: expected compile error"),
                    Err(err) => err,
                };
                assert!(matches!(err, RunError::Compile), "{query}: got {err:?}");
            }
        }

        fn check_ts_expr_keys_equal(file: &str, left: &str, right: &str) -> bool {
            let worker = ryo_typescript::factory::new(InstrumentsOff);
            let mut runner = compile_test_runner!(
                worker,
                "typescript",
                &[(
                    "eq",
                    r#"match x: "binary-expression" { left: a: _, right: b: _ } where a.expression_key = b.expression_key; emit x;"#,
                )],
                Vec::new(),
                ScreeningPolicy::Screened
            )
            .expect("compile eq");
            let source = format!("({left}) === ({right});");
            let (acc, hits, _) =
                run_single_with_meta(&mut runner, file, source.as_bytes(), standard_meta())
                    .expect("run");
            assert_eq!(acc, SyntaxAcceptance::Accepted, "{source}");
            !hits.is_empty()
        }

        fn has_ts_expr_key(file: &str, expr: &str) -> bool {
            let worker = ryo_typescript::factory::new(InstrumentsOff);
            let mut runner = compile_test_runner!(
                worker,
                "typescript",
                &[(
                    "has",
                    r#"match x: "binary-expression" { left: a: _, right: b: _ } where a.expression_key = b.expression_key; emit x;"#,
                )],
                Vec::new(),
                ScreeningPolicy::Screened
            )
            .expect("compile has");
            let source = format!("({expr}) === ({expr});");
            let (acc, hits, _) =
                run_single_with_meta(&mut runner, file, source.as_bytes(), standard_meta())
                    .expect("run");
            acc == SyntaxAcceptance::Accepted && !hits.is_empty()
        }

        #[test]
        fn typescript_expression_keys() {
            assert!(check_ts_expr_keys_equal("case.ts", "<T>x", "<T> x"));
            for (left, right) in [
                ("{get x(){}}", "{x(){}}"),
                ("{set x(v){}}", "{x(v){}}"),
                ("{get x(){}}", "{set x(v){}}"),
                ("{x(){}}", "{x:function(){}}"),
                ("{[x](){}}", "{x(){}}"),
                ("x=>x", "x=>{x}"),
                ("function*(){yield x}", "function*(){yield* x}"),
                (
                    "function(){return import.meta}",
                    "function(){return new.target}",
                ),
                ("class {get x(){}}", "class {x(){}}"),
                ("class {set x(v){}}", "class {x(v){}}"),
                ("class {get x(){}}", "class {set x(v){}}"),
                ("class {static x(){}}", "class {x(){}}"),
                ("class {[x](){}}", "class {x(){}}"),
                ("class {static x}", "class {x}"),
                ("class {[x]}", "class {x}"),
                ("class {static accessor x}", "class {accessor x}"),
                ("class {accessor [x]}", "class {accessor x}"),
            ] {
                assert!(
                    has_ts_expr_key("case.ts", left) && has_ts_expr_key("case.ts", right),
                    "{left} and {right} should have expression keys"
                );
                assert!(
                    !check_ts_expr_keys_equal("case.ts", left, right),
                    "{left} and {right} must have distinct expression keys"
                );
            }
        }

        #[test]
        fn typescript_stream_contract() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_typescript::factory::new(kit.clone());
            let run =
                |rule: &str, path: &str, source: &str| -> Result<Vec<String>, SyntaxAcceptance> {
                    let mut runner = compile_test_runner!(
                        worker,
                        "typescript",
                        &[("rule", rule)],
                        Vec::new(),
                        ScreeningPolicy::Screened
                    )
                    .expect(rule);
                    let (acceptance, hits, _diagnostics) =
                        run_single_with_meta(&mut runner, path, source.as_bytes(), standard_meta())
                            .expect("run_stream");
                    if acceptance == SyntaxAcceptance::Rejected {
                        return Err(SyntaxAcceptance::Rejected);
                    }
                    Ok(hits
                        .into_iter()
                        .map(|hit| source[hit.start as usize..hit.end as usize].to_owned())
                        .collect())
                };
            let calls = |suffix: &str| {
                kit.snapshot()
                    .unwrap()
                    .points
                    .iter()
                    .filter(|(point, _)| point.contains("oxc_tree") && point.ends_with(suffix))
                    .map(|(_, metric)| metric.calls)
                    .sum::<u64>()
            };
            let counts = || [calls(".semantic"), calls(".cfg"), calls(".comments")];
            let baseline = kit.snapshot().unwrap();
            assert!(has_ts_expr_key("case.ts", "<T>x"));
            assert!(!has_ts_expr_key("case.tsx", "<T>x"));
            assert!(has_ts_expr_key("case.tsx", "<T />"));
            assert!(!has_ts_expr_key("case.ts", "<T />"));
            let guarded_pattern = r#"match n: literal where n.file matches "^used" and n.pattern_status = "valid"; emit n;"#;
            assert!(
                run(guarded_pattern, "other.js", "/hello/;")
                    .unwrap()
                    .is_empty()
            );
            assert!(
                run(guarded_pattern, "used.js", "hello();")
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(counts(), [0, 0, 0]);
            let decoded = r#"match n: "member-expression" { property: p: literal } where p.string_decoded = "name"; emit n;"#;
            assert_eq!(
                run(
                    decoded,
                    "used.js",
                    r#"a[0]; a[1n]; a[false]; a[null]; a["name"];"#
                )
                .unwrap(),
                [r#"a["name"]"#]
            );
            let numeric = "match n: literal where n.numeric_value = 15; emit n;";
            assert_eq!(
                run(numeric, "used.js", "[0xf,15n];").unwrap(),
                ["0xf", "15n"]
            );
            assert_eq!(counts(), [0, 0, 0]);
            let guarded = r#"match n: identifier where n.file matches "^used" and n.binding_reads = 1 and n.flow_reachable = 1; emit n suppress comments(one,"(?P<same>here)","(?P<name>.+)");"#;
            for (path, src) in [
                ("used.ts", "42; // here"),
                ("other.ts", "let x=0; x; // here"),
            ] {
                assert!(run(guarded, path, src).unwrap().is_empty());
                assert_eq!(counts(), [0, 0, 0]);
            }
            assert_eq!(
                run(guarded, "used.ts", "let x=0; x; // unrelated").unwrap(),
                ["x", "x"]
            );
            assert_eq!(counts(), [1, 0, 1]);
            let check = |rule: &str, source: &str, expected: &[&str]| {
                assert_eq!(
                    run(rule, "used.ts", source).expect(rule),
                    expected,
                    "{rule} in {source}"
                );
            };
            check(
                r#"match n: identifier where n.binding_id = 4 and n.binding_kind = "let" and n.binding_state = "unique-declaration" and n.binding_access = "read" and n.binding_reads = 1 and n.binding_writes = 1 and n.scope_id = 0; emit n;"#,
                "let x=0; x=1; x;",
                &["x"],
            );
            assert_eq!(counts(), [2, 1, 1]);
            check(
                r#"match x: literal where x.numeric_radix = 16 and x.numeric_value = 15; emit x;"#,
                "[0xf,15,0x10];",
                &["0xf"],
            );
            check(
                r#"match x: literal where x.string_decoded = "hello" and x.string_escaped = 1; emit x;"#,
                r#"['hello','h\x65llo'];"#,
                &[r#"'h\x65llo'"#],
            );
            check(
                r#"match x: "template-literal" where x.string_decoded = "hello"; emit x;"#,
                "`hello`;",
                &["`hello`"],
            );
            assert_eq!(counts(), [2, 1, 1]);
            check(
                r#"match x: "binary-expression" {left: a: _, right: b: _} where a.expression_key = b.expression_key and x.op = "punctuator"; emit x;"#,
                "x===x; x===y; f(1)===f(0x1);",
                &["x===x", "f(1)===f(0x1)"],
            );
            check(
                r#"match x: token "identifier-token" where x.text = "test"; emit x;"#,
                "test(1);",
                &["test"],
            );
            check(
                "match c: token block { next token punctuator }; emit c;",
                "f(/*c*/)",
                &["/*c*/"],
            );
            check(
                r#"match x: literal where x.pattern_status = "valid" and x.pattern_flags = "gi"; emit x;"#,
                "/[ab]/gi;",
                &["/[ab]/gi"],
            );
            check(
                r#"match x: literal where x.pattern_character matches " U[+]0061$"; emit x;"#,
                "/[ab]/gi;",
                &["a"],
            );
            check(
                r#"match x: literal where x.pattern_class = "populated"; emit x;"#,
                "/[ab]/gi;",
                &["[ab]"],
            );
            check(
                r#"match x: identifier where x.binding_access = "declaration" and x.binding_reads = 1; emit x;"#,
                "const n: number = 1; function f(x: number){return x + n;}",
                &["n: number", "x: number"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = repeated("expression-statement"/"logical-expression"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ super(1) && super(2); } }",
                &["super(2)"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = present("expression-statement"/"conditional-expression"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ x ? super(1) : super(2); } }",
                &["super(1)", "super(2)"],
            );
            check(
                r#"match f: "function-expression" where f.flow_path = repeated("expression-statement"/"call-expression"/super); emit f;"#,
                "class A extends B { constructor(){ try { super(1); throw e; } catch { super(2); } } }",
                &["super(2)"],
            );
            let unreachable =
                r#"match x: "expression-statement" where x.flow_reachable = 0; emit x;"#;
            check(unreachable, "function f(){return; dead();}", &["dead();"]);
            check(
                unreachable,
                "do { f(); } while (true); dead();",
                &["dead();"],
            );
            check(unreachable, "do { f(); } while (false); alive();", &[]);
            check(
                unreachable,
                "do { if(x) break; } while (true); alive();",
                &[],
            );
            check(unreachable, "for (;;) {} dead();", &["dead();"]);
            check(
                r#"match x: identifier where x.binding_kind = "parameter" and x.binding_access = "declaration" and x.scope_id = 1; emit x;"#,
                "function f(x?){return x;}",
                &["x?"],
            );
            check(unreachable, "while(true){} dead();", &["dead();"]);
            check(unreachable, "while(true){if(x) break;} alive();", &[]);
            check(
                unreachable,
                "function f(){while(true){} dead();} alive();",
                &["dead();"],
            );
            check(unreachable, "if(x){while(true){}} alive();", &[]);
            check(
                r#"match x: "return-statement" where x.flow_implicit_return = 0; emit x;"#,
                "function f(){return 1;}",
                &["return 1;"],
            );
            check(
                r#"match x: "expression-statement" where x.flow_implicit_return = 1; emit x;"#,
                "function f(){use();}",
                &["use();"],
            );
            let directives = r#"match n: identifier; emit n suppress comments("one", "^ *(?:(?P<same>here)|(?P<next>next)|(?P<disable_flat>off)|(?P<enable>on))(?: +(?P<list>.*?))?$", "(?:^|,) *(?P<name>[a-z]+) *");"#;
            check(
                directives,
                "\u{feff}// next one\r\na;\r\nb; // here one\r\n/* off one */ c;\nd; /* on one */ e;\nf; // here two",
                &["e", "f"],
            );
            for (point, metric) in &kit.snapshot().unwrap().points {
                if point.contains("symbols.intern")
                    || point.contains("encode-row")
                    || point.contains("encode_row")
                    || point.contains("NumberedFieldsService")
                    || point.contains("SyntaxOxcParserAdapter.read")
                {
                    assert_eq!(
                        metric.calls,
                        baseline.points.get(point).map_or(0, |prior| prior.calls),
                        "{point}"
                    );
                }
            }
            for (path, source) in [("used-bad.js", "let = ;"), ("used-bad.ts", "let a: = 1;")] {
                assert_eq!(run(guarded, path, source), Err(SyntaxAcceptance::Rejected));
            }
        }

        #[test]
        fn clippy_pack_cases() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_rust::factory::new(kit.clone());
            let pack = compile_cases_pack!(&worker, "rust", "rust", "clippy", kit.clone());
            check_cases(pack, kit, "clippy", 70, 1015);
        }

        #[test]
        fn registered_stream_to_structural_publication() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_rust::factory::new(kit);
            let mut executor = compile_test_runner!(
                worker,
                "rust",
                &[
                    ("r0", r#"match n: "fn" { "param-list": "param-list" {count(params: param) > 1} }; emit n suppress attributes(keep);"#),
                    ("r1", r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(keep);"#),
                    ("r2", r#"match n: token "ident" where n.text = "add"; emit n;"#),
                    ("r3", r#"match n: "bin-expr" where n.op = "plus"; emit n suppress attributes(omit);"#),
                ],
                Vec::new(),
                ScreeningPolicy::Screened
            )
            .expect("valid pack");
            let (acc, hits, _) =
                run_single_with_meta(&mut executor, "src/lib.rs", b"fn f() {}", standard_meta())
                    .expect("valid source");
            assert_eq!(acc, SyntaxAcceptance::Accepted);
            assert!(hits.is_empty());

            let text = "#[allow(omit)] fn add(a:i32,b:i32)->i32{a+b}";
            let (acc, output, _) = run_single_with_meta(
                &mut executor,
                "src/lib.rs",
                text.as_bytes(),
                standard_meta(),
            )
            .expect("valid source");
            assert_eq!(acc, SyntaxAcceptance::Accepted);
            let spans: Vec<_> = output
                .iter()
                .map(|hit| (hit.rule, &text[hit.start as usize..hit.end as usize]))
                .collect();
            assert_eq!(spans, [(0, text), (1, "a+b"), (2, "add")]);

            let (malformed_acc, _, _) = run_single_with_meta(
                &mut executor,
                "src/lib.rs",
                b"fn broken(a:i32,b:i32){a+b",
                standard_meta(),
            )
            .expect("malformed handled locally");
            assert_eq!(malformed_acc, SyntaxAcceptance::Rejected);

            for rule in [
                r#"match x: "fn" {next "fn"}; emit x;"#,
                r#"match x: "fn" {prev "fn"}; emit x;"#,
            ] {
                let mut alone_runner = compile_test_runner!(
                    worker,
                    "rust",
                    &[("r0", rule)],
                    Vec::new(),
                    ScreeningPolicy::Screened
                )
                .unwrap();
                let mut mixed_runner = compile_test_runner!(
                    worker,
                    "rust",
                    &[("r0", rule), ("r1", r#"match y: token ident; emit y;"#)],
                    Vec::new(),
                    ScreeningPolicy::Screened
                )
                .unwrap();
                let source = b"fn a(){}fn b(){} fn c(){}".as_slice();
                let (_, single, _) =
                    run_single_with_meta(&mut alone_runner, "src/lib.rs", source, standard_meta())
                        .unwrap();
                assert_eq!(single.len(), 1);
                let (_, packed, _) =
                    run_single_with_meta(&mut mixed_runner, "src/lib.rs", source, standard_meta())
                        .unwrap();
                assert!(packed.iter().any(|hit| hit.rule == 1));
                assert_eq!(
                    single,
                    packed
                        .into_iter()
                        .filter(|hit| hit.rule == 0)
                        .collect::<Vec<_>>()
                );
            }
            let mut facts_runner = compile_test_runner!(
                worker,
                "rust",
                &[
                    ("r0", r#"match x: literal where x.numeric_radix = 16 and x.numeric_value = 15; emit x suppress attributes("tool::sample");"#),
                    ("r1", r#"match x: literal where x.string_decoded = "hello"; emit x;"#),
                    ("r2", r#"match x: attr where x.decoration_target = "allow"; emit x;"#),
                    ("r3", r#"match x: "bin-expr" {lhs: a: _, rhs: b: _} where a.expression_key = b.expression_key and a.expression_pure = 1; emit x;"#),
                ],
                Vec::new(),
                ScreeningPolicy::Screened
            )
            .unwrap();
            let source = r###"#![allow(tool::sample)]
    fn a(){let x=0xf_u8;}
    #[warn(tool::sample)]
    fn b(){let x=0xf_u8;let t="#[allow(tool::sample)]";let s=r"hello"; x=(x);}
    // #[allow(tool::sample)]
    "###;
            let (_, hits, _) = run_single_with_meta(
                &mut facts_runner,
                "src/lib.rs",
                source.as_bytes(),
                standard_meta(),
            )
            .unwrap();
            assert_eq!(
                hits.iter()
                    .map(|hit| &source[hit.start as usize..hit.end as usize])
                    .collect::<Vec<_>>(),
                ["0xf_u8", r#"r"hello""#, "#![allow(tool::sample)]", "x=(x)"]
            );
            assert_eq!(hits[0].start as usize, source.rfind("0xf_u8").unwrap());
        }

        #[derive(Deserialize)]
        struct Cases {
            cases: Vec<Example>,
        }

        #[derive(Deserialize, Default)]
        struct CaseContext {
            #[serde(rename = "logical-root", default)]
            logical_root: String,
            #[serde(rename = "auxiliary-files", default)]
            auxiliary_files: BTreeMap<String, String>,
            #[serde(default)]
            missing: Vec<String>,
        }

        #[derive(Deserialize, Default)]
        struct RuleContext {
            #[serde(rename = "disabled-rules", default)]
            disabled_rules: BTreeMap<String, Vec<String>>,
        }

        #[derive(Deserialize)]
        struct Example {
            #[serde(default)]
            comparison: String,
            name: String,
            #[serde(rename = "requested-files", default)]
            requested_files: Vec<String>,
            #[serde(rename = "selected-rules", default)]
            selected_rules: Vec<String>,
            files: BTreeMap<String, String>,
            #[serde(rename = "file-metadata", default)]
            file_metadata: BTreeMap<String, bool>,
            #[serde(default)]
            context: Option<CaseContext>,
            #[serde(rename = "rule-context", default)]
            rule_context: Option<RuleContext>,
            expected: Vec<Expected>,
        }

        fn python_module_path_from_context(
            rel_file: &str,
            files: &BTreeMap<String, String>,
            ctx: Option<&CaseContext>,
        ) -> String {
            let Some(ctx) = ctx else {
                return String::new();
            };
            let full = if ctx.logical_root.is_empty() {
                rel_file.to_owned()
            } else {
                format!("{}/{rel_file}", ctx.logical_root.trim_end_matches('/'))
            };
            let path = Path::new(&full);
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if stem.is_empty() {
                return String::new();
            }
            let has_init = |dir: &str| -> bool {
                let candidate = if dir.is_empty() {
                    "__init__.py".to_owned()
                } else {
                    format!("{dir}/__init__.py")
                };
                if ctx.missing.iter().any(|m| m == &candidate) {
                    return false;
                }
                if ctx.auxiliary_files.contains_key(&candidate) {
                    return true;
                }
                let stripped = if ctx.logical_root.is_empty() {
                    candidate.as_str()
                } else {
                    candidate
                        .strip_prefix(&format!("{}/", ctx.logical_root.trim_end_matches('/')))
                        .unwrap_or("")
                };
                !stripped.is_empty() && files.contains_key(stripped)
            };
            let mut cur = path.parent().and_then(|p| p.to_str()).unwrap_or("");
            let mut parts: Vec<&str> = vec![stem];
            while !cur.is_empty() && has_init(cur) {
                if let Some(name) = Path::new(cur).file_name().and_then(|s| s.to_str()) {
                    parts.push(name);
                }
                cur = Path::new(cur)
                    .parent()
                    .and_then(|p| p.to_str())
                    .unwrap_or("");
            }
            if parts.len() <= 1 {
                return String::new();
            }
            parts.reverse();
            parts.join(".")
        }

        #[test]
        fn ruff_meta_cases() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_python::factory::new(kit, Settings::new(PythonTargetVersion::Py310));
            let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../../../projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
            );
            let mut modules = Vec::new();
            for (key, rel) in module_paths(&pack, None, Some("python/ruff")).unwrap() {
                let file = pack.join(rel);
                if file.is_file() {
                    modules.push(QueryModule {
                        module_name: SdkModuleName(key),
                        module_source: SdkModuleSource(fs::read_to_string(&file).unwrap()),
                    });
                }
            }
            let target_rules = ["E902", "EXE001", "EXE002", "PLW0406", "RUF200", "UP034"];
            let rule_texts: Vec<(String, String)> = target_rules
                .iter()
                .map(|name| {
                    (
                        (*name).to_owned(),
                        fs::read_to_string(pack.join("rules").join(name).join("query.ryoql"))
                            .unwrap(),
                    )
                })
                .collect();
            let rule_refs: Vec<(&str, &str)> = rule_texts
                .iter()
                .map(|(n, s)| (n.as_str(), s.as_str()))
                .collect();
            let mut runner = compile_test_runner!(
                worker,
                "python",
                &rule_refs,
                modules,
                ScreeningPolicy::Diagnosed
            )
            .expect("meta rules compile");
            let mut total = 0;
            let mut passed = 0;
            let mut failures = Vec::new();
            for (rule_idx, name) in target_rules.iter().enumerate() {
                let tests: Cases = toml::from_str(
                    &fs::read_to_string(pack.join("rules").join(name).join("cases.toml")).unwrap(),
                )
                .unwrap();
                for mut case in tests.cases {
                    total += 1;
                    let mut actual = Vec::new();
                    let file_list: Vec<String> = if case.requested_files.is_empty() {
                        case.files.keys().cloned().collect()
                    } else {
                        case.requested_files.clone()
                    };
                    for file in &file_list {
                        let (source, readable) = match case.files.get(file) {
                            Some(src) => (src.as_str(), Flag::Raised),
                            None => ("", Flag::Lowered),
                        };
                        let executable = if case.file_metadata.get(file).copied().unwrap_or(false) {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        };
                        let module_str = python_module_path_from_context(
                            file,
                            &case.files,
                            case.context.as_ref(),
                        );
                        let (acceptance, hits, diagnostics) = run_single_with_meta(
                            &mut runner,
                            file,
                            source.as_bytes(),
                            FileContextMeta {
                                executable,
                                readable,
                                module: SdkFileModule(module_str.into_boxed_str()),
                            },
                        )
                        .unwrap_or_else(|e| panic!("{name}/{}: {e}", case.name));
                        if acceptance != SyntaxAcceptance::Accepted && diagnostics.is_empty() {
                            panic!("{name}/{}: rejected without diagnostics", case.name);
                        }
                        for hit in hits {
                            if hit.rule == rule_idx {
                                actual.push(Expected {
                                    rule: (*name).to_owned(),
                                    file: file.clone(),
                                    start: hit.start,
                                    end: hit.end,
                                });
                            }
                        }
                        if case.comparison == "full" {
                            actual.extend(diagnostics.into_iter().map(|span| Expected {
                                rule: "invalid-syntax".to_owned(),
                                file: file.clone(),
                                start: span.span_start.0,
                                end: span.span_end.0,
                            }));
                        }
                    }
                    actual.sort();
                    case.expected.sort();
                    if actual == case.expected {
                        passed += 1;
                    } else {
                        failures.push(format!(
                            "{name}/{}: {actual:?} expected {:?}",
                            case.name, case.expected
                        ));
                    }
                }
            }
            for f in &failures {
                eprintln!("{f}");
            }
            assert!(
                failures.is_empty(),
                "ruff_meta_cases: {passed}/{total} passed, {} failed",
                failures.len()
            );
            eprintln!("ruff_meta_cases: {passed}/{total} passed");
        }

        fn rule_target_version(pack: &Path, rule: &str) -> PythonTargetVersion {
            let prof = pack.join("profiles").join(rule).join("benchmark.toml");
            let Ok(text) = fs::read_to_string(prof) else {
                return PythonTargetVersion::Py310;
            };
            for line in text.lines() {
                let trimmed = line.trim();
                let ver = if let Some(rest) = trimmed.strip_prefix("parser-configuration")
                    && let Some((_, val)) = rest.split_once("python-target=")
                {
                    val.trim().trim_matches('"').trim_matches('\'')
                } else if let Some(rest) = trimmed.strip_prefix("target-version")
                    && let Some((_, val)) = rest.split_once('=')
                {
                    val.trim().trim_matches('"').trim_matches('\'')
                } else {
                    continue;
                };
                return match ver {
                    "py37" | "3.7" => PythonTargetVersion::Py37,
                    "py38" | "3.8" => PythonTargetVersion::Py38,
                    "py39" | "3.9" => PythonTargetVersion::Py39,
                    "py310" | "3.10" => PythonTargetVersion::Py310,
                    "py311" | "3.11" => PythonTargetVersion::Py311,
                    "py312" | "3.12" => PythonTargetVersion::Py312,
                    "py313" | "3.13" => PythonTargetVersion::Py313,
                    "py314" | "3.14" => PythonTargetVersion::Py314,
                    "py315" | "3.15" => PythonTargetVersion::Py315,
                    _ => PythonTargetVersion::Py310,
                };
            }
            PythonTargetVersion::Py310
        }

        #[test]
        fn ruff_pack_cases() {
            let kit = ExclusiveProfiler::default();
            let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../../../projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
            );
            let mut modules = Vec::new();
            for (key, rel) in module_paths(&pack, None, Some("python/ruff")).unwrap() {
                let file = pack.join(rel);
                if file.is_file() {
                    modules.push(QueryModule {
                        module_name: SdkModuleName(key),
                        module_source: SdkModuleSource(fs::read_to_string(&file).unwrap()),
                    });
                }
            }
            let all_rules = discover_rule_names(&pack).unwrap();
            assert_eq!(all_rules.len(), 418, "expected 418 ruff rules");
            let mut queries_by_name: BTreeMap<String, String> = BTreeMap::new();
            for name in &all_rules {
                let query =
                    fs::read_to_string(pack.join("rules").join(name).join("query.ryoql")).unwrap();
                queries_by_name.insert(name.clone(), query);
            }
            let run_for = |target_ver: PythonTargetVersion,
                           rule_names: &[String],
                           file: &str,
                           bytes: &[u8],
                           meta: FileContextMeta| {
                let worker = ryo_python::factory::new(kit.clone(), Settings::new(target_ver));
                let pairs: Vec<(&str, &str)> = rule_names
                    .iter()
                    .filter_map(|r| queries_by_name.get(r).map(|q| (r.as_str(), q.as_str())))
                    .collect();
                let mut runner = compile_test_runner!(
                    worker,
                    "python",
                    &pairs,
                    modules.clone(),
                    ScreeningPolicy::Diagnosed
                )
                .unwrap_or_else(|e| panic!("compile {rule_names:?}: {e}"));
                run_single_with_meta(&mut runner, file, bytes, meta)
            };
            let mut total_cases = 0_usize;
            let mut passed_cases = 0_usize;
            let mut passed_rules = 0_usize;
            let mut rule_fails: Vec<(usize, String, Vec<String>)> = Vec::new();
            for name in &all_rules {
                let target_ver = rule_target_version(&pack, name);
                let tests: Cases = toml::from_str(
                    &fs::read_to_string(pack.join("rules").join(name).join("cases.toml")).unwrap(),
                )
                .unwrap();
                let single_worker =
                    ryo_python::factory::new(kit.clone(), Settings::new(target_ver));
                let single_pairs = [(name.as_str(), queries_by_name[name].as_str())];
                let mut single_runner = compile_test_runner!(
                    single_worker,
                    "python",
                    &single_pairs,
                    modules.clone(),
                    ScreeningPolicy::Diagnosed
                )
                .unwrap_or_else(|e| panic!("compile {name}: {e}"));
                let mut fails = Vec::new();
                for mut case in tests.cases {
                    total_cases += 1;
                    let selected_names = if !case.selected_rules.is_empty() {
                        case.selected_rules
                            .iter()
                            .filter(|r| queries_by_name.contains_key(*r))
                            .cloned()
                            .collect()
                    } else {
                        vec![name.clone()]
                    };
                    let has_sub = !case.selected_rules.is_empty();
                    let check_rule_names = !case.selected_rules.is_empty()
                        || case
                            .expected
                            .iter()
                            .any(|e| !e.rule.is_empty() && e.rule != "invalid-syntax");
                    let expect_syntax_rule = check_rule_names
                        || case.expected.iter().any(|e| e.rule == "invalid-syntax");
                    let file_list: Vec<String> = if case.requested_files.is_empty() {
                        case.files.keys().cloned().collect()
                    } else {
                        case.requested_files.clone()
                    };
                    let mut actual = Vec::new();
                    for file in &file_list {
                        let disabled_for_file = case
                            .rule_context
                            .as_ref()
                            .and_then(|rc| rc.disabled_rules.get(file));
                        let active_override: Option<Vec<String>> =
                            disabled_for_file.filter(|d| !d.is_empty()).map(|d| {
                                selected_names
                                    .iter()
                                    .filter(|r| !d.contains(r))
                                    .cloned()
                                    .collect()
                            });
                        let (source, readable) = match case.files.get(file) {
                            Some(src) => (src.as_str(), Flag::Raised),
                            None => ("", Flag::Lowered),
                        };
                        let executable = if case.file_metadata.get(file).copied().unwrap_or(false) {
                            Flag::Raised
                        } else {
                            Flag::Lowered
                        };
                        let module_str = python_module_path_from_context(
                            file,
                            &case.files,
                            case.context.as_ref(),
                        );
                        let meta = FileContextMeta {
                            executable,
                            readable,
                            module: SdkFileModule(module_str.into_boxed_str()),
                        };
                        let (active_names, res) = if let Some(ref active) = active_override {
                            (
                                active.as_slice(),
                                run_for(target_ver, active, file, source.as_bytes(), meta),
                            )
                        } else if has_sub {
                            (
                                selected_names.as_slice(),
                                run_for(target_ver, &selected_names, file, source.as_bytes(), meta),
                            )
                        } else {
                            (
                                selected_names.as_slice(),
                                run_single_with_meta(
                                    &mut single_runner,
                                    file,
                                    source.as_bytes(),
                                    meta,
                                ),
                            )
                        };
                        let (acceptance, hits, diagnostics) = match res {
                            Ok(tuple) => tuple,
                            Err(e) => {
                                fails.push(format!("{}: err {e}", case.name));
                                continue;
                            }
                        };
                        if acceptance != SyntaxAcceptance::Accepted && diagnostics.is_empty() {
                            fails.push(format!("{}: rejected without diagnostics", case.name));
                            continue;
                        }
                        for hit in hits {
                            let rname = if check_rule_names {
                                active_names[hit.rule].clone()
                            } else {
                                String::new()
                            };
                            actual.push(Expected {
                                rule: rname,
                                file: file.clone(),
                                start: hit.start,
                                end: hit.end,
                            });
                        }
                        if case.comparison == "full" || !diagnostics.is_empty() {
                            actual.extend(diagnostics.into_iter().map(|span| Expected {
                                rule: if expect_syntax_rule {
                                    "invalid-syntax".to_owned()
                                } else {
                                    String::new()
                                },
                                file: file.clone(),
                                start: span.span_start.0,
                                end: span.span_end.0,
                            }));
                        }
                    }
                    if !check_rule_names {
                        for item in &mut case.expected {
                            if item.rule != "invalid-syntax" {
                                item.rule.clear();
                            }
                        }
                    }
                    actual.sort();
                    case.expected.sort();
                    if actual == case.expected {
                        passed_cases += 1;
                    } else {
                        fails.push(format!(
                            "{}: got {} hits, expected {}",
                            case.name,
                            actual.len(),
                            case.expected.len()
                        ));
                    }
                }
                if fails.is_empty() {
                    passed_rules += 1;
                } else {
                    rule_fails.push((fails.len(), name.clone(), fails));
                }
            }
            rule_fails.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            eprintln!(
                "ruff_pack_cases: {passed_rules}/{} rules 100% PASS, {passed_cases}/{total_cases} cases PASS ({} failing rules)",
                all_rules.len(),
                rule_fails.len()
            );
            for (cnt, rname, samples) in &rule_fails {
                eprintln!(
                    "  {rname}: {cnt} fail(s)  [{}]",
                    samples
                        .iter()
                        .take(3)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; ")
                );
            }
            // `I001` (isort, 181 live cases in `cases.toml`) is explicitly marked `Status: incomplete / Public I001 remains FAIL`
            // in `rules/I001/README.md` (deferred past 0.5.0). Every other Ruff rule (417/418) must pass 100%.
            const KNOWN_INCOMPLETE_RUFF_RULES: &[&str] = &["I001"];
            let unexpected_fails: Vec<_> = rule_fails
                .iter()
                .filter(|(_, rname, _)| !KNOWN_INCOMPLETE_RUFF_RULES.contains(&rname.as_str()))
                .collect();
            assert!(
                unexpected_fails.is_empty(),
                "ruff_pack_cases: unexpected failures ({} rule(s)) — {passed_rules}/418 rules, {passed_cases}/{total_cases} cases",
                unexpected_fails.len()
            );
        }

        #[derive(Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
        struct Expected {
            #[serde(default)]
            rule: String,
            file: String,
            start: u32,
            end: u32,
        }

        #[test]
        fn oxlint_pack_cases() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_typescript::factory::new(kit.clone());
            let pack =
                compile_cases_pack!(&worker, "typescript", "typescript", "oxlint", kit.clone());
            check_cases(pack, kit, "oxlint", 96, 2738);
        }

        #[test]
        fn oxlint_regressions() {
            let kit = ExclusiveProfiler::default();
            let worker = ryo_typescript::factory::new(kit.clone());
            let TestPack {
                rules,
                owners,
                failures,
                mut runner,
                ..
            } = compile_cases_pack!(&worker, "typescript", "typescript", "oxlint", kit);
            assert_eq!(owners.len(), rules.len(), "{failures:?}");
            for (rule, source, expected) in [
                (
                    "eslint.no-constant-binary-expression",
                    "true && false && x",
                    2,
                ),
                (
                    "eslint.no-constant-binary-expression",
                    "true && !false && '5' === '5'",
                    2,
                ),
                (
                    "eslint.no-constant-binary-expression",
                    "true && unknown && x",
                    1,
                ),
                (
                    "oxc.number-arg-out-of-range",
                    "buf.toString('utf8', 1.5)",
                    0,
                ),
                (
                    "oxc.number-arg-out-of-range",
                    "value.toPrecision(3, 0.5)",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export function f(v) { if (cond) { v = v; } }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; if (cond) { n = n; }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); run(() => { ++n; });",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, get a() {}, set a(v) {} };",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, set a(v) {}, get a() {} };",
                    0,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, a: 1, set a(v) {} };",
                    2,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { set a(v) {}, a: 1, get a() {} };",
                    2,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, get a() {}, get a() {} };",
                    2,
                ),
                ("eslint.no-dupe-keys", "const o = { a: 1, b: 2, a: 3 };", 1),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, get a() {}, c: 2, set a(v) {} };",
                    1,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, set a(v) {}, c: 2, get a() {} };",
                    0,
                ),
                (
                    "eslint.no-dupe-keys",
                    "const o = { get a() {}, b: 1, a: 1, c: 2, set a(v) {} };",
                    2,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); log(n);",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "let n = 0; run(() => { n++; }); log(n++);",
                    0,
                ),
                (
                    "oxc.only-used-in-recursion",
                    "function f(x,y,z) { return x ? f(x-1,y,z+1) : z; }",
                    1,
                ),
                (
                    "oxc.only-used-in-recursion",
                    "function f(x,y,z) { return x ? f(x-1,z,y) : z; }",
                    0,
                ),
                (
                    "typescript.no-duplicate-enum-values",
                    "enum A { X = 1, Y = 2, Z = 2, W = 1 }",
                    2,
                ),
                (
                    "eslint.no-new-native-nonconstructor",
                    "function f(Symbol){return new Symbol()} foo(Symbol);",
                    0,
                ),
                (
                    "eslint.no-import-assign",
                    r#"import * as ns from "n"; delete ns.y; if (x) { ns.w = 1; }"#,
                    2,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ do { super() } while (x); } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ if (a) { super() } else { super(); super() } } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){const t = super();} }",
                    0,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ try { super(); throw e; } catch { super(); } } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ let a = super(), b = super(), c = super(); } }",
                    2,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor() { try { return; } finally { super(this.a); } } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ super(a ? this.x : 1); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ super(a ? () => this.x : 1); } }",
                    0,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch {} finally {} this.x; super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch { this.x } finally {} super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { f(); } catch {} finally { this.x } super(); } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { throw e; } catch { this.x; } super(); } }",
                    1,
                ),
                ("eslint.no-control-regex", r#"RegExp("\\0")"#, 1),
                ("eslint.no-control-regex", r#"RegExp("\\01")"#, 0),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return 1; } catch { return 2; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { if (a) { return 1; } return 2; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a && b; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a ? 1 : 2; } catch { return 3; } finally { c(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { try { return a ? 1 : 2; } finally { c(); } } catch { return 3; } finally { d(); } } }",
                    0,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { if (a) { return 1; } } catch { return 3; } finally { c(); } } }",
                    1,
                ),
                (
                    "eslint.getter-return",
                    "class A { get x() { try { return a && b; } catch { f(); } finally { c(); } } }",
                    1,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){ try { try { throw e; } finally { this.x; } } catch {} super(); } }",
                    1,
                ),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){ try { super(); } finally { return; } } }",
                    0,
                ),
                ("eslint.no-unused-vars", "let n = 0; n++; n = n + 1;", 1),
                (
                    "eslint.no-unused-vars",
                    "export let n=0; while(cond){run(()=>{n++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export let {n}=obj; while(cond){run(()=>{n++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export let { x = () => { while (cond) { let n = 0; run(() => { n++; }); } } } = obj;",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "export function fn(){} while(cond){run(()=>{fn++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "export class C{} while(cond){run(()=>{C++;});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while(cond){run((n, used)=>{n++; log(used);});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while(cond){use({set value(n){n++;}});}",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; run(() => { n++; }); }",
                    1,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { run((n) => { n++; }); run(() => { let m = 0; m++; }); }",
                    2,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { run((n) => { while (more) { n++; } }); }",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; run(() => { n++; }); log(n); }",
                    0,
                ),
                (
                    "eslint.no-unused-vars",
                    "while (cond) { let n = 0; n++; n++; }",
                    0,
                ),
                ("eslint.no-invalid-regexp", r#"new RegExp("a+")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("(a)")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("a{1,2}")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("^foo.*")"#, 0),
                ("eslint.no-invalid-regexp", r#"new RegExp("a**b")"#, 1),
                ("eslint.no-useless-backreference", r"/x(a\1)/", 1),
                ("eslint.no-empty-character-class", "/[a[]]/", 0),
                ("eslint.no-empty-character-class", r"/\[][]/", 1),
                (
                    "eslint.constructor-super",
                    "class A extends B { constructor(){super();} foo(){} }",
                    0,
                ),
                (
                    "eslint.no-this-before-super",
                    "class A extends B { constructor(){super();} foo(){this.x;} }",
                    0,
                ),
            ] {
                let file = if rule.starts_with("typescript.") {
                    "case.ts"
                } else {
                    "case.js"
                };
                let (acceptance, hits, _) =
                    run_single_with_meta(&mut runner, file, source.as_bytes(), standard_meta())
                        .unwrap_or_else(|error| panic!("{rule} {source}: {error}"));
                assert_eq!(acceptance, SyntaxAcceptance::Accepted, "{rule} {source}");
                assert_eq!(
                    hits.iter().filter(|hit| owners[hit.rule] == rule).count(),
                    expected,
                    "{rule} {source}"
                );
            }
        }

        fn check_cases<R: RunEntryServicePort>(
            test_pack: TestPack<BoundTestRunner<R>>,
            kit: ExclusiveProfiler,
            linter: &str,
            expected_rules: usize,
            expected_cases: usize,
        ) {
            let TestPack {
                pack,
                rules,
                owners,
                mut failures,
                mut runner,
            } = test_pack;
            assert_eq!(rules.len(), expected_rules);

            // Registration may intern grammar names. Capture a baseline after compilation.
            let before = kit.snapshot().unwrap();
            assert_eq!(before.stages["compile_ms"].calls, 1);

            let empty_file = if linter == "clippy" {
                "empty.rs"
            } else {
                "empty.ts"
            };
            let _empty =
                run_single_with_meta(&mut runner, empty_file, b"", standard_meta()).unwrap();
            let empty = kit.snapshot().unwrap();
            if linter == "oxlint" {
                for (point, metric) in &empty.points {
                    if [".semantic", ".cfg", ".comments"]
                        .iter()
                        .any(|suffix| point.ends_with(suffix))
                    {
                        assert_eq!(
                            metric.calls,
                            before.points.get(point).map_or(0, |metric| metric.calls),
                            "{point} ran on an empty file"
                        );
                    }
                }
            }
            let mut total = 0;
            let mut passed = 0;
            for name in &rules {
                let tests: Cases = toml::from_str(
                    &fs::read_to_string(pack.join("rules").join(name).join("cases.toml")).unwrap(),
                )
                .unwrap();
                'cases: for mut case in tests.cases {
                    total += 1;
                    if !owners.contains(name) {
                        continue;
                    }
                    let mut actual = Vec::new();
                    for (file, source) in case.files {
                        let (acceptance, hits, diagnostics) = match run_single_with_meta(
                            &mut runner,
                            &file,
                            source.as_bytes(),
                            standard_meta(),
                        ) {
                            Ok(tuple) => tuple,
                            Err(err) => {
                                failures.push(format!("{name}/{}: {err}", case.name));
                                continue 'cases;
                            }
                        };
                        match acceptance {
                            SyntaxAcceptance::Accepted => {
                                for hit in hits {
                                    if owners[hit.rule] == *name {
                                        actual.push(Expected {
                                            rule: String::new(),
                                            file: file.clone(),
                                            start: hit.start,
                                            end: hit.end,
                                        });
                                    }
                                }
                            }
                            SyntaxAcceptance::Rejected
                                if case.comparison == "full"
                                    && case.expected.iter().any(|item| {
                                        item.rule == "invalid-syntax" && item.file == file
                                    })
                                    && !diagnostics.is_empty() => {}
                            SyntaxAcceptance::Rejected | SyntaxAcceptance::Undetermined => {
                                failures.push(format!("{name}/{}: rejected", case.name));
                                continue 'cases;
                            }
                        }
                        if case.comparison != "full" && !diagnostics.is_empty() {
                            failures.push(format!(
                                "{name}/{}: unexpected diagnostics {diagnostics:?}",
                                case.name
                            ));
                            continue 'cases;
                        }
                        if case.comparison == "full" {
                            actual.extend(diagnostics.into_iter().map(|span| Expected {
                                rule: "invalid-syntax".to_owned(),
                                file: file.clone(),
                                start: span.span_start.0,
                                end: span.span_end.0,
                            }));
                        }
                    }
                    actual.sort();
                    case.expected.sort();
                    if actual == case.expected {
                        passed += 1;
                    } else {
                        failures.push(format!(
                            "{name}/{}: {actual:?} expected {:?}",
                            case.name, case.expected
                        ));
                    }
                }
            }
            for failure in &failures {
                eprintln!("{failure}");
            }
            eprintln!("{passed}/{total} cases passed");
            assert_eq!(owners.len(), expected_rules);
            assert_eq!((passed, total), (expected_cases, expected_cases));
            assert!(failures.is_empty());
            if linter == "clippy" {
                for (rule, text, expected) in [
                    (
                        "manual_range_patterns",
                        "fn f(x:i32){match x { (1) | (2) | (3) => (), _ => () }}",
                        vec!["(1) | (2) | (3)"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 0.1f32 as f64 } else { 0.1 as f64 }}",
                        vec![],
                    ),
                    (
                        "self_assignment",
                        "fn f(){obj\x0B.field = obj.field;}",
                        vec!["obj\x0B.field = obj.field"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x + 0.1f32 < 1.0 && x + 0.1 > 2.0;}",
                        vec!["x + 0.1f32 < 1.0 && x + 0.1 > 2.0"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 0.1f32 } else { 0.1 }}",
                        vec!["{ 0.1f32 }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 1u8 } else { 1u16 }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { stringify!(1u8) } else { stringify!(1u16) }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { stringify!(1) } else { stringify!(0x1) }}",
                        vec![],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x <= 0.1 && x >= 0.1f32;}",
                        vec![],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x < 0.1f32 && x >= 0.1;}",
                        vec!["x < 0.1f32 && x >= 0.1"],
                    ),
                    (
                        "four_forward_slashes",
                        "fn f() {} //// trailing\nfn g() {}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// detached\n\n//// attached\nfn g() {}",
                        vec!["//// detached\n\n//// attached\n"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f32){let _=x >= 0.1f32 && x <= 0.1;}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// hi\n#[allow(clippy::four_forward_slashes)]\nfn a(){}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// hi\n\n//// hi\nfn a(){}",
                        vec!["//// hi\n\n//// hi\n"],
                    ),
                    ("four_forward_slashes", "//// macro\ncall!();", vec![]),
                    (
                        "empty_line_after_outer_attr",
                        "#[must_use]\n\n#[repr(C)]\n#[derive(Clone)]\nstruct S;",
                        vec!["#[must_use]\n"],
                    ),
                    (
                        "single_element_loop",
                        r#"fn f(){ for x in [1] { let _ = "break"; /*continue*/ use_it(x); } }"#,
                        vec![r#"for x in [1] { let _ = "break"; /*continue*/ use_it(x); }"#],
                    ),
                    (
                        "empty_loop",
                        "#[doc = \"panic_handler\"] fn f(){loop {}}",
                        vec!["loop {}"],
                    ),
                    (
                        "too_many_arguments",
                        "#[doc = \"fn wrong()\"] pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8) {}",
                        vec!["pub(crate) unsafe fn f(a:u8,b:u8,c:u8,d:u8,e:u8,f:u8,g:u8,h:u8)"],
                    ),
                    (
                        "impossible_comparisons",
                        "fn f(x:f64){let _=x < 2.0 && x > 1f64;}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { // note\n 1 } else { // note\n 1 }}",
                        vec!["{ // note\n 1 }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { // one\n 1 } else { // two\n 1 }}",
                        vec![],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { -x // one\n } else { -x // two\n }}",
                        vec!["{ -x // one\n }"],
                    ),
                    (
                        "if_same_then_else",
                        "fn f(){if a { 1 } else if b && let Some(_) = o { 1 }}",
                        vec![],
                    ),
                    (
                        "empty_line_after_doc_comments",
                        "/// Docs\n\nmod m {\n#[test]\nfn t(){}\n}",
                        vec!["/// Docs\n"],
                    ),
                    (
                        "empty_line_after_outer_attr",
                        "#[cold]\n\nmod m {\n#[derive(Clone)]\nstruct S;\n}",
                        vec!["#[cold]\n"],
                    ),
                    (
                        "four_forward_slashes",
                        "// ordinary\nfn f(){\n//// body\n}",
                        vec![],
                    ),
                    (
                        "four_forward_slashes",
                        "//// a\n\nfn a(){}\n    //// b\n    //// c\n\nfn b(){}",
                        vec!["//// a\n\n", "    //// b\n    //// c\n\n"],
                    ),
                ] {
                    let (acceptance, hits, _) = run_single_with_meta(
                        &mut runner,
                        "src/lib.rs",
                        text.as_bytes(),
                        standard_meta(),
                    )
                    .unwrap();
                    assert_eq!(acceptance, SyntaxAcceptance::Accepted, "{rule} {text}");
                    let actual = hits
                        .iter()
                        .filter(|hit| owners[hit.rule] == rule)
                        .map(|hit| &text[hit.start as usize..hit.end as usize])
                        .collect::<Vec<_>>();
                    assert_eq!(actual, expected, "{rule} {text}");
                }
            }
            let after = kit.snapshot().unwrap();
            assert!(after.stages["parse_ms"].calls > 0 || after.stages["projection_ms"].calls > 0);
            assert!(after.stages["match_ms"].calls > 0);
            assert!(after.stages["walk_ms"].calls > 0);
            assert_eq!(
                after.stages["compile_ms"].calls,
                before.stages["compile_ms"].calls
            );
            for (point, metric) in &after.points {
                if point.contains("symbols.intern")
                    || point.contains("encode-row")
                    || point.contains("encode_row")
                    || point.contains("NumberedFieldsService")
                    || point.starts_with("operators.")
                    || point.starts_with("execute.rule.")
                {
                    assert_eq!(
                        metric.calls,
                        before.points.get(point).map_or(0, |total| total.calls),
                        "{point} called during matching"
                    );
                }
            }
        }

        #[test]
        fn typescript_cli_streams_only_listed_files_and_keeps_refusals_local() {
            let root = tempfile::tempdir().unwrap();
            let pack = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../projects/ryo/crates/languages/providers/adapters/typescript/benchmarks/linters/oxlint");
            fs::write(root.path().join("bad.ts"), "let a: = 1;").unwrap();
            fs::write(root.path().join("good.ts"), "debugger; z = z;").unwrap();
            fs::write(root.path().join("other.ts"), "debugger;").unwrap();
            let list = root.path().join("files.txt");
            let dump = root.path().join("findings.jsonl");
            let cli = parse_cli(&[
                "--mode".into(),
                "typescript".into(),
                "--repo-root".into(),
                root.path().display().to_string(),
                "--typescript-pack".into(),
                pack.display().to_string(),
                "--files-list".into(),
                list.display().to_string(),
                "--exclude-rules".into(),
                "eslint.no-self-assign".into(),
                "--workers".into(),
                "1".into(),
                "--dump-findings".into(),
                dump.display().to_string(),
                "--profile-stages".into(),
            ])
            .unwrap();
            let run = |inventory: &str| {
                fs::write(&list, inventory).unwrap();
                let (request, rules_loaded, files_listed) = build_typescript_request(&cli).unwrap();
                assert_eq!(rules_loaded, 95);
                let meta = PassMeta {
                    pass_name: "cold",
                    rules_loaded,
                    files_listed,
                    files_selected: files_listed,
                    emit_findings_stderr: false,
                    dump_unsorted_jsonl: cli.dump_unsorted_jsonl.as_deref(),
                    dump_jsonl: None,
                    dump_dedup_jsonl: None,
                };
                let mut tsv = Vec::new();
                let report = run_cli_pass(
                    &meta,
                    &cli,
                    &cli.py_target,
                    &[(PackLanguage::Typescript, request)],
                    Some(&mut tsv),
                    true,
                )
                .unwrap();
                let points = std::str::from_utf8(&tsv)
                    .unwrap()
                    .lines()
                    .skip(1)
                    .filter_map(|line| {
                        let fields: Vec<_> = line.split('\t').collect();
                        (fields[1] == "point")
                            .then(|| (fields[2].to_owned(), fields[5].parse::<u64>().unwrap()))
                    })
                    .collect::<BTreeMap<_, _>>();
                (report, points)
            };
            let (_, setup) = run("");
            let (report, points) = run("bad.ts\ngood.ts\n");
            assert_eq!((report.tally_files, report.tally_evaluated), (2, 1));
            assert_eq!((report.tally_refused_files, report.tally_refused), (1, 1));
            assert_eq!(report.refused_error, None);
            assert_eq!(
                fs::read_to_string(dump).unwrap().trim(),
                r#"{"rule":"eslint.no-debugger","file":"good.ts","start":0,"end":9}"#
            );
            assert_eq!(
                points["ryo_operators::direct_match::concepts::compiler::service"],
                1
            );
            assert!(points["ryo_operators::direct_match::service"] > 0);
            for (name, calls) in points {
                if name.contains("symbols.intern")
                    || name.contains("NumberedFieldsService")
                    || name.contains("encode-row")
                    || name.contains("encode_row")
                    || name.starts_with("operators.")
                    || name.starts_with("execute.rule.")
                    || name.contains("SyntaxOxcParserAdapter.read")
                {
                    assert_eq!(calls, setup.get(&name).copied().unwrap_or(0), "{name}");
                }
            }
        }

        #[test]
        fn syntax_refusals_are_file_local_in_native_and_mixed_passes() {
            let root = tempfile::tempdir().unwrap();
            let adapters = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../../projects/ryo/crates/languages/providers/adapters");
            fs::write(root.path().join("a.rs"), "fn broken(").unwrap();
            fs::write(root.path().join("b.rs"), "fn f(){x=x;}").unwrap();
            fs::write(root.path().join("c.py"), "x = 1\n").unwrap();
            let inventory = root.path().join("files.txt");
            fs::write(&inventory, "a.rs\nb.rs\nc.py\n").unwrap();
            for mode in ["rust", "mixed-single", "mixed-batch"] {
                let mut cli = parse_cli(&[
                    "--mode".into(),
                    mode.into(),
                    "--repo-root".into(),
                    root.path().display().to_string(),
                    "--rust-pack".into(),
                    adapters
                        .join("rust/benchmarks/linters/clippy")
                        .display()
                        .to_string(),
                    "--python-pack".into(),
                    adapters
                        .join("python/benchmarks/linters/ruff")
                        .display()
                        .to_string(),
                    "--workers".into(),
                    if mode == "mixed-batch" { "2" } else { "1" }.into(),
                ])
                .unwrap();
                if mode != "rust" {
                    cli.files_list = Some(inventory.clone());
                }
                cli.exclude_rules.insert("empty_loop".to_owned());
                let (rust, mut rules, mut files) = build_rust_request(&cli).unwrap();
                assert_eq!((rules, files), (69, 2));
                assert!(!rust.rules.contains_key("empty_loop"));
                let mut requests = Vec::new();
                if mode != "rust" {
                    let (mut python, _count, paths, _) = build_python_request(&cli).unwrap();
                    python.rules.retain(|name, _| name == "F401");
                    assert_eq!(paths, 1);
                    rules += python.rules.len();
                    files += paths;
                    requests.push((PackLanguage::Python, python));
                }
                requests.push((PackLanguage::Rust, rust));
                let dump = root.path().join("findings.jsonl");
                let meta = PassMeta {
                    pass_name: mode,
                    rules_loaded: rules,
                    files_listed: files,
                    files_selected: files,
                    emit_findings_stderr: false,
                    dump_jsonl: Some(&dump),
                    dump_unsorted_jsonl: None,
                    dump_dedup_jsonl: None,
                };
                let report =
                    run_cli_pass(&meta, &cli, &cli.py_target, &requests, None, false).unwrap();
                assert_eq!(report.refused_error, None, "{mode}");
                assert_eq!(
                    (report.tally_refused_files, report.tally_refused),
                    (1, 1),
                    "{mode}"
                );
                assert!(
                    fs::read_to_string(dump)
                        .unwrap()
                        .contains("self_assignment"),
                    "{mode}"
                );
            }
        }

        #[cfg(unix)]
        #[test]
        fn warm_cache_invalidates_when_executable_permission_toggles_exe001() {
            use std::os::unix::fs::PermissionsExt as _;

            let root = tempfile::tempdir().unwrap();
            let cache_dir = root.path().join("cache");
            let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../../../../projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff",
            );
            let script = root.path().join("script.py");
            fs::write(&script, "#!/usr/bin/env python3\nx = 1\n").unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();

            let inventory = root.path().join("files.txt");
            fs::write(&inventory, "script.py\n").unwrap();

            let cli = parse_cli(&[
                "--mode".into(),
                "python".into(),
                "--repo-root".into(),
                root.path().display().to_string(),
                "--python-pack".into(),
                pack.display().to_string(),
                "--files-list".into(),
                inventory.display().to_string(),
                "--cache-dir".into(),
                cache_dir.display().to_string(),
                "--workers".into(),
                "1".into(),
            ])
            .unwrap();

            let (mut req, _rules, files, py_target) = build_python_request(&cli).unwrap();
            req.rules.retain(|name, _| name == "EXE001");
            assert_eq!(req.rules.len(), 1);
            assert_eq!(files, 1);

            let run_once = |pass_name: &'static str| {
                let meta = PassMeta {
                    pass_name,
                    rules_loaded: 1,
                    files_listed: 1,
                    files_selected: 1,
                    emit_findings_stderr: false,
                    dump_unsorted_jsonl: None,
                    dump_jsonl: None,
                    dump_dedup_jsonl: None,
                };
                run_cli_pass(
                    &meta,
                    &cli,
                    &py_target,
                    &[(PackLanguage::Python, req.clone())],
                    None,
                    false,
                )
                .unwrap()
            };

            // Cold run (0o644, non-executable): EXE001 fires, evaluated live.
            let cold = run_once("cold");
            assert_eq!(cold.canonical_dedup_findings, 1);
            assert_eq!(cold.tally_evaluated, 1);
            assert_eq!(cold.cache_replayed, 0);

            // Warm run with unchanged 0o644 permissions: replayed from cache.
            let warm = run_once("warm");
            assert_eq!(warm.canonical_dedup_findings, 1);
            assert_eq!(warm.tally_evaluated, 0);
            assert_eq!(warm.tally_files, 0);
            assert_eq!(warm.cache_replayed, 1);

            // Toggle executable bit to 0o755 without editing file contents: cache MUST miss and EXE001 clears!
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
            let after_chmod = run_once("after-chmod");
            assert_eq!(after_chmod.canonical_dedup_findings, 0);
            assert_eq!(after_chmod.tally_evaluated, 1);
            assert_eq!(after_chmod.cache_replayed, 0);
        }

        #[test]
        fn overlapping_alloc_tracking_guards_never_disable_tracking_prematurely() {
            let guard_a = AllocTrackingGuard::enable();
            assert!(alloc_tracking_enabled());
            let guard_b = AllocTrackingGuard::enable();
            assert!(alloc_tracking_enabled());
            drop(guard_a);
            assert!(
                alloc_tracking_enabled(),
                "dropping guard_a must not disable tracking while guard_b is still active"
            );
            drop(guard_b);
        }
    }
}
