//! Deterministic Multi-Language BMF Ratchet (`e2e-shootout bmf-ratchet`).
//!
//! Executes a fixed synthetic multi-language workload (`python`, `typescript`,
//! `json-vacuum`, `yaml-vacuum`) single-threaded with `ExecutionProfile` and
//! `ExclusiveProfiler` (`ALLOC_TRACKING = true`), emitting a valid Asymptote
//! Bencher Metric Format (BMF) JSON object containing deterministic,
//! runner-independent metrics:
//! - `nodes_visited`
//! - `anchor_dispatches`
//! - `dispatches_per_1k_nodes`
//! - `alloc_count`
//! - `alloc_bytes`

use crate::all_packs::{canonical_pack_dir, spec_for};
use crate::{AllocTrackingGuard, PackLanguage, discover_rule_names, module_paths, structural};
use exclusive::ExclusiveProfiler;
use instrumentation::Off as InstrumentsOff;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
use ryo_operators::direct_match::schema::{DirectProgram, ExecutionProfile, FileContext};
use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
use ryo_python::settings::{PythonTargetVersion, Settings as PythonSettings};
use ryo_relations::description::types::LanguageName;
use ryo_ryoql::pattern;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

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
    min_hits: usize,
    min_nodes_visited: u64,
    min_anchor_dispatches: u64,
}

const PYTHON_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 418,
    min_hits: 80, // 40 F401 + 40 RUF100 on the 40 unused imports with unused noqa
    min_nodes_visited: 8_000,
    min_anchor_dispatches: 150,
};

const TYPESCRIPT_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 96,
    min_hits: 15, // 15 unreachable returns (`i % 8 == 1` across 0..120)
    min_nodes_visited: 2_800,
    min_anchor_dispatches: 500,
};

const JSON_VACUUM_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 51,
    min_hits: 300, // 300 unused/component schema findings across 300 schemas
    min_nodes_visited: 2_400,
    min_anchor_dispatches: 400,
};

const YAML_VACUUM_EXPECTATION: WorkloadExpectation = WorkloadExpectation {
    expected_files: 1,
    expected_rules: 64,
    min_hits: 200, // 200 unused/component schema findings across 200 schemas
    min_nodes_visited: 7_500,
    min_anchor_dispatches: 300,
};

/// Deterministic execution and allocation metrics for one synthetic workload.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RatchetMetrics {
    pub(crate) files_evaluated: usize,
    pub(crate) rules_compiled: usize,
    pub(crate) hits_emitted: usize,
    pub(crate) nodes_visited: u64,
    pub(crate) anchor_dispatches: u64,
    pub(crate) dispatches_per_1k_nodes: f64,
    pub(crate) alloc_count: u64,
    pub(crate) alloc_bytes: u64,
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
            "alloc_count",
            BmfMeasure {
                value: self.alloc_count as f64,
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
        measures
    }
}

fn synth_python_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    for i in 0..40_usize {
        let _ = writeln!(&mut out, "import os as unused_os_{i}  # noqa: E501");
    }
    out.push_str("\nDATA = {\n");
    for i in 0..250_usize {
        let _ = writeln!(&mut out, "    ({i}, {}): ({}, {}),", i + 1, i + 1, i + 2);
    }
    out.push_str("}\n\ndef process(obj, flag):\n    total = 0\n");
    for i in 0..250_usize {
        let _ = writeln!(
            &mut out,
            "    total += obj.alpha_{}.beta_{}({i}, flag)",
            i % 16,
            i % 8
        );
    }
    out.push_str("    return total\n");
    out
}

fn synth_typescript_fixture() -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str("export const TABLE = {\n");
    for i in 0..300_usize {
        let _ = writeln!(&mut out, "  key_{i}: {i},");
    }
    out.push_str("};\n");
    for i in 0..120_usize {
        if i % 8 == 0 {
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(x: number) {{ if (x === {i}) {{ return {i}; }} }}"
            );
        } else if i % 8 == 1 {
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(x: number): number {{ return x + {i}; return {i}; }}"
            );
        } else {
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(x: number): number {{ if (x === {i}) {{ return {i}; }} return x + 1; }}"
            );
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
        let _ = write!(
            &mut out,
            "    \"Schema_{i}\": {{\"type\": \"object\", \"description\": \"schema {i}\"}}"
        );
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
        let _ = writeln!(
            &mut out,
            "    Schema_{i}:\n      type: object\n      description: schema {i}"
        );
    }
    out
}

