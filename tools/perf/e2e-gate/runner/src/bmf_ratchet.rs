//! Deterministic Multi-Language BMF Ratchet (`e2e-shootout bmf-ratchet`).
//!
//! Executes a fixed synthetic 14-language workload (`python`, `typescript`,
//! `json-vacuum`, `yaml-vacuum`, `rust`, `go`, `elixir`, `haskell`, `bash`,
//! `sql`, `css`, `html`, `markdown`, `toml`) single-threaded through the public
//! `ryo` SDK with `ExclusiveProfiler` and process-wide `CountingAlloc`
//! (`ALLOC_TRACKING = true`), emitting a valid Asymptote Bencher Metric Format
//! (BMF) JSON object containing deterministic, runner-independent public-SDK
//! allocation and structural work metrics:
//! - `alloc_count` (full-pipeline `CountingAlloc` delta: `fs::read` + parse + match + publish)
//! - `alloc_bytes` (full-pipeline `CountingAlloc` delta: `fs::read` + parse + match + publish)
//! - `alloc_bytes_per_source_byte` (`alloc_bytes / source_bytes`)
//! - `allocs_per_kb` (`alloc_count * 1024 / source_bytes`)
//! - `nodes_visited` (total AST nodes visited during execution; catches broken `SkipSubtree` pruning)
//! - `anchor_dispatches` (total anchor dispatches; catches screening regressions)
//! - `dispatches_per_1k_nodes` (`anchor_dispatches * 1000 / nodes_visited`)
//! - `parse_calls` (syntax-tree parse point calls from `ExclusiveProfiler`; catches duplicate parses)
//! - `semantic_calls` (syntax-tree semantic/scope/qualified/cfg/flow/bindings point calls)
//!
//! Instrumented-stage allocation totals (`stage_alloc_count`, `stage_alloc_bytes`) are also
//! recorded on `RatchetMetrics` and cross-checked (`alloc_bytes >= stage_alloc_bytes`).

mod fixtures;
#[cfg(test)]
mod tests;
mod verify;

use self::fixtures::{
    BASH_EXPECTATION, CSS_EXPECTATION, ELIXIR_EXPECTATION, GO_EXPECTATION, HASKELL_EXPECTATION,
    HTML_EXPECTATION, JSON_VACUUM_EXPECTATION, MARKDOWN_EXPECTATION, PYTHON_EXPECTATION,
    RUST_EXPECTATION, SQL_EXPECTATION, TOML_EXPECTATION, TYPESCRIPT_EXPECTATION,
    WorkloadExpectation, YAML_VACUUM_EXPECTATION, synth_bash_fixture, synth_css_fixture,
    synth_elixir_fixture, synth_go_fixture, synth_haskell_fixture, synth_html_fixture,
    synth_json_vacuum_fixture, synth_markdown_fixture, synth_python_fixture, synth_rust_fixture,
    synth_sql_fixture, synth_toml_fixture, synth_typescript_fixture, synth_yaml_vacuum_fixture,
};
use self::verify::{
    SyntaxTreePointKind, WorkloadObserved, canonical_findings_dedup_digest,
    classify_syntax_tree_point, format_error, verify_stage_instrumentation,
    verify_workload_expectation,
};
use crate::all_packs::{canonical_pack_dir, spec_for};
use crate::{
    AllocTrackingGuard, PackLanguage, discover_rule_names, load_starlark_rules, module_paths,
};
use exclusive::ExclusiveProfiler;
use ryo_binding_starlark::rules::{ModulePath, Source};
use ryo_python::settings::{Settings as PythonSettings, TargetVersion};
use ryo_sdk::query::{
    Cache, Client, FileBytes, FilePath, Files, Instrumented, Program as _, Rule, Settings,
    SourceFile, Workers,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

const ALL_PACK_LANGUAGES: [PackLanguage; 18] = [
    PackLanguage::Python,
    PackLanguage::Typescript,
    PackLanguage::JsonVacuum,
    PackLanguage::YamlVacuum,
    PackLanguage::Rust,
    PackLanguage::Go,
    PackLanguage::Elixir,
    PackLanguage::Haskell,
    PackLanguage::Bash,
    PackLanguage::Sql,
    PackLanguage::Css,
    PackLanguage::Html,
    PackLanguage::Markdown,
    PackLanguage::Toml,
    PackLanguage::Tastemaker,
    PackLanguage::Vale,
    PackLanguage::Yaml,
    PackLanguage::Json,
];

/// Single BMF measure matching Asymptote's `MetricSchema` (`deny_unknown_fields`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct BmfMeasure {
    pub(crate) value: f64,
}

