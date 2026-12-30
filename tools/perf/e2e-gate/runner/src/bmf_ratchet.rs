//! Deterministic Multi-Language BMF Ratchet (`e2e-shootout bmf-ratchet`).
//!
//! Executes a fixed synthetic multi-language workload (`python`, `typescript`,
//! `json-vacuum`, `yaml-vacuum`) single-threaded with `ExecutionProfile`,
//! `ExclusiveProfiler`, and process-wide `CountingAlloc` (`ALLOC_TRACKING = true`),
//! emitting a valid Asymptote Bencher Metric Format (BMF) JSON object containing
//! deterministic, runner-independent metrics:
//! - `nodes_visited`
//! - `anchor_dispatches`
//! - `dispatches_per_1k_nodes`
//! - `matcher_calls` (`ExclusiveProfiler` exact `matcher::service` call count)
//! - `dag_steps` (`ExclusiveProfiler` exact `decision_dag::service` dispatch count)
//! - `alloc_count` (full-pipeline `CountingAlloc` delta: `fs::read` + parse + match + publish)
//! - `alloc_bytes` (full-pipeline `CountingAlloc` delta: `fs::read` + parse + match + publish)
//! - `alloc_bytes_per_source_byte` (`alloc_bytes / source_bytes`)
//! - `allocs_per_kb` (`alloc_count * 1024 / source_bytes`)
//!
//! Instrumented-stage allocation totals (`stage_alloc_count`, `stage_alloc_bytes`) are also
//! recorded on `RatchetMetrics` and cross-checked (`alloc_bytes >= stage_alloc_bytes`).

use crate::all_packs::{NoopSdkLoader, NoopSdkSink, canonical_pack_dir, spec_for};
use crate::{AllocTrackingGuard, PackLanguage, discover_rule_names, module_paths};
use exclusive::ExclusiveProfiler;
use ryo_python::settings::{PythonTargetVersion, Settings as PythonSettings};
use ryo_sdk::query::{
    BatchBytes, BatchCache, BatchPath, ExecutionWorkers, MatchHit, ProfileRecording, ProviderName,
    QueryModule, QueryPackSpec, RecordedProfile, RuleSource, RunEntryServicePort, RunRequest,
    ScreeningPolicy, SdkModuleName, SdkModuleSource, SdkRuleName, SdkRuleSource, SdkSettings,
    SourceFile,
};
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MATCHER_SERVICE_POINT: &str = "ryo_operators::direct_match::concepts::matcher::service";
const DECISION_DAG_SERVICE_POINT: &str =
    "ryo_operators::direct_match::concepts::decision_dag::service";

fn format_error(args: std::fmt::Arguments<'_>) -> String {
    let mut out = String::new();
    if out.write_fmt(args).is_err() {
        unreachable!("writing to String cannot fail");
    }
    out
}

/// Single BMF measure matching Asymptote's `MetricSchema` (`deny_unknown_fields`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct BmfMeasure {
    pub(crate) value: f64,
}

/// Pinned workload invariants enforced fail-closed per deterministic BMF benchmark.
#[derive(Clone, Copy, Debug)]
struct WorkloadExpectation {
    expected_files: usize,
    expected_rules: usize,
    expected_dedup_hits: usize,
    expected_sha256_dedup: &'static str,
    min_nodes_visited: u64,
    min_anchor_dispatches: u64,
}

const PYTHON_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 418,
    expected_dedup_hits: 80,
    expected_sha256_dedup: "f574ea16aa11fa63ab78a04edb0109ad59aabb6392e6a53b9791930b9a9235b3",
    min_nodes_visited: 8_000,
    min_anchor_dispatches: 150,
};

const TYPESCRIPT_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 96,
    expected_dedup_hits: 15,
    expected_sha256_dedup: "405a0b1a47d8b77efb7e3a10ecb0d012fc4b9c83b3ab7afb6840c0c2c9246ccb",
    min_nodes_visited: 2_800,
    min_anchor_dispatches: 500,
};

const JSON_VACUUM_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 51,
    expected_dedup_hits: 302,
    expected_sha256_dedup: "70dff0cdd0ed7406a196c38407338f1ff4fb72f2f6d95009bda725b83dc7d7dc",
    min_nodes_visited: 2_400,
    min_anchor_dispatches: 150,
};

const YAML_VACUUM_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 64,
    expected_dedup_hits: 205,
    expected_sha256_dedup: "bfc68d9f39a63f19624909342bb498fd15d2ff3ede87175d9be32b1f683d3ffd",
    min_nodes_visited: 7_500,
    min_anchor_dispatches: 150,
};