fn compile_pack_program<W: SyntaxTreeProviderServicePort + PolicyServicePort>(
    worker: &W,
    language_name: &str,
    pack: &Path,
    fragment_prefix: &str,
) -> Result<DirectProgram, String> {
    let rules = discover_rule_names(pack)?;
    let mut library = pattern::types::PatternLibrary::empty();
    for (key, rel) in module_paths(pack, None, Some(fragment_prefix))? {
        let file = pack.join(rel);
        if file.is_file() {
            let body = fs::read_to_string(&file)
                .map_err(|err| format!("read {}: {err}", file.display()))?;
            library.0.insert(key.into(), body.into());
        }
    }
    let vocab = structural::vocabulary(worker, LanguageName::from(language_name.to_owned()));
    let planner = ryo_plan::factory::new(
        ryo_ryoql::factory::new(
            ryo_ryoql::query_tokens::factory::new(InstrumentsOff),
            library,
            InstrumentsOff,
        ),
        InstrumentsOff,
    );
    let node_kinds = worker.grammar().node_kinds;
    let capabilities = worker.capabilities();
    let mut plans = Vec::with_capacity(rules.len());
    for name in &rules {
        let query_path = pack.join("rules").join(name).join("query.ryoql");
        let query = fs::read_to_string(&query_path)
            .map_err(|err| format!("read {}: {err}", query_path.display()))?;
        let plan = planner
            .lower_with_capabilities(query.as_str().into(), &vocab, node_kinds, capabilities)
            .map_err(|err| format!("{fragment_prefix}/{name}: lower error: {err:?}"))?;
        plans.push(plan);
    }
    structural::direct_compiler(InstrumentsOff)
        .compile_with_capabilities(&vocab.grammar, capabilities, &plans)
        .map_err(|err| format!("{fragment_prefix}: compile error: {err:?}"))
}

/// Measure all four deterministic synthetic workloads and return their BMF document.
pub(crate) fn collect_bmf_ratchet()
-> Result<BTreeMap<String, BTreeMap<&'static str, BmfMeasure>>, String> {
    let _alloc_guard = AllocTrackingGuard::enable();
    let mut bmf = BTreeMap::new();

    // 1. Python (Ruff)
    {
        let spec = spec_for(PackLanguage::Python);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let compile_worker = ryo_python::factory::new(
            InstrumentsOff,
            PythonSettings::new(PythonTargetVersion::Py312),
        );
        let program = compile_pack_program(
            &compile_worker,
            spec.language_dir,
            &pack,
            spec.fragment_prefix,
        )?;
        let py_src = synth_python_fixture();
        let metrics = measure_with_worker_factory(
            |kit| ryo_python::factory::new(kit, PythonSettings::new(PythonTargetVersion::Py312)),
            &program,
            "ratchet.py",
            b"x = 1\n",
            py_src.as_bytes(),
            PYTHON_EXPECTATION,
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
        let compile_worker = ryo_typescript::factory::new(InstrumentsOff);
        let program = compile_pack_program(
            &compile_worker,
            spec.language_dir,
            &pack,
            spec.fragment_prefix,
        )?;
        let ts_src = synth_typescript_fixture();
        let metrics = measure_with_worker_factory(
            ryo_typescript::factory::new,
            &program,
            "ratchet.ts",
            b"export const x = 1;\n",
            ts_src.as_bytes(),
            TYPESCRIPT_EXPECTATION,
        )?;
        bmf.insert(
            String::from("e2e-ratchet/typescript"),
            metrics.to_bmf_measures(),
        );
    }

    // 3. JSON (Vacuum)
    {
        let spec = spec_for(PackLanguage::JsonVacuum);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let compile_worker = ryo_json::factory::new(InstrumentsOff);
        let program = compile_pack_program(
            &compile_worker,
            spec.language_dir,
            &pack,
            spec.fragment_prefix,
        )?;
        let json_src = synth_json_vacuum_fixture();
        let metrics = measure_with_worker_factory(
            ryo_json::factory::new,
            &program,
            "ratchet.json",
            b"{\"openapi\":\"3.0.3\"}\n",
            json_src.as_bytes(),
            JSON_VACUUM_EXPECTATION,
        )?;
        bmf.insert(
            String::from("e2e-ratchet/json-vacuum"),
            metrics.to_bmf_measures(),
        );
    }

    // 4. YAML (Vacuum)
    {
        let spec = spec_for(PackLanguage::YamlVacuum);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let compile_worker = ryo_yaml::factory::new(InstrumentsOff);
        let program = compile_pack_program(
            &compile_worker,
            spec.language_dir,
            &pack,
            spec.fragment_prefix,
        )?;
        let yaml_src = synth_yaml_vacuum_fixture();
        let metrics = measure_with_worker_factory(
            ryo_yaml::factory::new,
            &program,
            "ratchet.yaml",
            b"openapi: '3.0.3'\n",
            yaml_src.as_bytes(),
            YAML_VACUUM_EXPECTATION,
        )?;
        bmf.insert(
            String::from("e2e-ratchet/yaml-vacuum"),
            metrics.to_bmf_measures(),
        );
    }

    Ok(bmf)
}