/// Outcome of dispatching one `PackLanguage` through the exhaustive BMF ratchet match.
enum RatchetDispatch {
    Measured {
        benchmark: &'static str,
        metrics: RatchetMetrics,
    },
    SecondaryPackOf(PackLanguage),
}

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
    pub(crate) parse_calls: u64,
    pub(crate) semantic_calls: u64,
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
            "dispatches_per_1k_nodes",
            BmfMeasure {
                value: self.dispatches_per_1k_nodes,
            },
        );
        measures.insert(
            "nodes_visited",
            BmfMeasure {
                value: self.nodes_visited as f64,
            },
        );
        measures.insert(
            "parse_calls",
            BmfMeasure {
                value: self.parse_calls as f64,
            },
        );
        measures.insert(
            "semantic_calls",
            BmfMeasure {
                value: self.semantic_calls as f64,
            },
        );
        measures
    }
}

struct WorkloadInput<'a> {
    rules: Vec<Rule>,
    file_name: &'a str,
    warmup_content: &'a [u8],
    content: &'a [u8],
    expect: WorkloadExpectation<'a>,
}

fn load_pack_rules(pack: &Path, fragment_prefix: &str) -> Result<Vec<Rule>, String> {
    let rules = discover_rule_names(pack)?;
    let mod_paths = module_paths(pack, None, Some(fragment_prefix))?;
    let mut libraries = BTreeMap::new();
    let mut err_buf = String::new();
    for (key, rel) in mod_paths {
        let file = pack.join(rel);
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
        libraries.insert(ModulePath(key), Source(body));
    }
    let mut rule_sources: Vec<String> = Vec::with_capacity(rules.len());
    for name in &rules {
        let query_path = pack.join("rules").join(name).join("query.star");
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
        rule_sources.push(query);
    }
    load_starlark_rules(
        rules
            .iter()
            .zip(rule_sources.iter())
            .map(|(name, query)| (name.as_str(), query.as_str())),
        libraries,
    )
}

