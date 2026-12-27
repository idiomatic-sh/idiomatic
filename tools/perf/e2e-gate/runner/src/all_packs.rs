//! Unified multi-language pack descriptors, adapter dispatch, and benchmark case suites
//! covering all 14 language adapters and all 18 canonical linter packs.

use crate::{
    Cli, NativeBatch, PackLanguage, PackRequest, discover_rule_names, load_files_list,
    load_request_json, load_rules_map, structural, walk_matching_files,
};
use instrumentation::Instruments;
use ryo_relations::description::types::LanguageName;
use std::path::{Path, PathBuf};

/// Static metadata for one canonical linter pack.
#[derive(Clone, Copy)]
pub(crate) struct PackSpec {
    pub(crate) mode: &'static str,
    pub(crate) language_dir: &'static str,
    pub(crate) linter_dir: &'static str,
    pub(crate) fragment_prefix: &'static str,
    pub(crate) extensions: &'static [&'static str],
}

pub(crate) fn spec_for(language: PackLanguage) -> PackSpec {
    match language {
        PackLanguage::Typescript => PackSpec {
            mode: "typescript",
            language_dir: "typescript",
            linter_dir: "oxlint",
            fragment_prefix: "typescript/oxlint",
            extensions: &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        },
        PackLanguage::Rust => PackSpec {
            mode: "rust",
            language_dir: "rust",
            linter_dir: "clippy",
            fragment_prefix: "rust/clippy",
            extensions: &["rs"],
        },
        PackLanguage::Tastemaker => PackSpec {
            mode: "tastemaker",
            language_dir: "rust",
            linter_dir: "tastemaker",
            fragment_prefix: "rust/tastemaker",
            extensions: &["rs"],
        },
        PackLanguage::Python => PackSpec {
            mode: "python",
            language_dir: "python",
            linter_dir: "ruff",
            fragment_prefix: "python/ruff",
            extensions: &["py", "pyi"],
        },
        PackLanguage::Go => PackSpec {
            mode: "go",
            language_dir: "go",
            linter_dir: "revive",
            fragment_prefix: "go/revive",
            extensions: &["go"],
        },
        PackLanguage::Css => PackSpec {
            mode: "css",
            language_dir: "css",
            linter_dir: "stylelint",
            fragment_prefix: "css/stylelint",
            extensions: &["css"],
        },
        PackLanguage::Sql => PackSpec {
            mode: "sql",
            language_dir: "sql",
            linter_dir: "sqlfluff",
            fragment_prefix: "sql/sqlfluff",
            extensions: &["sql"],
        },
        PackLanguage::Html => PackSpec {
            mode: "html",
            language_dir: "html",
            linter_dir: "html-validate",
            fragment_prefix: "html/html-validate",
            extensions: &["html", "htm"],
        },
        PackLanguage::Markdown => PackSpec {
            mode: "markdown",
            language_dir: "markdown",
            linter_dir: "markdownlint",
            fragment_prefix: "markdown/markdownlint",
            extensions: &["md", "markdown"],
        },
        PackLanguage::Vale => PackSpec {
            mode: "vale",
            language_dir: "markdown",
            linter_dir: "vale",
            fragment_prefix: "markdown/vale",
            extensions: &["md", "markdown"],
        },
        PackLanguage::Yaml => PackSpec {
            mode: "yaml",
            language_dir: "yaml",
            linter_dir: "yamllint",
            fragment_prefix: "yaml/yamllint",
            extensions: &["yaml", "yml"],
        },
        PackLanguage::YamlVacuum => PackSpec {
            mode: "yaml-vacuum",
            language_dir: "yaml",
            linter_dir: "vacuum",
            fragment_prefix: "yaml/vacuum",
            extensions: &["yaml", "yml"],
        },
        PackLanguage::Json => PackSpec {
            mode: "json",
            language_dir: "json",
            linter_dir: "eslint-json",
            fragment_prefix: "json/eslint-json",
            extensions: &["json", "jsonc"],
        },
        PackLanguage::JsonVacuum => PackSpec {
            mode: "json-vacuum",
            language_dir: "json",
            linter_dir: "vacuum",
            fragment_prefix: "json/vacuum",
            extensions: &["json"],
        },
        PackLanguage::Toml => PackSpec {
            mode: "toml",
            language_dir: "toml",
            linter_dir: "taplo",
            fragment_prefix: "toml/taplo",
            extensions: &["toml"],
        },
        PackLanguage::Bash => PackSpec {
            mode: "bash",
            language_dir: "bash",
            linter_dir: "shellcheck",
            fragment_prefix: "bash/shellcheck",
            extensions: &["sh", "bash"],
        },
        PackLanguage::Haskell => PackSpec {
            mode: "haskell",
            language_dir: "haskell",
            linter_dir: "hlint",
            fragment_prefix: "haskell/hlint",
            extensions: &["hs"],
        },
        PackLanguage::Elixir => PackSpec {
            mode: "elixir",
            language_dir: "elixir",
            linter_dir: "credo",
            fragment_prefix: "elixir/credo",
            extensions: &["ex", "exs"],
        },
    }
}