fn verify_workload_expectation(
    file_name: &str,
    files_evaluated: usize,
    rules_compiled: usize,
    hits_emitted: usize,
    nodes_visited: u64,
    anchor_dispatches: u64,
    expect: WorkloadExpectation,
) -> Result<(), String> {
    if files_evaluated != expect.expected_files {
        return Err(format!(
            "{file_name}: BMF ratchet evaluated {files_evaluated} files (expected exact {})",
            expect.expected_files
        ));
    }
    if rules_compiled != expect.expected_rules {
        return Err(format!(
            "{file_name}: BMF ratchet compiled {rules_compiled} rules (expected exact {})",
            expect.expected_rules
        ));
    }
    if hits_emitted < expect.min_hits {
        return Err(format!(
            "{file_name}: BMF ratchet produced {hits_emitted} hits (expected >= {})",
            expect.min_hits
        ));
    }
    if nodes_visited < expect.min_nodes_visited {
        return Err(format!(
            "{file_name}: BMF ratchet visited {nodes_visited} AST nodes (expected >= {})",
            expect.min_nodes_visited
        ));
    }
    if anchor_dispatches < expect.min_anchor_dispatches {
        return Err(format!(
            "{file_name}: BMF ratchet recorded {anchor_dispatches} anchor dispatches (expected >= {})",
            expect.min_anchor_dispatches
        ));
    }
    Ok(())
}