/// Exhaustively dispatch every `PackLanguage` variant to its BMF ratchet workload or primary pack.
///
/// Adding a new variant to `PackLanguage` fails to compile until it is either given a direct
/// BMF ratchet workload here or explicitly linked to a direct primary pack (zero `_ =>` arms).
fn dispatch_pack_language(language: PackLanguage) -> Result<RatchetDispatch, String> {
    macro_rules! run_direct {
        ($lang:expr, $bench:expr, $file_name:expr, $warmup:expr, $content:expr, $expect:expr, $make_provider:expr) => {{
            let spec = spec_for($lang);
            let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
            let rules = load_pack_rules(&pack, spec.fragment_prefix)?;
            let src = $content;
            let input = WorkloadInput {
                rules,
                file_name: $file_name,
                warmup_content: $warmup,
                content: src.as_bytes(),
                expect: $expect,
            };
            let profiler = ExclusiveProfiler::default();
            let provider = ($make_provider)(profiler.clone());
            let client = ryo_sdk::factory::new(
                Settings {
                    workers: Workers(NonZeroUsize::MIN),
                    cache: Cache::Off,
                },
                Instrumented {
                    languages: &provider,
                    instruments: profiler.clone(),
                },
            );
            let metrics = measure_with_client(&profiler, &client, input)?;
            Ok(RatchetDispatch::Measured {
                benchmark: $bench,
                metrics,
            })
        }};
    }

    match language {
        PackLanguage::Python => run_direct!(
            PackLanguage::Python,
            "e2e-ratchet/python",
            "ratchet.py",
            b"x = 1\n",
            synth_python_fixture(),
            PYTHON_EXPECTATION,
            |kit| ryo_python::factory::new(kit, PythonSettings::new(TargetVersion::Py312))
        ),
        PackLanguage::Typescript => run_direct!(
            PackLanguage::Typescript,
            "e2e-ratchet/typescript",
            "ratchet.ts",
            b"export const x = 1;\n",
            synth_typescript_fixture(),
            TYPESCRIPT_EXPECTATION,
            ryo_typescript::factory::new
        ),
        PackLanguage::JsonVacuum => run_direct!(
            PackLanguage::JsonVacuum,
            "e2e-ratchet/json-vacuum",
            "ratchet.json",
            b"{\"openapi\":\"3.0.3\"}\n",
            synth_json_vacuum_fixture(),
            JSON_VACUUM_EXPECTATION,
            ryo_json::factory::new
        ),
        PackLanguage::YamlVacuum => run_direct!(
            PackLanguage::YamlVacuum,
            "e2e-ratchet/yaml-vacuum",
            "ratchet.yaml",
            b"openapi: '3.0.3'\n",
            synth_yaml_vacuum_fixture(),
            YAML_VACUUM_EXPECTATION,
            ryo_yaml::factory::new
        ),
        PackLanguage::Rust => run_direct!(
            PackLanguage::Rust,
            "e2e-ratchet/rust",
            "ratchet.rs",
            b"pub fn x() {}\n",
            synth_rust_fixture(),
            RUST_EXPECTATION,
            ryo_rust::factory::new
        ),
        PackLanguage::Go => run_direct!(
            PackLanguage::Go,
            "e2e-ratchet/go",
            "ratchet.go",
            b"package p\n",
            synth_go_fixture(),
            GO_EXPECTATION,
            ryo_go::factory::new
        ),
        PackLanguage::Elixir => run_direct!(
            PackLanguage::Elixir,
            "e2e-ratchet/elixir",
            "ratchet.ex",
            b"defmodule Warmup do\nend\n",
            synth_elixir_fixture(),
            ELIXIR_EXPECTATION,
            ryo_elixir::factory::new
        ),
        PackLanguage::Haskell => run_direct!(
            PackLanguage::Haskell,
            "e2e-ratchet/haskell",
            "ratchet.hs",
            b"module Warmup where\nx = 1\n",
            synth_haskell_fixture(),
            HASKELL_EXPECTATION,
            |kit| ryo_haskell::factory::new(kit, ryo_haskell::settings::Settings::latest())
        ),
        PackLanguage::Bash => run_direct!(
            PackLanguage::Bash,
            "e2e-ratchet/bash",
            "ratchet.sh",
            b"#!/usr/bin/env bash\necho ok\n",
            synth_bash_fixture(),
            BASH_EXPECTATION,
            |kit| ryo_bash::factory::new(kit, ryo_bash::settings::Settings::latest())
        ),
        PackLanguage::Sql => run_direct!(
            PackLanguage::Sql,
            "e2e-ratchet/sql",
            "ratchet.sql",
            b"SELECT 1;\n",
            synth_sql_fixture(),
            SQL_EXPECTATION,
            ryo_sql::factory::new
        ),
        PackLanguage::Css => run_direct!(
            PackLanguage::Css,
            "e2e-ratchet/css",
            "ratchet.css",
            b".a { color: #000; }\n",
            synth_css_fixture(),
            CSS_EXPECTATION,
            ryo_css::factory::new
        ),
        PackLanguage::Html => run_direct!(
            PackLanguage::Html,
            "e2e-ratchet/html",
            "ratchet.html",
            b"<!DOCTYPE html><html lang=\"en\"><head><title>W</title></head><body></body></html>\n",
            synth_html_fixture(),
            HTML_EXPECTATION,
            ryo_html::factory::new
        ),
        PackLanguage::Markdown => run_direct!(
            PackLanguage::Markdown,
            "e2e-ratchet/markdown",
            "ratchet.md",
            b"# Warmup\n",
            synth_markdown_fixture(),
            MARKDOWN_EXPECTATION,
            ryo_markdown::factory::new
        ),
        PackLanguage::Toml => run_direct!(
            PackLanguage::Toml,
            "e2e-ratchet/toml",
            "Cargo.toml",
            b"[package]\nname = \"w\"\nversion = \"0.1.0\"\n",
            synth_toml_fixture(),
            TOML_EXPECTATION,
            ryo_toml::factory::new
        ),
        PackLanguage::Tastemaker => Ok(RatchetDispatch::SecondaryPackOf(PackLanguage::Rust)),
        PackLanguage::Vale => Ok(RatchetDispatch::SecondaryPackOf(PackLanguage::Markdown)),
        PackLanguage::Yaml => Ok(RatchetDispatch::SecondaryPackOf(PackLanguage::YamlVacuum)),
        PackLanguage::Json => Ok(RatchetDispatch::SecondaryPackOf(PackLanguage::JsonVacuum)),
    }
}