pub(crate) fn parse_single_pack_mode(mode: &str) -> Option<PackLanguage> {
    match mode {
        "go" => Some(PackLanguage::Go),
        "css" => Some(PackLanguage::Css),
        "sql" => Some(PackLanguage::Sql),
        "html" => Some(PackLanguage::Html),
        "markdown" => Some(PackLanguage::Markdown),
        "vale" => Some(PackLanguage::Vale),
        "yaml" => Some(PackLanguage::Yaml),
        "yaml-vacuum" => Some(PackLanguage::YamlVacuum),
        "json" => Some(PackLanguage::Json),
        "json-vacuum" => Some(PackLanguage::JsonVacuum),
        "toml" => Some(PackLanguage::Toml),
        "bash" => Some(PackLanguage::Bash),
        "haskell" => Some(PackLanguage::Haskell),
        "elixir" => Some(PackLanguage::Elixir),
        _ => None,
    }
}

pub(crate) fn canonical_pack_dir(language_dir: &str, linter_dir: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../projects/ryo/crates/languages/adapters")
        .join(language_dir)
        .join("benchmarks/linters")
        .join(linter_dir)
}

pub(crate) fn resolve_pack_dir(cli: &Cli, language: PackLanguage) -> PathBuf {
    if let Some(ref pack_dir) = cli.pack_dir {
        return pack_dir.clone();
    }
    match language {
        PackLanguage::Python => {
            if let Some(ref p) = cli.python_pack {
                return p.clone();
            }
        }
        PackLanguage::Rust => {
            if let Some(ref p) = cli.rust_pack {
                return p.clone();
            }
        }
        PackLanguage::Typescript => {
            if let Some(ref p) = cli.typescript_pack {
                return p.clone();
            }
        }
        PackLanguage::Tastemaker => {
            if let Some(ref p) = cli.tastemaker_pack {
                return p.clone();
            }
        }
        _ => {}
    }
    let spec = spec_for(language);
    canonical_pack_dir(spec.language_dir, spec.linter_dir)
}

/// Directory containing optional `benchmark.toml` / `fragments/` for module resolution.
/// When `--tastemaker-pack` points to a JSON request file, resolves to its parent directory
/// rather than treating the JSON file itself as a directory.
pub(crate) fn resolve_pack_module_dir(cli: &Cli, language: PackLanguage) -> PathBuf {
    let resolved = resolve_pack_dir(cli, language);
    if matches!(language, PackLanguage::Tastemaker) && resolved.is_file() {
        resolved
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| canonical_pack_dir("rust", "tastemaker"))
    } else {
        resolved
    }
}

pub(crate) fn build_generic_request(
    cli: &Cli,
    language: PackLanguage,
) -> Result<(PackRequest, usize, usize), String> {
    let spec = spec_for(language);
    let pack = resolve_pack_dir(cli, language);
    let req_json = load_request_json(cli.request_json.as_deref())?;

    let mut rule_names = match &req_json {
        Some(r) if !r.selected_rules.is_empty() => r.selected_rules.clone(),
        _ => discover_rule_names(&pack)?,
    };
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let rules = load_rules_map(&pack, &rule_names)?;
    let rules_loaded = rules.len();

    let files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = &req_json
        && !r.files.is_empty()
    {
        r.files.clone()
    } else {
        walk_matching_files(&cli.repo_root, cli.subdir.as_deref(), spec.extensions)?
    };
    let files_count = files.len();

    Ok((
        PackRequest {
            root: cli.repo_root.clone(),
            files,
            rules,
            beside: Vec::new(),
        },
        rules_loaded,
        files_count,
    ))
}