fn measure_with_worker_factory<W, F>(
    make_worker: F,
    program: &DirectProgram,
    file_name: &str,
    warmup_content: &[u8],
    content: &[u8],
    expect: WorkloadExpectation,
) -> Result<RatchetMetrics, String>
where
    W: SyntaxTreeProviderServicePort + PolicyServicePort,
    F: Fn(ExclusiveProfiler) -> W,
{
    let profiler = ExclusiveProfiler::default();
    let warmup_worker = make_worker(profiler.clone());
    {
        let mut warmup_exec =
            structural::direct_executor(&warmup_worker, &warmup_worker, profiler.clone());
        let mut warmup_prof = ExecutionProfile::from(program);
        let warmup_ctx = FileContext {
            path: file_name.into(),
            executable: ryo_language::Flag::Lowered,
            module: "".into(),
            readable: ryo_language::Flag::Raised,
        };
        warmup_exec
            .execute_profiled(program, warmup_ctx, warmup_content.into(), &mut warmup_prof)
            .map_err(|err| format!("{file_name}: warmup failed: {err:?}"))?;
    }
    profiler
        .reset()
        .map_err(|err| format!("profiler reset failed: {err}"))?;

    let worker = make_worker(profiler.clone());
    let mut executor = structural::direct_executor(&worker, &worker, profiler.clone());
    let mut exec_profile = ExecutionProfile::from(program);
    let file_ctx = FileContext {
        path: file_name.into(),
        executable: ryo_language::Flag::Lowered,
        module: "".into(),
        readable: ryo_language::Flag::Raised,
    };
    let hits = executor
        .execute_profiled(program, file_ctx, content.into(), &mut exec_profile)
        .map_err(|err| format!("{file_name}: execution failed: {err:?}"))?;

    let snapshot = profiler
        .snapshot()
        .map_err(|err| format!("profiler snapshot failed: {err}"))?;
    let mut alloc_count = 0_u128;
    let mut alloc_bytes = 0_u128;
    for totals in snapshot.stages.values() {
        alloc_count = alloc_count.saturating_add(totals.self_alloc_count);
        alloc_bytes = alloc_bytes.saturating_add(totals.self_alloc_bytes);
    }

    let files_evaluated = exec_profile.files_seen.0;
    let rules_compiled = program.profile.rules.0;
    let hits_emitted = hits.len();
    let nodes_visited = u64::try_from(exec_profile.nodes_visited.0).unwrap_or(u64::MAX);
    let anchor_dispatches = u64::try_from(exec_profile.anchor_dispatches.0).unwrap_or(u64::MAX);
    verify_workload_expectation(
        file_name,
        files_evaluated,
        rules_compiled,
        hits_emitted,
        nodes_visited,
        anchor_dispatches,
        expect,
    )?;
    let dispatches_per_1k_nodes = ((anchor_dispatches as f64) * 1_000.0) / (nodes_visited as f64);

    Ok(RatchetMetrics {
        files_evaluated,
        rules_compiled,
        hits_emitted,
        nodes_visited,
        anchor_dispatches,
        dispatches_per_1k_nodes,
        alloc_count: u64::try_from(alloc_count).unwrap_or(u64::MAX),
        alloc_bytes: u64::try_from(alloc_bytes).unwrap_or(u64::MAX),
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
            other => return Err(format!("unknown bmf-ratchet argument: {other}")),
        }
    }
    let bmf = collect_bmf_ratchet()?;
    let json = serde_json::to_string_pretty(&bmf)
        .map_err(|err| format!("failed to serialize BMF JSON: {err}"))?;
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
                "alloc_count",
                "alloc_bytes",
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
    fn workload_expectation_rejects_partial_hits_wrong_files_or_missing_rules() {
        assert!(
            verify_workload_expectation("ratchet.py", 1, 418, 80, 8_856, 221, PYTHON_EXPECTATION,)
                .is_ok()
        );

        // Preserving just 1 hit from a much larger workload must fail closed!
        let err_hits =
            verify_workload_expectation("ratchet.py", 1, 418, 1, 8_856, 221, PYTHON_EXPECTATION)
                .expect_err("single hit must fail");
        assert!(err_hits.contains("hits"), "{err_hits}");

        let err_files =
            verify_workload_expectation("ratchet.py", 0, 418, 80, 8_856, 221, PYTHON_EXPECTATION)
                .expect_err("wrong file count must fail");
        assert!(err_files.contains("files"), "{err_files}");

        let err_rules =
            verify_workload_expectation("ratchet.py", 1, 417, 80, 8_856, 221, PYTHON_EXPECTATION)
                .expect_err("missing rule must fail");
        assert!(err_rules.contains("rules"), "{err_rules}");

        let err_nodes =
            verify_workload_expectation("ratchet.py", 1, 418, 80, 10, 221, PYTHON_EXPECTATION)
                .expect_err("truncated node count must fail");
        assert!(err_nodes.contains("AST nodes"), "{err_nodes}");

        let err_disp =
            verify_workload_expectation("ratchet.py", 1, 418, 80, 8_856, 1, PYTHON_EXPECTATION)
                .expect_err("truncated dispatches must fail");
        assert!(err_disp.contains("anchor dispatches"), "{err_disp}");
    }
}