/// Deterministic execution and allocation metrics for one synthetic workload.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RatchetMetrics {
    pub(crate) files_evaluated: usize,
    pub(crate) rules_compiled: usize,
    pub(crate) hits_emitted: usize,
    pub(crate) source_bytes: u64,
    pub(crate) nodes_visited: u64,
    pub(crate) anchor_dispatches: u64,
    pub(crate) dispatches_per_1k_nodes: f64,
    /// Exact `matcher::service` invocations recorded by `ExclusiveProfiler`.
    pub(crate) matcher_calls: u64,
    /// Exact `decision_dag::service` dispatches recorded by `ExclusiveProfiler`.
    pub(crate) dag_steps: u64,
    /// Instrumented-stage allocation count (`ExclusiveProfiler` stages only).
    pub(crate) stage_alloc_count: u64,
    /// Instrumented-stage allocated bytes (`ExclusiveProfiler` stages only).
    pub(crate) stage_alloc_bytes: u64,
    /// Full-pipeline `CountingAlloc` count covering `fs::read`, parse, match, and publish.
    pub(crate) alloc_count: u64,
    /// Full-pipeline `CountingAlloc` bytes covering `fs::read`, parse, match, and publish.
    pub(crate) alloc_bytes: u64,
    pub(crate) alloc_bytes_per_source_byte: f64,
    pub(crate) allocs_per_kb: f64,
}

impl RatchetMetrics {
    fn to_bmf_measures(&self) -> BTreeMap<&'static str, BmfMeasure> {
        let mut measures = BTreeMap::new();
        measures.insert(
            "alloc_bytes",
            BmfMeasure {
                value: self.alloc_bytes as f64,
            },
        );
        measures.insert(
            "alloc_bytes_per_source_byte",
            BmfMeasure {
                value: self.alloc_bytes_per_source_byte,
            },
        );
        measures.insert(
            "alloc_count",
            BmfMeasure {
                value: self.alloc_count as f64,
            },
        );
        measures.insert(
            "allocs_per_kb",
            BmfMeasure {
                value: self.allocs_per_kb,
            },
        );
        measures.insert(
            "anchor_dispatches",
            BmfMeasure {
                value: self.anchor_dispatches as f64,
            },
        );
        measures.insert(
            "dag_steps",
            BmfMeasure {
                value: self.dag_steps as f64,
            },
        );
        measures.insert(
            "dispatches_per_1k_nodes",
            BmfMeasure {
                value: self.dispatches_per_1k_nodes,
            },
        );
        measures.insert(
            "matcher_calls",
            BmfMeasure {
                value: self.matcher_calls as f64,
            },
        );
        measures.insert(
            "nodes_visited",
            BmfMeasure {
                value: self.nodes_visited as f64,
            },
        );
        measures
    }
}