pub(crate) fn run_extended_language<K: Instruments>(
    cli: &Cli,
    language: PackLanguage,
    request: &PackRequest,
    kit: K,
) -> Result<NativeBatch, String> {
    let spec = spec_for(language);
    let pack = resolve_pack_dir(cli, language);
    match language {
        PackLanguage::Go => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_go::factory::new(kit),
                LanguageName::from(String::from("go")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Css => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_css::factory::new(kit),
                LanguageName::from(String::from("css")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Sql => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_sql::factory::new(kit),
                LanguageName::from(String::from("sql")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Html => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_html::factory::new(kit),
                LanguageName::from(String::from("html")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Markdown | PackLanguage::Vale => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_markdown::factory::new(kit),
                LanguageName::from(String::from("markdown")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Yaml | PackLanguage::YamlVacuum => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_yaml::factory::new(kit),
                LanguageName::from(String::from("yaml")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Json | PackLanguage::JsonVacuum => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_json::factory::new(kit),
                LanguageName::from(String::from("json")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Toml => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_toml::factory::new(kit),
                LanguageName::from(String::from("toml")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Bash => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_bash::factory::new(kit, ryo_bash::settings::Settings::latest()),
                LanguageName::from(String::from("bash")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Haskell => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_haskell::factory::new(kit, ryo_haskell::settings::Settings::latest()),
                LanguageName::from(String::from("haskell")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Elixir => structural::run_pack(
            cli,
            request,
            kit.clone(),
            (
                ryo_elixir::factory::new(kit),
                LanguageName::from(String::from("elixir")),
            ),
            &pack,
            spec.fragment_prefix,
        ),
        PackLanguage::Typescript
        | PackLanguage::Rust
        | PackLanguage::Python
        | PackLanguage::Tastemaker => Err(format!(
            "internal error: core language {} routed to run_extended_language",
            spec.mode
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::module_paths;
    use exclusive::ExclusiveProfiler;
    use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
    use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
    use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
    use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
    use ryo_operators::direct_match::schema::DirectProgram;
    use ryo_plan::pattern_plan::interface::PatternPlanServicePort as _;
    use ryo_ryoql::pattern;
    use serde::Deserialize;
    use std::collections::BTreeMap;
    use std::fs;

    #[derive(Clone, Copy)]
    enum ExpectationKind {
        RuleSpan,
        BareSpan,
        RuleLine,
    }

    #[derive(Clone, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
    struct SpanExpected {
        #[serde(default)]
        rule: String,
        file: String,
        start: u32,
        end: u32,
    }

    #[derive(Debug, Deserialize)]
    struct SpanCase {
        name: String,
        files: BTreeMap<String, String>,
        expected: Vec<SpanExpected>,
    }

    #[derive(Debug, Deserialize)]
    struct SpanCasesFile {
        cases: Vec<SpanCase>,
    }

    #[derive(Clone, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
    struct LineExpected {
        rule: String,
        file: String,
        line: usize,
    }

    #[derive(Debug, Deserialize)]
    struct LineCase {
        name: String,
        files: BTreeMap<String, String>,
        expected: Vec<LineExpected>,
    }

    #[derive(Debug, Deserialize)]
    struct LineCasesFile {
        cases: Vec<LineCase>,
    }

    fn line_of_offset(content: &str, offset: u32) -> usize {
        let idx = usize::try_from(offset).unwrap_or(0).min(content.len());
        let mut line = 1_usize;
        for &byte in &content.as_bytes()[..idx] {
            if byte == b'\n' {
                line += 1;
            }
        }
        line
    }

    fn compile_fused_pack<W: SyntaxTreeProviderServicePort + PolicyServicePort>(
        worker: &W,
        language_name: &str,
        pack: &Path,
        fragment_prefix: &str,
        kit: ExclusiveProfiler,
    ) -> (Vec<String>, DirectProgram) {
        let rules = discover_rule_names(pack)
            .unwrap_or_else(|e| panic!("discover rules in {}: {e}", pack.display()));
        assert!(
            !rules.is_empty(),
            "no rules discovered under {}",
            pack.display()
        );
        let mut library = pattern::types::PatternLibrary::empty();
        for (key, rel) in module_paths(pack, None, Some(fragment_prefix))
            .unwrap_or_else(|e| panic!("module_paths {}: {e}", pack.display()))
        {
            let file = pack.join(rel);
            if file.is_file() {
                let body = fs::read_to_string(&file)
                    .unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
                library.0.insert(key.into(), body.into());
            }
        }
        let vocab = structural::vocabulary(worker, LanguageName::from(language_name.to_owned()));
        let planner = ryo_plan::factory::new(
            ryo_ryoql::factory::new(
                ryo_ryoql::query_tokens::factory::new(kit.clone()),
                library,
                kit.clone(),
            ),
            kit.clone(),
        );
        let node_kinds = worker.grammar().node_kinds;
        let capabilities = worker.capabilities();
        let mut plans = Vec::with_capacity(rules.len());
        for name in &rules {
            let query_path = pack.join("rules").join(name).join("query.ryoql");
            let query = fs::read_to_string(&query_path)
                .unwrap_or_else(|e| panic!("read {}: {e}", query_path.display()));
            let plan = planner
                .lower_with_capabilities(query.as_str().into(), &vocab, node_kinds, capabilities)
                .unwrap_or_else(|e| panic!("{fragment_prefix}/{name}: lower error: {e:?}"));
            plans.push(plan);
        }
        let program = structural::direct_compiler(kit)
            .compile_with_capabilities(&vocab.grammar, capabilities, &plans)
            .unwrap_or_else(|e| panic!("{fragment_prefix}: fused compile error: {e:?}"));
        assert_eq!(
            program.profile.rules.0,
            rules.len(),
            "{fragment_prefix}: fused program rule count mismatch"
        );
        (rules, program)
    }

    fn verify_pack_cases<W: SyntaxTreeProviderServicePort + PolicyServicePort>(
        worker: &W,
        language: PackLanguage,
        expectation: ExpectationKind,
        min_rules: usize,
        expected_cases: usize,
    ) -> (Vec<String>, DirectProgram) {
        let spec = spec_for(language);
        let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
        let kit = ExclusiveProfiler::default();
        let (rules, program) = compile_fused_pack(
            worker,
            spec.language_dir,
            &pack,
            spec.fragment_prefix,
            kit.clone(),
        );
        assert!(
            rules.len() >= min_rules,
            "{}: expected >= {min_rules} rules, got {}",
            spec.fragment_prefix,
            rules.len()
        );
        let mut executor = structural::direct_executor(worker, worker, kit);
        let mut total_cases = 0_usize;
        let mut passed_cases = 0_usize;
        let mut failures = Vec::new();

        for (rule_idx, name) in rules.iter().enumerate() {
            let cases_path = pack.join("rules").join(name).join("cases.toml");
            let raw = fs::read_to_string(&cases_path)
                .unwrap_or_else(|e| panic!("read {}: {e}", cases_path.display()));
            match expectation {
                ExpectationKind::RuleSpan | ExpectationKind::BareSpan => {
                    let parsed: SpanCasesFile = toml::from_str(&raw)
                        .unwrap_or_else(|e| panic!("parse {}: {e}", cases_path.display()));
                    for mut case in parsed.cases {
                        total_cases += 1;
                        let mut actual = Vec::new();
                        let mut case_err = None;
                        for (file, content) in &case.files {
                            match executor.execute(
                                &program,
                                file.as_str().into(),
                                content.as_bytes().into(),
                            ) {
                                Ok(hits) => {
                                    for hit in hits {
                                        if hit.rule.0 == rule_idx {
                                            actual.push(SpanExpected {
                                                rule: match expectation {
                                                    ExpectationKind::RuleSpan => name.clone(),
                                                    ExpectationKind::BareSpan => String::new(),
                                                    ExpectationKind::RuleLine => unreachable!(),
                                                },
                                                file: file.clone(),
                                                start: hit.start.0,
                                                end: hit.end.0,
                                            });
                                        }
                                    }
                                }
                                Err(err) => {
                                    case_err = Some(format!("{name}/{}: {err:?}", case.name));
                                    break;
                                }
                            }
                        }
                        if let Some(err) = case_err {
                            failures.push(err);
                            continue;
                        }
                        actual.sort();
                        case.expected.sort();
                        if actual == case.expected {
                            passed_cases += 1;
                        } else {
                            failures.push(format!(
                                "{name}/{}: mismatch\n  expected: {:?}\n  actual:   {actual:?}",
                                case.name, case.expected
                            ));
                        }
                    }
                }
                ExpectationKind::RuleLine => {
                    let parsed: LineCasesFile = toml::from_str(&raw)
                        .unwrap_or_else(|e| panic!("parse {}: {e}", cases_path.display()));
                    for mut case in parsed.cases {
                        total_cases += 1;
                        let mut actual = Vec::new();
                        let mut case_err = None;
                        for (file, content) in &case.files {
                            match executor.execute(
                                &program,
                                file.as_str().into(),
                                content.as_bytes().into(),
                            ) {
                                Ok(hits) => {
                                    for hit in hits {
                                        if hit.rule.0 == rule_idx {
                                            actual.push(LineExpected {
                                                rule: name.clone(),
                                                file: file.clone(),
                                                line: line_of_offset(content, hit.start.0),
                                            });
                                        }
                                    }
                                }
                                Err(err) => {
                                    case_err = Some(format!("{name}/{}: {err:?}", case.name));
                                    break;
                                }
                            }
                        }
                        if let Some(err) = case_err {
                            failures.push(err);
                            continue;
                        }
                        actual.sort();
                        case.expected.sort();
                        if actual == case.expected {
                            passed_cases += 1;
                        } else {
                            failures.push(format!(
                                "{name}/{}: mismatch\n  expected: {:?}\n  actual:   {actual:?}",
                                case.name, case.expected
                            ));
                        }
                    }
                }
            }
        }
        eprintln!(
            "{}: {} rules, {passed_cases}/{total_cases} cases passed",
            spec.fragment_prefix,
            rules.len()
        );
        assert!(
            failures.is_empty(),
            "{}: {} failure(s) ({passed_cases}/{total_cases} passed):\n{}",
            spec.fragment_prefix,
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(
            (passed_cases, total_cases),
            (expected_cases, expected_cases),
            "{}: case count mismatch",
            spec.fragment_prefix
        );
        (rules, program)
    }

    #[test]
    fn tastemaker_pack_cases() {
        let worker = ryo_rust::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Tastemaker,
            ExpectationKind::BareSpan,
            56,
            229,
        );
    }

    #[test]
    fn revive_pack_cases() {
        let worker = ryo_go::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Go,
            ExpectationKind::BareSpan,
            65,
            345,
        );
    }

    #[test]
    fn stylelint_pack_cases() {
        let worker = ryo_css::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Css,
            ExpectationKind::BareSpan,
            78,
            427,
        );
    }

    #[test]
    fn sqlfluff_pack_cases() {
        #[derive(Deserialize)]
        struct BenchmarkManifest {
            defaults: Vec<String>,
            #[serde(rename = "rule-applicability", default)]
            rule_applicability: BTreeMap<String, String>,
        }
        let worker = ryo_sql::factory::new(ExclusiveProfiler::default());
        let (rules, _program) = verify_pack_cases(
            &worker,
            PackLanguage::Sql,
            ExpectationKind::BareSpan,
            64,
            302,
        );
        let pack = canonical_pack_dir("sql", "sqlfluff");
        let manifest: BenchmarkManifest =
            toml::from_str(&fs::read_to_string(pack.join("benchmark.toml")).unwrap()).unwrap();
        let app_names: Vec<String> = manifest.rule_applicability.keys().cloned().collect();
        assert_eq!(
            rules, app_names,
            "sqlfluff rule-applicability keys must match rules/ directories 1:1"
        );
        for name in &rules {
            assert!(
                manifest.defaults.contains(name),
                "sqlfluff rule {name} must appear in defaults"
            );
        }
    }

    #[test]
    fn html_validate_pack_cases() {
        let worker = ryo_html::factory::new(ExclusiveProfiler::default());
        let (_rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::Html,
            ExpectationKind::RuleSpan,
            85,
            184,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let hits = exec
            .execute(
                &program,
                "sample.html".into(),
                b"<html><body><img src=\"a.png\"></body></html>"
                    .as_slice()
                    .into(),
            )
            .expect("fused html-validate execution");
        assert!(!hits.is_empty(), "html-validate must flag incomplete HTML");
    }

    #[test]
    fn markdownlint_pack_cases() {
        let worker = ryo_markdown::factory::new(ExclusiveProfiler::default());
        let (rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::Markdown,
            ExpectationKind::RuleLine,
            47,
            112,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let sample = concat!(
            "# Title.\n\n\n### Skipped Level\n\n",
            "Visit https://example.com and ![](img.png) and [click here]().\n\n",
            "```\n$ echo hi\n```\n",
        );
        let hits = exec
            .execute(&program, "sample.md".into(), sample.as_bytes().into())
            .expect("fused markdownlint execution");
        assert!(
            hits.len() >= 8,
            "expected >=8 multi-rule findings across {} fused rules, got {}",
            rules.len(),
            hits.len()
        );
    }

    #[test]
    fn vale_pack_cases() {
        let worker = ryo_markdown::factory::new(ExclusiveProfiler::default());
        let (rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::Vale,
            ExpectationKind::RuleLine,
            46,
            139,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let sample = concat!(
            "# Heading ending with period.\n\n",
            "We will not meet at 9am, e.g. tomorrow...\n\n",
            "![image of a diagram](diagram.png)\n\n",
            "See [click here](https://example.com) for 10MB logs.\n\n",
            "```\nWe will not meet at 9am, e.g. tomorrow...\n```\n",
        );
        let hits = exec
            .execute(&program, "sample.md".into(), sample.as_bytes().into())
            .expect("fused vale execution");
        assert!(
            hits.len() >= 8,
            "expected >=8 multi-rule findings across {} fused Vale rules, got {}",
            rules.len(),
            hits.len()
        );
        for hit in &hits {
            let line = line_of_offset(sample, hit.start.0);
            assert!(
                line < 9,
                "prose rules must not report hits inside fenced code block (got line {line})"
            );
        }
    }

    #[test]
    fn yamllint_pack_cases() {
        let worker = ryo_yaml::factory::new(ExclusiveProfiler::default());
        let (_rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::Yaml,
            ExpectationKind::RuleSpan,
            21,
            50,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let hits = exec
            .execute(
                &program,
                "sample.yaml".into(),
                b"a: 1\na: 2\n".as_slice().into(),
            )
            .expect("fused yamllint execution");
        assert!(!hits.is_empty(), "yamllint must detect duplicate keys");
    }

    #[test]
    fn yaml_vacuum_pack_cases() {
        let worker = ryo_yaml::factory::new(ExclusiveProfiler::default());
        let (_rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::YamlVacuum,
            ExpectationKind::RuleSpan,
            55,
            160,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let sample = b"openapi: '3.0.3'\ninfo:\n  title: Demo\n  version: '1.0'\npaths: {}\n";
        let hits = exec
            .execute(&program, "openapi.yaml".into(), sample.as_slice().into())
            .expect("fused yaml-vacuum execution");
        assert!(!hits.is_empty(), "yaml-vacuum must flag incomplete OpenAPI");
    }

    #[test]
    fn eslint_json_pack_cases() {
        let worker = ryo_json::factory::new(ExclusiveProfiler::default());
        let (_rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::Json,
            ExpectationKind::RuleSpan,
            5,
            20,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let hits = exec
            .execute(
                &program,
                "sample.json".into(),
                br#"{"a": 1, "a": 2}"#.as_slice().into(),
            )
            .expect("fused eslint-json execution");
        assert!(!hits.is_empty(), "eslint-json must detect duplicate keys");
    }

    #[test]
    fn json_vacuum_pack_cases() {
        let worker = ryo_json::factory::new(ExclusiveProfiler::default());
        let (_rules, program) = verify_pack_cases(
            &worker,
            PackLanguage::JsonVacuum,
            ExpectationKind::RuleSpan,
            43,
            127,
        );
        let mut exec = structural::direct_executor(&worker, &worker, ExclusiveProfiler::default());
        let sample =
            br#"{"openapi": "3.0.3", "info": {"title": "Demo", "version": "1.0"}, "paths": {}}"#;
        let hits = exec
            .execute(&program, "openapi.json".into(), sample.as_slice().into())
            .expect("fused json-vacuum execution");
        assert!(!hits.is_empty(), "json-vacuum must flag incomplete OpenAPI");
    }

    #[test]
    fn taplo_pack_cases() {
        let worker = ryo_toml::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Toml,
            ExpectationKind::RuleSpan,
            45,
            109,
        );
    }

    #[test]
    fn shellcheck_pack_cases() {
        let worker = ryo_bash::factory::new(
            ExclusiveProfiler::default(),
            ryo_bash::settings::Settings::latest(),
        );
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Bash,
            ExpectationKind::RuleSpan,
            114,
            412,
        );
    }

    #[test]
    fn hlint_pack_cases() {
        let worker = ryo_haskell::factory::new(
            ExclusiveProfiler::default(),
            ryo_haskell::settings::Settings::latest(),
        );
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Haskell,
            ExpectationKind::RuleSpan,
            122,
            490,
        );
    }

    #[test]
    fn credo_pack_cases() {
        let worker = ryo_elixir::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack_cases(
            &worker,
            PackLanguage::Elixir,
            ExpectationKind::RuleLine,
            90,
            274,
        );
    }
}