/// Measure all 14 deterministic synthetic language workloads and return their BMF document.
pub(crate) fn collect_bmf_ratchet()
-> Result<BTreeMap<&'static str, BTreeMap<&'static str, BmfMeasure>>, String> {
    let _alloc_guard = AllocTrackingGuard::enable();
    let mut bmf = BTreeMap::new();
    let mut direct_language_dirs = BTreeSet::new();
    let mut secondary_links = Vec::with_capacity(ALL_PACK_LANGUAGES.len());
    let mut duplicate_lang_dir: Option<&'static str> = None;

    for language in ALL_PACK_LANGUAGES {
        match dispatch_pack_language(language)? {
            RatchetDispatch::Measured { benchmark, metrics } => {
                let lang_dir = spec_for(language).language_dir;
                if !direct_language_dirs.insert(lang_dir) {
                    duplicate_lang_dir = Some(lang_dir);
                    break;
                }
                bmf.insert(benchmark, metrics.to_bmf_measures());
            }
            RatchetDispatch::SecondaryPackOf(primary) => {
                secondary_links.push((language, primary));
            }
        }
    }
    if let Some(lang_dir) = duplicate_lang_dir {
        return Err(format_error(format_args!(
            "duplicate direct BMF ratchet workload for language_dir `{lang_dir}`"
        )));
    }

    let mut mismatched_link: Option<(&'static str, &'static str, &'static str, &'static str)> =
        None;
    let mut uncovered_link: Option<(&'static str, &'static str)> = None;
    for (secondary, primary) in secondary_links {
        let sec_spec = spec_for(secondary);
        let pri_spec = spec_for(primary);
        if sec_spec.language_dir != pri_spec.language_dir {
            mismatched_link = Some((
                sec_spec.mode,
                sec_spec.language_dir,
                pri_spec.mode,
                pri_spec.language_dir,
            ));
            break;
        }
        if !direct_language_dirs.contains(pri_spec.language_dir) {
            uncovered_link = Some((sec_spec.mode, pri_spec.mode));
            break;
        }
    }
    if let Some((sec_mode, sec_dir, pri_mode, pri_dir)) = mismatched_link {
        return Err(format_error(format_args!(
            "secondary pack `{sec_mode}` ({sec_dir}) mapped to mismatched primary `{pri_mode}` ({pri_dir})"
        )));
    }
    if let Some((sec_mode, pri_mode)) = uncovered_link {
        return Err(format_error(format_args!(
            "secondary pack `{sec_mode}` primary `{pri_mode}` has no direct BMF ratchet workload"
        )));
    }

    Ok(bmf)
}

fn measure_with_client<C: Client>(
    profiler: &ExclusiveProfiler,
    client: &C,
    input: WorkloadInput<'_>,
) -> Result<RatchetMetrics, String> {
    let file_name = input.file_name;
    let program = client
        .compile(input.rules)
        .map_err(|err| format_error(format_args!("{file_name}: compile failed: {err}")))?;
    program
        .query(Files::Memory(vec![SourceFile::from((
            FilePath::from(file_name),
            FileBytes(input.warmup_content.to_vec()),
        ))]))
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
    let report = program
        .query_profiled(Files::Memory(vec![SourceFile::from((
            FilePath::from(file_name),
            FileBytes(disk_bytes),
        ))]))
        .map_err(|err| format_error(format_args!("{file_name}: execution failed: {err}")))?;
    if !report.rejected_files.is_empty() {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet rejected {} file(s)",
            report.rejected_files.len()
        )));
    }
    let files_evaluated = report.stats.files_evaluated.0;
    let files_replayed = report.stats.files_replayed.0;
    let rules_compiled = report.stats.rules_compiled.0;
    let nodes_visited = u64::try_from(report.stats.nodes_visited.0)
        .map_err(|_| format_error(format_args!("{file_name}: nodes_visited exceeds u64::MAX")))?;
    let anchor_dispatches = u64::try_from(report.stats.anchor_dispatches.0).map_err(|_| {
        format_error(format_args!(
            "{file_name}: anchor_dispatches exceeds u64::MAX"
        ))
    })?;
    if files_replayed != 0 {
        return Err(format_error(format_args!(
            "{file_name}: BMF ratchet expected cold execution (0 replayed files), got {files_replayed}"
        )));
    }
    let hits_emitted = report.results.len();
    let (dedup_hits, sha256_dedup) = canonical_findings_dedup_digest(file_name, &report.results)?;
    drop(report);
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
    let mut parse_calls = 0_u64;
    let mut semantic_calls = 0_u64;
    let mut unknown_point: Option<&'static str> = None;
    for (&point, totals) in &snapshot.points {
        match classify_syntax_tree_point(point) {
            SyntaxTreePointKind::Parse => {
                parse_calls = parse_calls.saturating_add(totals.calls);
            }
            SyntaxTreePointKind::Semantic => {
                semantic_calls = semantic_calls.saturating_add(totals.calls);
            }
            SyntaxTreePointKind::KnownNonWork | SyntaxTreePointKind::NonSyntaxTree => {}
            SyntaxTreePointKind::Unknown => {
                unknown_point = Some(point);
                break;
            }
        }
    }
    if let Some(point) = unknown_point {
        return Err(format_error(format_args!(
            "{file_name}: unrecognized syntax_tree instrumentation point `{point}`; classify its suffix in bmf_ratchet::verify::classify_syntax_tree_point"
        )));
    }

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
    verify_stage_instrumentation(
        file_name,
        snapshot.stages.len(),
        parse_calls,
        stage_alloc_count_u64,
        stage_alloc_bytes_u64,
        process_alloc_count,
        process_alloc_bytes,
    )?;
    let dispatches_per_1k_nodes = if nodes_visited > 0 {
        (anchor_dispatches as f64) * 1_000.0 / (nodes_visited as f64)
    } else {
        0.0
    };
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
        parse_calls,
        semantic_calls,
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