fn synth_python_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    for i in 0..40_usize {
        if writeln!(&mut out, "import os as unused_os_{i}  # noqa: E501").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("\nDATA = {\n");
    for i in 0..250_usize {
        if writeln!(&mut out, "    ({i}, {}): ({}, {}),", i + 1, i + 1, i + 2).is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("}\n\ndef process(obj, flag):\n    total = 0\n");
    for i in 0..250_usize {
        if writeln!(
            &mut out,
            "    total += obj.alpha_{}.beta_{}({i}, flag)",
            i % 16,
            i % 8
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("    return total\n");
    out
}

fn synth_typescript_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str("export const TABLE = {\n");
    for i in 0..300_usize {
        if writeln!(&mut out, "  key_{i}: {i},").is_err() {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("};\n");
    for i in 0..120_usize {
        if i % 8 == 0 {
            if writeln!(
                &mut out,
                "export function fn_{i}(x: number) {{ if (x === {i}) {{ return {i}; }} }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if i % 8 == 1 {
            if writeln!(
                &mut out,
                "export function fn_{i}(x: number): number {{ return x + {i}; return {i}; }}"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
        } else if writeln!(
            &mut out,
            "export function fn_{i}(x: number): number {{ if (x === {i}) {{ return {i}; }} return x + 1; }}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

fn synth_json_vacuum_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str(
        "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"Ratchet\", \"version\": \"1.0\"},\n  \"paths\": {},\n  \"components\": {\"schemas\": {\n",
    );
    for i in 0..300_usize {
        if i > 0 {
            out.push_str(",\n");
        }
        if write!(
            &mut out,
            "    \"Schema_{i}\": {{\"type\": \"object\", \"description\": \"schema {i}\"}}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out.push_str("\n  }}\n}\n");
    out
}

fn synth_yaml_vacuum_fixture() -> String {
    let mut out = String::with_capacity(32 * 1024);
    out.push_str(
        "openapi: '3.0.3'\ninfo:\n  title: Ratchet\n  version: '1.0'\npaths: {}\ncomponents:\n  schemas:\n",
    );
    for i in 0..200_usize {
        if writeln!(
            &mut out,
            "    Schema_{i}:\n      type: object\n      description: schema {i}"
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
    }
    out
}

fn load_pack_spec_and_modules(
    pack: &Path,
    fragment_prefix: &str,
) -> Result<(QueryPackSpec, Vec<QueryModule>), String> {
    let rules = discover_rule_names(pack)?;
    let mod_paths = module_paths(pack, None, Some(fragment_prefix))?;
    let mut modules = Vec::with_capacity(mod_paths.len());
    let mut err_buf = String::new();
    for (key, rel) in mod_paths {
        let file = pack.join(rel);
        if file.is_file() {
            let meta = match fs::metadata(&file) {
                Ok(meta) => meta,
                Err(err) => {
                    err_buf.clear();
                    if write!(&mut err_buf, "read {}: {err}", file.display()).is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            };
            if meta.len() > MAX_FILE_BYTES {
                err_buf.clear();
                if write!(
                    &mut err_buf,
                    "read {}: exceeds {MAX_FILE_BYTES} bytes",
                    file.display()
                )
                .is_err()
                {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
            let body = match fs::read_to_string(&file) {
                Ok(body) => body,
                Err(err) => {
                    err_buf.clear();
                    if write!(&mut err_buf, "read {}: {err}", file.display()).is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            };
            modules.push(QueryModule {
                module_name: SdkModuleName(key),
                module_source: SdkModuleSource(body),
            });
        }
    }
    let mut rule_sources = Vec::with_capacity(rules.len());
    for name in rules {
        let query_path = pack.join("rules").join(&name).join("query.ryoql");
        let meta = match fs::metadata(&query_path) {
            Ok(meta) => meta,
            Err(err) => {
                err_buf.clear();
                if write!(&mut err_buf, "read {}: {err}", query_path.display()).is_err() {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        if meta.len() > MAX_FILE_BYTES {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "read {}: exceeds {MAX_FILE_BYTES} bytes",
                query_path.display()
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let query = match fs::read_to_string(&query_path) {
            Ok(query) => query,
            Err(err) => {
                err_buf.clear();
                if write!(&mut err_buf, "read {}: {err}", query_path.display()).is_err() {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        rule_sources.push(RuleSource {
            rule_name: SdkRuleName(name),
            rule_source: SdkRuleSource(query),
        });
    }
    Ok((
        QueryPackSpec {
            pack_rules: rule_sources,
            pack_settings: Vec::new(),
        },
        modules,
    ))
}

/// Measure all four deterministic synthetic workloads and return their BMF document.
pub(crate) fn collect_bmf_ratchet()
-> Result<BTreeMap<String, BTreeMap<&'static str, BmfMeasure>>, String> {
    let _alloc_guard = AllocTrackingGuard::enable();
    let mut bmf = BTreeMap::new();

    macro_rules! measure_provider {
        ($make_provider:expr, $input:expr) => {{
            let profiler = ExclusiveProfiler::default();
            let provider = ($make_provider)(profiler.clone());
            let runner = SdkSettings {
                provider_name: ProviderName($input.language_name.to_owned()),
                workers: ExecutionWorkers::Single,
                cache: BatchCache::Off,
                screening: ScreeningPolicy::Screened,
                modules: $input.modules.to_vec(),
            }
            .bind_instrumented(&provider, NoopSdkLoader, NoopSdkSink, profiler.clone());
            measure_with_runner(&profiler, &runner, &$input)
        }};
    }

    // 1. Python (Ruff)
    {
        let spec = spec_for(PackLanguage::Python);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let (pack_spec, modules) = load_pack_spec_and_modules(&pack, spec.fragment_prefix)?;
        let py_src = synth_python_fixture();
        let input = WorkloadInput {
            language_name: spec.language_dir,
            pack_spec: &pack_spec,
            modules: &modules,
            file_name: "ratchet.py",
            warmup_content: b"x = 1\n",
            content: py_src.as_bytes(),
            expect: PYTHON_EXPECTATION,
        };
        let metrics = measure_provider!(
            |kit| ryo_python::factory::new(kit, PythonSettings::new(PythonTargetVersion::Py312)),
            input
        )?;
        bmf.insert(
            String::from("e2e-ratchet/python"),
            metrics.to_bmf_measures(),
        );
    }

    // 2. TypeScript (Oxlint)
    {
        let spec = spec_for(PackLanguage::Typescript);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let (pack_spec, modules) = load_pack_spec_and_modules(&pack, spec.fragment_prefix)?;
        let ts_src = synth_typescript_fixture();
        let input = WorkloadInput {
            language_name: spec.language_dir,
            pack_spec: &pack_spec,
            modules: &modules,
            file_name: "ratchet.ts",
            warmup_content: b"export const x = 1;\n",
            content: ts_src.as_bytes(),
            expect: TYPESCRIPT_EXPECTATION,
        };
        let metrics = measure_provider!(ryo_typescript::factory::new, input)?;
        bmf.insert(
            String::from("e2e-ratchet/typescript"),
            metrics.to_bmf_measures(),
        );
    }

    // 3. JSON (Vacuum)
    {
        let spec = spec_for(PackLanguage::JsonVacuum);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let (pack_spec, modules) = load_pack_spec_and_modules(&pack, spec.fragment_prefix)?;
        let json_src = synth_json_vacuum_fixture();
        let input = WorkloadInput {
            language_name: spec.language_dir,
            pack_spec: &pack_spec,
            modules: &modules,
            file_name: "ratchet.json",
            warmup_content: b"{\"openapi\":\"3.0.3\"}\n",
            content: json_src.as_bytes(),
            expect: JSON_VACUUM_EXPECTATION,
        };
        let metrics = measure_provider!(ryo_json::factory::new, input)?;
        bmf.insert(
            String::from("e2e-ratchet/json-vacuum"),
            metrics.to_bmf_measures(),
        );
    }

    // 4. YAML (Vacuum)
    {
        let spec = spec_for(PackLanguage::YamlVacuum);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let (pack_spec, modules) = load_pack_spec_and_modules(&pack, spec.fragment_prefix)?;
        let yaml_src = synth_yaml_vacuum_fixture();
        let input = WorkloadInput {
            language_name: spec.language_dir,
            pack_spec: &pack_spec,
            modules: &modules,
            file_name: "ratchet.yaml",
            warmup_content: b"openapi: '3.0.3'\n",
            content: yaml_src.as_bytes(),
            expect: YAML_VACUUM_EXPECTATION,
        };
        let metrics = measure_provider!(ryo_yaml::factory::new, input)?;
        bmf.insert(
            String::from("e2e-ratchet/yaml-vacuum"),
            metrics.to_bmf_measures(),
        );
    }

    Ok(bmf)
}

/// Canonical finding record serialized in exact alphabetical field order matching `serde_json::json!`.
#[derive(Serialize)]
struct CanonicalFinding<'a> {
    end: u32,
    file: &'a str,
    rule: &'a str,
    start: u32,
}

/// Compute canonical `(dedup_count, sha256_dedup)` over sorted unique canonical JSONL finding lines
/// so duplicate-flooding a single finding or losing any expected rule/span identity fails closed.
fn canonical_findings_dedup_digest(
    file_name: &str,
    rules: &[RuleSource],
    hits: &[MatchHit],
) -> Result<(usize, String), String> {
    let mut arena: Vec<u8> = Vec::with_capacity(hits.len().saturating_mul(96));
    let mut ranges: Vec<(usize, usize)> = Vec::with_capacity(hits.len());
    let mut err_buf = String::new();
    for hit in hits {
        let Some(rule) = rules.get(hit.rule.0) else {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{file_name}: hit rule ordinal {} out of bounds",
                hit.rule.0
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        };
        let start = arena.len();
        let finding = CanonicalFinding {
            end: hit.end.0,
            file: file_name,
            rule: rule.rule_name.0.as_str(),
            start: hit.start.0,
        };
        if let Err(err) = serde_json::to_writer(&mut arena, &finding) {
            err_buf.clear();
            if write!(&mut err_buf, "{file_name}: serialize finding failed: {err}").is_err() {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let end = arena.len();
        ranges.push((start, end));
    }
    ranges.sort_unstable_by(|&(a_s, a_e), &(b_s, b_e)| arena[a_s..a_e].cmp(&arena[b_s..b_e]));
    ranges.dedup_by(|&mut (a_s, a_e), &mut (b_s, b_e)| arena[a_s..a_e] == arena[b_s..b_e]);
    let mut hasher = Sha256::new();
    for &(start, end) in &ranges {
        hasher.update(&arena[start..end]);
        hasher.update(b"\n");
    }
    let mut hex = String::with_capacity(64);
    if write!(&mut hex, "{:x}", hasher.finalize()).is_err() {
        unreachable!("writing to String cannot fail");
    }
    Ok((ranges.len(), hex))
}

struct WorkloadInput<'a> {
    language_name: &'a str,
    pack_spec: &'a QueryPackSpec,
    modules: &'a [QueryModule],
    file_name: &'a str,
    warmup_content: &'a [u8],
    content: &'a [u8],
    expect: WorkloadExpectation,
}

struct WorkloadObserved<'a> {
    file_name: &'a str,
    files_evaluated: usize,
    rules_compiled: usize,
    dedup_hits: usize,
    sha256_dedup: &'a str,
    nodes_visited: u64,
    anchor_dispatches: u64,
}

fn verify_workload_expectation(
    obs: &WorkloadObserved<'_>,
    expect: WorkloadExpectation,
) -> Result<(), String> {
    let file_name = obs.file_name;
    if obs.files_evaluated != expect.expected_files {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet evaluated {} files (expected exact {})",
            obs.files_evaluated, expect.expected_files
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    if obs.rules_compiled != expect.expected_rules {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet compiled {} rules (expected exact {})",
            obs.rules_compiled, expect.expected_rules
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    if obs.dedup_hits != expect.expected_dedup_hits {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet produced {} unique canonical hits (expected exact {}, sha256_dedup={})",
            obs.dedup_hits, expect.expected_dedup_hits, obs.sha256_dedup
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    if obs.sha256_dedup != expect.expected_sha256_dedup {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet canonical finding sha256_dedup mismatch: got {}, expected {}",
            obs.sha256_dedup, expect.expected_sha256_dedup
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    if obs.nodes_visited < expect.min_nodes_visited {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet visited {} AST nodes (expected >= {})",
            obs.nodes_visited, expect.min_nodes_visited
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    if obs.anchor_dispatches < expect.min_anchor_dispatches {
        let mut msg = String::new();
        if write!(
            &mut msg,
            "{file_name}: BMF ratchet recorded {} anchor dispatches (expected >= {})",
            obs.anchor_dispatches, expect.min_anchor_dispatches
        )
        .is_err()
        {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    Ok(())
}

fn measure_with_runner<R: RunEntryServicePort>(
    profiler: &ExclusiveProfiler,
    runner: &R,
    input: &WorkloadInput<'_>,
) -> Result<RatchetMetrics, String> {
    let file_name = input.file_name;
    let compiled = runner
        .compile(input.pack_spec.clone())
        .map_err(|err| format_error(format_args!("{file_name}: compile failed: {err}")))?;
    let rules_compiled = compiled.compiled_rule_count.0;
    runner
        .run(RunRequest {
            program: compiled.clone(),
            files: vec![SourceFile {
                path: BatchPath(file_name.to_owned()),
                source: BatchBytes(input.warmup_content.to_vec()),
            }],
            recording: ProfileRecording::On,
        })
        .map_err(|err| format_error(format_args!("{file_name}: warmup failed: {err}")))?;
    profiler
        .reset()
        .map_err(|err| format_error(format_args!("profiler reset failed: {err}")))?;

    // Materialize the input fixture on disk BEFORE starting the measurement window so `fs::read`
    // storage allocation is honestly captured by the full-pipeline `CountingAlloc` delta.
    let tmp_dir =
        tempfile::tempdir().map_err(|err| format_error(format_args!("tempdir failed: {err}")))?;
    let fixture_path = tmp_dir.path().join(file_name);
    fs::write(&fixture_path, input.content)
        .map_err(|err| format_error(format_args!("write {}: {err}", fixture_path.display())))?;
    let fixture_meta = fs::metadata(&fixture_path)
        .map_err(|err| format_error(format_args!("stat {}: {err}", fixture_path.display())))?;
    if fixture_meta.len() > MAX_FILE_BYTES {
        return Err(format_error(format_args!(
            "read {}: exceeds {MAX_FILE_BYTES} bytes",
            fixture_path.display()
        )));
    }

    let (before_alloc_count, before_alloc_bytes) = exclusive::thread_alloc_totals();
    let disk_bytes = fs::read(&fixture_path)
        .map_err(|err| format_error(format_args!("read {}: {err}", fixture_path.display())))?;
    let report = runner
        .run(RunRequest {
            program: compiled,
            files: vec![SourceFile {
                path: BatchPath(file_name.to_owned()),
                source: BatchBytes(disk_bytes),
            }],
            recording: ProfileRecording::On,
        })
        .map_err(|err| format_error(format_args!("{file_name}: execution failed: {err}")))?;
    let hits: Vec<MatchHit> = report
        .files
        .into_iter()
        .flat_map(|file| file.hits)
        .collect();
    let hits_emitted = hits.len();
    let (dedup_hits, sha256_dedup) =
        canonical_findings_dedup_digest(file_name, &input.pack_spec.pack_rules, &hits)?;
    drop(hits);
    let (after_alloc_count, after_alloc_bytes) = exclusive::thread_alloc_totals();

    let snapshot = profiler
        .snapshot()
        .map_err(|err| format_error(format_args!("profiler snapshot failed: {err}")))?;
    let mut stage_alloc_count = 0_u128;
    let mut stage_alloc_bytes = 0_u128;
    for totals in snapshot.stages.values() {
        stage_alloc_count = stage_alloc_count.saturating_add(totals.self_alloc_count);
        stage_alloc_bytes = stage_alloc_bytes.saturating_add(totals.self_alloc_bytes);
    }
    let Some(matcher_totals) = snapshot.points.get(MATCHER_SERVICE_POINT) else {
        return Err(format_error(format_args!(
            "{file_name}: missing ExclusiveProfiler point {MATCHER_SERVICE_POINT}"
        )));
    };
    let Some(dag_totals) = snapshot.points.get(DECISION_DAG_SERVICE_POINT) else {
        return Err(format_error(format_args!(
            "{file_name}: missing ExclusiveProfiler point {DECISION_DAG_SERVICE_POINT}"
        )));
    };
    let matcher_calls = matcher_totals.calls;
    let dag_steps = dag_totals.calls;

    let RecordedProfile::Recorded(exec_profile) = report.profile else {
        return Err(format_error(format_args!(
            "{file_name}: missing recorded execution profile"
        )));
    };
    let files_evaluated = exec_profile.files_seen.0;
    let nodes_visited = u64::try_from(exec_profile.nodes_visited.0)
        .map_err(|_| format_error(format_args!("{file_name}: nodes_visited exceeds u64::MAX")))?;
    let anchor_dispatches = u64::try_from(exec_profile.anchor_dispatches.0).map_err(|_| {
        format_error(format_args!(
            "{file_name}: anchor_dispatches exceeds u64::MAX"
        ))
    })?;
    verify_workload_expectation(
        &WorkloadObserved {
            file_name,
            files_evaluated,
            rules_compiled,
            dedup_hits,
            sha256_dedup: &sha256_dedup,
            nodes_visited,
            anchor_dispatches,
        },
        input.expect,
    )?;
    let dispatches_per_1k_nodes = ((anchor_dispatches as f64) * 1_000.0) / (nodes_visited as f64);
    let source_bytes = u64::try_from(input.content.len())
        .map_err(|_| format_error(format_args!("{file_name}: source_bytes exceeds u64::MAX")))?;
    let stage_alloc_count_u64 = u64::try_from(stage_alloc_count).map_err(|_| {
        format_error(format_args!(
            "{file_name}: stage_alloc_count exceeds u64::MAX"
        ))
    })?;
    let stage_alloc_bytes_u64 = u64::try_from(stage_alloc_bytes).map_err(|_| {
        format_error(format_args!(
            "{file_name}: stage_alloc_bytes exceeds u64::MAX"
        ))
    })?;
    let process_alloc_count = after_alloc_count.wrapping_sub(before_alloc_count);
    let process_alloc_bytes = after_alloc_bytes.wrapping_sub(before_alloc_bytes);
    if process_alloc_bytes < stage_alloc_bytes_u64 || process_alloc_count < stage_alloc_count_u64 {
        return Err(format_error(format_args!(
            "{file_name}: process CountingAlloc delta ({process_alloc_count} allocs, {process_alloc_bytes} bytes) < instrumented stage totals ({stage_alloc_count_u64} allocs, {stage_alloc_bytes_u64} bytes)"
        )));
    }
    let denom_bytes = (source_bytes.max(1)) as f64;
    let alloc_bytes_per_source_byte = (process_alloc_bytes as f64) / denom_bytes;
    let allocs_per_kb = ((process_alloc_count as f64) * 1_024.0) / denom_bytes;

    Ok(RatchetMetrics {
        files_evaluated,
        rules_compiled,
        hits_emitted,
        source_bytes,
        nodes_visited,
        anchor_dispatches,
        dispatches_per_1k_nodes,
        matcher_calls,
        dag_steps,
        stage_alloc_count: stage_alloc_count_u64,
        stage_alloc_bytes: stage_alloc_bytes_u64,
        alloc_count: process_alloc_count,
        alloc_bytes: process_alloc_bytes,
        alloc_bytes_per_source_byte,
        allocs_per_kb,
    })
}

/// Entry point for `e2e-shootout bmf-ratchet`.
pub(crate) fn run_bmf_ratchet(args: &[String]) -> Result<(), String> {
    if let Some(arg) = args.first() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("Usage: e2e-shootout bmf-ratchet");
                println!(
                    "Runs deterministic multi-language workloads and prints Asymptote BMF JSON to stdout."
                );
                return Ok(());
            }
            other => {
                return Err(format_error(format_args!(
                    "unknown bmf-ratchet argument: {other}"
                )));
            }
        }
    }
    let bmf = collect_bmf_ratchet()?;
    let json = serde_json::to_string_pretty(&bmf)
        .map_err(|err| format_error(format_args!("failed to serialize BMF JSON: {err}")))?;
    println!("{json}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bmf_ratchet_emits_valid_deterministic_asymptote_bmf() {
        let first = collect_bmf_ratchet().expect("first bmf-ratchet run");
        let second = collect_bmf_ratchet().expect("second bmf-ratchet run");

        assert_eq!(first.len(), 4);
        for expected_bench in [
            "e2e-ratchet/json-vacuum",
            "e2e-ratchet/python",
            "e2e-ratchet/typescript",
            "e2e-ratchet/yaml-vacuum",
        ] {
            let m1 = first
                .get(expected_bench)
                .unwrap_or_else(|| panic!("missing benchmark {expected_bench}"));
            let m2 = second
                .get(expected_bench)
                .unwrap_or_else(|| panic!("missing benchmark {expected_bench} on rerun"));

            for expected_measure in [
                "nodes_visited",
                "anchor_dispatches",
                "dispatches_per_1k_nodes",
                "matcher_calls",
                "dag_steps",
                "alloc_count",
                "alloc_bytes",
                "alloc_bytes_per_source_byte",
                "allocs_per_kb",
            ] {
                let v1 = m1
                    .get(expected_measure)
                    .unwrap_or_else(|| panic!("missing {expected_bench}/{expected_measure}"))
                    .value;
                let v2 = m2
                    .get(expected_measure)
                    .unwrap_or_else(|| {
                        panic!("missing {expected_bench}/{expected_measure} on rerun")
                    })
                    .value;
                assert!(
                    v1.is_finite() && v1 >= 0.0,
                    "{expected_bench}/{expected_measure} invalid: {v1}"
                );
                assert_eq!(
                    v1, v2,
                    "{expected_bench}/{expected_measure} must be deterministic across runs"
                );
            }

            assert!(
                m1["nodes_visited"].value > 0.0,
                "{expected_bench} visited 0 nodes"
            );
            assert!(
                m1["anchor_dispatches"].value > 0.0,
                "{expected_bench} recorded 0 anchor dispatches"
            );
            assert!(
                m1["dispatches_per_1k_nodes"].value > 0.0,
                "{expected_bench} recorded 0 dispatches_per_1k_nodes"
            );
            assert!(
                m1["matcher_calls"].value > 0.0,
                "{expected_bench} recorded 0 matcher_calls"
            );
            assert!(
                m1["dag_steps"].value > 0.0,
                "{expected_bench} recorded 0 dag_steps"
            );
            assert!(
                m1["alloc_count"].value > 0.0,
                "{expected_bench} recorded 0 allocs"
            );
            assert!(
                m1["alloc_bytes"].value > 0.0,
                "{expected_bench} recorded 0 alloc bytes"
            );
        }

        // Verify JSON wire format matches Asymptote's MetricsSchema exactly (no unknown fields).
        let text = serde_json::to_string_pretty(&first).expect("serialize BMF");
        let parsed: BTreeMap<String, BTreeMap<String, BTreeMap<String, f64>>> =
            serde_json::from_str(&text).expect("parse BMF");
        for (bench, measures) in &parsed {
            assert!(!bench.is_empty());
            for (name, fields) in measures {
                assert!(!name.is_empty());
                assert_eq!(fields.len(), 1);
                let val = fields["value"];
                assert!(val.is_finite() && val >= 0.0);
            }
        }
    }

    #[test]
    fn workload_expectation_rejects_partial_hits_duplicates_wrong_files_or_missing_rules() {
        use ryo_sdk::query::{ByteOffset, HitIdentity, NodeKindCode, RuleIndex};

        let valid = WorkloadObserved {
            file_name: "ratchet.py",
            files_evaluated: 1,
            rules_compiled: 418,
            dedup_hits: PYTHON_EXPECTATION.expected_dedup_hits,
            sha256_dedup: PYTHON_EXPECTATION.expected_sha256_dedup,
            nodes_visited: 8_856,
            anchor_dispatches: 221,
        };
        assert!(verify_workload_expectation(&valid, PYTHON_EXPECTATION).is_ok());

        // Codex R4.05 counterexample: emitting 80 copies of 1 valid finding must fail immediately!
        let dup_hit = MatchHit {
            rule: RuleIndex(0),
            id: HitIdentity {
                anchor_start: ByteOffset(0_u32),
                anchor_end: ByteOffset(9_u32),
                anchor_kind: NodeKindCode(1_u16),
            },
            start: ByteOffset(0_u32),
            end: ByteOffset(9_u32),
        };
        let dup_80 = vec![dup_hit; 80];
        let rules = vec![RuleSource {
            rule_name: SdkRuleName(String::from("F401")),
            rule_source: SdkRuleSource(String::new()),
        }];
        let (dedup_count, dup_sha) =
            canonical_findings_dedup_digest("ratchet.py", &rules, &dup_80).expect("digest");
        assert_eq!(dedup_count, 1);
        let err_dups = verify_workload_expectation(
            &WorkloadObserved {
                dedup_hits: dedup_count,
                sha256_dedup: &dup_sha,
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("80 copies of 1 finding must fail");
        assert!(err_dups.contains("unique canonical hits"), "{err_dups}");

        // Exact dedup count with wrong canonical digest must also fail closed!
        let err_sha = verify_workload_expectation(
            &WorkloadObserved {
                sha256_dedup: "0000000000000000000000000000000000000000000000000000000000000000",
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("wrong canonical finding digest must fail");
        assert!(err_sha.contains("sha256_dedup mismatch"), "{err_sha}");

        let err_files = verify_workload_expectation(
            &WorkloadObserved {
                files_evaluated: 0,
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("wrong file count must fail");
        assert!(err_files.contains("files"), "{err_files}");

        let err_rules = verify_workload_expectation(
            &WorkloadObserved {
                rules_compiled: 417,
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("missing rule must fail");
        assert!(err_rules.contains("rules"), "{err_rules}");

        let err_nodes = verify_workload_expectation(
            &WorkloadObserved {
                nodes_visited: 10,
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("truncated node count must fail");
        assert!(err_nodes.contains("AST nodes"), "{err_nodes}");

        let err_disp = verify_workload_expectation(
            &WorkloadObserved {
                anchor_dispatches: 1,
                ..valid
            },
            PYTHON_EXPECTATION,
        )
        .expect_err("truncated dispatches must fail");
        assert!(err_disp.contains("anchor dispatches"), "{err_disp}");
    }

    #[test]
    fn process_wide_alloc_bytes_captures_fs_read_storage_on_large_whitespace_input() {
        let _alloc_guard = AllocTrackingGuard::enable();
        let spec = spec_for(PackLanguage::JsonVacuum);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let (pack_spec, modules) =
            load_pack_spec_and_modules(&pack, spec.fragment_prefix).expect("load json vacuum");

        let tiny = b"{}";
        let mut padded = vec![b' '; 1_048_576];
        padded[0] = b'{';
        padded[1_048_575] = b'}';

        let measure_raw = |bytes: &[u8]| -> (u64, u64) {
            let tmp = tempfile::tempdir().expect("tempdir");
            let path = tmp.path().join("ws.json");
            fs::write(&path, bytes).expect("write");
            let profiler = ExclusiveProfiler::default();
            let provider = ryo_json::factory::new(profiler.clone());
            let runner = SdkSettings {
                provider_name: ProviderName(spec.language_dir.to_owned()),
                workers: ExecutionWorkers::Single,
                cache: BatchCache::Off,
                screening: ScreeningPolicy::Screened,
                modules: modules.clone(),
            }
            .bind_instrumented(&provider, NoopSdkLoader, NoopSdkSink, profiler.clone());
            let compiled = runner
                .compile(pack_spec.clone())
                .expect("compile json vacuum");
            // Align stage totals with the same read-through-publication window as the allocator.
            assert!(profiler.reset().is_ok());
            let (_, before_bytes) = exclusive::thread_alloc_totals();
            let read_buf = fs::read(&path).expect("read");
            let report = runner
                .run(RunRequest {
                    program: compiled,
                    files: vec![SourceFile {
                        path: BatchPath(String::from("ws.json")),
                        source: BatchBytes(read_buf),
                    }],
                    recording: ProfileRecording::On,
                })
                .expect("exec");
            let hits = report
                .files
                .into_iter()
                .next()
                .map(|file| file.hits)
                .unwrap_or_default();
            drop(
                canonical_findings_dedup_digest("ws.json", &pack_spec.pack_rules, &hits)
                    .expect("digest"),
            );
            drop(hits);
            let (_, after_bytes) = exclusive::thread_alloc_totals();
            let snap = profiler.snapshot().expect("snap");
            let stage_bytes: u64 = snap
                .stages
                .values()
                .map(|t| u64::try_from(t.self_alloc_bytes).unwrap_or(u64::MAX))
                .sum();
            (after_bytes.wrapping_sub(before_bytes), stage_bytes)
        };

        let (tiny_proc, _tiny_stage) = measure_raw(tiny);
        let (big_proc, big_stage) = measure_raw(&padded);
        assert!(
            big_proc >= tiny_proc + 1_048_576,
            "1 MiB whitespace input must reflect >= 1 MiB extra process-wide allocation (tiny={tiny_proc}, big={big_proc}, big_stage={big_stage})"
        );
        assert!(
            big_proc >= big_stage,
            "process-wide alloc bytes ({big_proc}) must be >= stage-only alloc bytes ({big_stage})"
        );
    }
}
