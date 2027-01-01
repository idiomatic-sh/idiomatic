//! Unified multi-language pack descriptors, adapter dispatch, and benchmark case suites
//! covering all 14 language adapters and all 18 canonical linter packs.

use crate::{
    Cli, NativeBatch, PackLanguage, PackRequest, discover_rule_names, load_files_list,
    load_request_json, load_rules_map, walk_matching_files,
};
use instrumentation::Instruments;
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
        .join("../../../../projects/ryo/crates/languages/providers/adapters")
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
    let mut req_json = load_request_json(cli.request_json.as_deref())?;

    let mut rule_names = match req_json.as_mut() {
        Some(r) if !r.selected_rules.is_empty() => std::mem::take(&mut r.selected_rules),
        _ => discover_rule_names(&pack)?,
    };
    if !cli.exclude_rules.is_empty() {
        rule_names.retain(|r| !cli.exclude_rules.contains(r));
    }

    let rules = load_rules_map(&pack, &rule_names)?;
    let rules_loaded = rules.len();

    let files = if let Some(list_path) = &cli.files_list {
        load_files_list(&cli.repo_root, list_path)?
    } else if let Some(r) = req_json.as_mut()
        && !r.files.is_empty()
    {
        std::mem::take(&mut r.files)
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
            tastemaker_meta: None,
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
        PackLanguage::Go => crate::run_structural_pack!(
            cli,
            request,
            ryo_go::factory::new(kit.clone()),
            "go",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Css => crate::run_structural_pack!(
            cli,
            request,
            ryo_css::factory::new(kit.clone()),
            "css",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Sql => crate::run_structural_pack!(
            cli,
            request,
            ryo_sql::factory::new(kit.clone()),
            "sql",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Html => crate::run_structural_pack!(
            cli,
            request,
            ryo_html::factory::new(kit.clone()),
            "html",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Markdown | PackLanguage::Vale => crate::run_structural_pack!(
            cli,
            request,
            ryo_markdown::factory::new(kit.clone()),
            "markdown",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Yaml | PackLanguage::YamlVacuum => crate::run_structural_pack!(
            cli,
            request,
            ryo_yaml::factory::new(kit.clone()),
            "yaml",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Json | PackLanguage::JsonVacuum => crate::run_structural_pack!(
            cli,
            request,
            ryo_json::factory::new(kit.clone()),
            "json",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Toml => crate::run_structural_pack!(
            cli,
            request,
            ryo_toml::factory::new(kit.clone()),
            "toml",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Bash => crate::run_structural_pack!(
            cli,
            request,
            ryo_bash::factory::new(kit.clone(), ryo_bash::settings::Settings::latest()),
            "bash",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Haskell => crate::run_structural_pack!(
            cli,
            request,
            ryo_haskell::factory::new(kit.clone(), ryo_haskell::settings::Settings::latest()),
            "haskell",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Elixir => crate::run_structural_pack!(
            cli,
            request,
            ryo_elixir::factory::new(kit.clone()),
            "elixir",
            &pack,
            spec.fragment_prefix,
            kit
        ),
        PackLanguage::Typescript
        | PackLanguage::Rust
        | PackLanguage::Python
        | PackLanguage::Tastemaker => {
            let mut msg = String::with_capacity(64 + spec.mode.len());
            msg.push_str("internal error: core language ");
            msg.push_str(spec.mode);
            msg.push_str(" routed to run_extended_language");
            Err(msg)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load_starlark_libraries, load_starlark_rules};
    use exclusive::ExclusiveProfiler;
    use ryo_sdk::query::{
        ByteSpan, Cache, Client as _, FileBytes, FilePath, Files, Program, QueryResult, Rule,
        Settings, SourceFile, Span, Workers,
    };
    use serde::Deserialize;
    use std::collections::BTreeMap;
    use std::fs;
    use std::num::NonZeroUsize;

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

    fn load_pack_inputs(pack: &Path, fragment_prefix: &str) -> (Vec<String>, Vec<Rule>) {
        let rules = discover_rule_names(pack)
            .unwrap_or_else(|e| panic!("discover rules in {}: {e}", pack.display()));
        assert!(
            !rules.is_empty(),
            "no rules discovered under {}",
            pack.display()
        );
        let libraries = load_starlark_libraries(pack, None, Some(fragment_prefix))
            .unwrap_or_else(|e| panic!("load_starlark_libraries {}: {e}", pack.display()));
        let mut rule_texts: Vec<(String, String)> = Vec::with_capacity(rules.len());
        for name in &rules {
            let query_path = pack.join("rules").join(name).join("query.star");
            let query = fs::read_to_string(&query_path)
                .unwrap_or_else(|e| panic!("read {}: {e}", query_path.display()));
            rule_texts.push((name.clone(), query));
        }
        let loaded_rules = load_starlark_rules(
            rule_texts
                .iter()
                .map(|(name, query)| (name.as_str(), query.as_str())),
            libraries,
        )
        .unwrap_or_else(|e| panic!("{fragment_prefix}: starlark load error: {e}"));
        (rules, loaded_rules)
    }

    fn verify_pack_with_program<P: Program>(
        program: &P,
        pack: &Path,
        fragment_prefix: &str,
        rules: &[String],
        expectation: ExpectationKind,
        (min_rules, expected_cases): (usize, usize),
    ) {
        assert!(
            rules.len() >= min_rules,
            "{fragment_prefix}: expected >= {min_rules} rules, got {}",
            rules.len()
        );
        let mut total_cases = 0_usize;
        let mut passed_cases = 0_usize;
        let mut failures = Vec::new();

        for name in rules {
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
                            match program.query(Files::Memory(vec![SourceFile::from((
                                FilePath::from(file.as_str()),
                                FileBytes(content.as_bytes().to_vec()),
                            ))])) {
                                Ok(report) => {
                                    if !report.rejected_files.is_empty() {
                                        case_err = Some(format!("{name}/{}: Rejected", case.name));
                                        break;
                                    }
                                    for hit in report.results {
                                        if hit.rule.0.as_ref() == name.as_str() {
                                            let (start, end) = match hit.span {
                                                Span::Range(ByteSpan { start, end }) => {
                                                    (start.0, end.0)
                                                }
                                                Span::File => (0, 0),
                                            };
                                            actual.push(SpanExpected {
                                                rule: match expectation {
                                                    ExpectationKind::RuleSpan => name.clone(),
                                                    ExpectationKind::BareSpan => String::new(),
                                                    ExpectationKind::RuleLine => unreachable!(),
                                                },
                                                file: file.clone(),
                                                start,
                                                end,
                                            });
                                        }
                                    }
                                }
                                Err(err) => {
                                    case_err = Some(format!("{name}/{}: {err}", case.name));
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
                            match program.query(Files::Memory(vec![SourceFile::from((
                                FilePath::from(file.as_str()),
                                FileBytes(content.as_bytes().to_vec()),
                            ))])) {
                                Ok(report) => {
                                    if !report.rejected_files.is_empty() {
                                        case_err = Some(format!("{name}/{}: Rejected", case.name));
                                        break;
                                    }
                                    for hit in report.results {
                                        if hit.rule.0.as_ref() == name.as_str() {
                                            let start = match hit.span {
                                                Span::Range(ByteSpan { start, .. }) => start.0,
                                                Span::File => 0,
                                            };
                                            actual.push(LineExpected {
                                                rule: name.clone(),
                                                file: file.clone(),
                                                line: line_of_offset(content, start),
                                            });
                                        }
                                    }
                                }
                                Err(err) => {
                                    case_err = Some(format!("{name}/{}: {err}", case.name));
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
            "{fragment_prefix}: {} rules, {passed_cases}/{total_cases} cases passed",
            rules.len()
        );
        assert!(
            failures.is_empty(),
            "{fragment_prefix}: {} failure(s) ({passed_cases}/{total_cases} passed):\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(
            (passed_cases, total_cases),
            (expected_cases, expected_cases),
            "{fragment_prefix}: case count mismatch"
        );
    }

    fn run_smoke_with_program<P: Program>(
        program: &P,
        file: &str,
        bytes: &[u8],
    ) -> Vec<QueryResult> {
        let report = program
            .query(Files::Memory(vec![SourceFile::from((
                FilePath::from(file),
                FileBytes(bytes.to_vec()),
            ))]))
            .expect("fused smoke execution");
        assert!(report.rejected_files.is_empty());
        report.results
    }

    macro_rules! verify_pack {
        ($worker:expr, $lang:expr, $exp:expr, $min_rules:expr, $expected_cases:expr) => {{
            let spec = spec_for($lang);
            let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
            let (rules, loaded_rules) = load_pack_inputs(&pack, spec.fragment_prefix);
            let client = ryo_sdk::factory::new(
                Settings {
                    workers: Workers(NonZeroUsize::MIN),
                    cache: Cache::Off,
                },
                &$worker,
            );
            let program = client
                .compile(loaded_rules)
                .unwrap_or_else(|e| panic!("{}: fused compile error: {e}", spec.fragment_prefix));
            verify_pack_with_program(
                &program,
                &pack,
                spec.fragment_prefix,
                &rules,
                $exp,
                ($min_rules, $expected_cases),
            );
            rules
        }};
        ($worker:expr, $lang:expr, $exp:expr, $min_rules:expr, $expected_cases:expr, |$rules_ident:ident, $prog_ident:ident| $smoke:block) => {{
            let spec = spec_for($lang);
            let pack = canonical_pack_dir(spec.language_dir, spec.linter_dir);
            let ($rules_ident, loaded_rules) = load_pack_inputs(&pack, spec.fragment_prefix);
            let client = ryo_sdk::factory::new(
                Settings {
                    workers: Workers(NonZeroUsize::MIN),
                    cache: Cache::Off,
                },
                &$worker,
            );
            let $prog_ident = client
                .compile(loaded_rules)
                .unwrap_or_else(|e| panic!("{}: fused compile error: {e}", spec.fragment_prefix));
            verify_pack_with_program(
                &$prog_ident,
                &pack,
                spec.fragment_prefix,
                &$rules_ident,
                $exp,
                ($min_rules, $expected_cases),
            );
            $smoke
            $rules_ident
        }};
    }

    #[test]
    fn tastemaker_pack_cases() {
        let worker = ryo_rust::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Tastemaker,
            ExpectationKind::BareSpan,
            56,
            229
        );
    }

    #[test]
    fn revive_pack_cases() {
        let worker = ryo_go::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(worker, PackLanguage::Go, ExpectationKind::BareSpan, 65, 345);
    }

    #[test]
    fn stylelint_pack_cases() {
        let worker = ryo_css::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Css,
            ExpectationKind::BareSpan,
            78,
            427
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
        let rules = verify_pack!(
            worker,
            PackLanguage::Sql,
            ExpectationKind::BareSpan,
            64,
            302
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
        let _ = verify_pack!(
            worker,
            PackLanguage::Html,
            ExpectationKind::RuleSpan,
            85,
            184,
            |_rules, program| {
                let hits = run_smoke_with_program(
                    &program,
                    "sample.html",
                    b"<html><body><img src=\"a.png\"></body></html>",
                );
                assert!(!hits.is_empty(), "html-validate must flag incomplete HTML");
            }
        );
    }

    #[test]
    fn markdownlint_pack_cases() {
        let worker = ryo_markdown::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Markdown,
            ExpectationKind::RuleLine,
            47,
            112,
            |rules, program| {
                let sample = concat!(
                    "# Title.\n\n\n### Skipped Level\n\n",
                    "Visit https://example.com and ![](img.png) and [click here]().\n\n",
                    "```\n$ echo hi\n```\n",
                );
                let hits = run_smoke_with_program(&program, "sample.md", sample.as_bytes());
                assert!(
                    hits.len() >= 8,
                    "expected >=8 multi-rule findings across {} fused rules, got {}",
                    rules.len(),
                    hits.len()
                );
            }
        );
    }

    #[test]
    fn vale_pack_cases() {
        let worker = ryo_markdown::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Vale,
            ExpectationKind::RuleLine,
            46,
            139,
            |rules, program| {
                let sample = concat!(
                    "# Heading ending with period.\n\n",
                    "We will not meet at 9am, e.g. tomorrow...\n\n",
                    "![image of a diagram](diagram.png)\n\n",
                    "See [click here](https://example.com) for 10MB logs.\n\n",
                    "```\nWe will not meet at 9am, e.g. tomorrow...\n```\n",
                );
                let hits = run_smoke_with_program(&program, "sample.md", sample.as_bytes());
                assert!(
                    hits.len() >= 8,
                    "expected >=8 multi-rule findings across {} fused Vale rules, got {}",
                    rules.len(),
                    hits.len()
                );
                for hit in &hits {
                    let start = match hit.span {
                        Span::Range(ByteSpan { start, .. }) => start.0,
                        Span::File => 0,
                    };
                    let line = line_of_offset(sample, start);
                    assert!(
                        line < 9,
                        "prose rules must not report hits inside fenced code block (got line {line})"
                    );
                }
            }
        );
    }

    #[test]
    fn yamllint_pack_cases() {
        let worker = ryo_yaml::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Yaml,
            ExpectationKind::RuleSpan,
            21,
            52,
            |_rules, program| {
                let hits = run_smoke_with_program(&program, "sample.yaml", b"a: 1\na: 2\n");
                assert!(!hits.is_empty(), "yamllint must detect duplicate keys");
            }
        );
    }

    #[test]
    fn yaml_vacuum_pack_cases() {
        let worker = ryo_yaml::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::YamlVacuum,
            ExpectationKind::RuleSpan,
            55,
            163,
            |_rules, program| {
                let sample =
                    b"openapi: '3.0.3'\ninfo:\n  title: Demo\n  version: '1.0'\npaths: {}\n";
                let hits = run_smoke_with_program(&program, "openapi.yaml", sample);
                assert!(!hits.is_empty(), "yaml-vacuum must flag incomplete OpenAPI");
            }
        );
    }

    #[test]
    fn eslint_json_pack_cases() {
        let worker = ryo_json::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Json,
            ExpectationKind::RuleSpan,
            5,
            20,
            |_rules, program| {
                let hits = run_smoke_with_program(&program, "sample.json", br#"{"a": 1, "a": 2}"#);
                assert!(!hits.is_empty(), "eslint-json must detect duplicate keys");
            }
        );
    }

    #[test]
    fn json_vacuum_pack_cases() {
        let worker = ryo_json::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::JsonVacuum,
            ExpectationKind::RuleSpan,
            43,
            128,
            |_rules, program| {
                let sample = br#"{"openapi": "3.0.3", "info": {"title": "Demo", "version": "1.0"}, "paths": {}}"#;
                let hits = run_smoke_with_program(&program, "openapi.json", sample);
                assert!(!hits.is_empty(), "json-vacuum must flag incomplete OpenAPI");
            }
        );
    }

    #[test]
    fn taplo_pack_cases() {
        let worker = ryo_toml::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Toml,
            ExpectationKind::RuleSpan,
            45,
            109
        );
    }

    #[test]
    fn shellcheck_pack_cases() {
        let worker = ryo_bash::factory::new(
            ExclusiveProfiler::default(),
            ryo_bash::settings::Settings::latest(),
        );
        let _ = verify_pack!(
            worker,
            PackLanguage::Bash,
            ExpectationKind::RuleSpan,
            114,
            412
        );
    }

    #[test]
    fn hlint_pack_cases() {
        let worker = ryo_haskell::factory::new(
            ExclusiveProfiler::default(),
            ryo_haskell::settings::Settings::latest(),
        );
        let _ = verify_pack!(
            worker,
            PackLanguage::Haskell,
            ExpectationKind::RuleSpan,
            122,
            490
        );
    }

    #[test]
    fn credo_pack_cases() {
        let worker = ryo_elixir::factory::new(ExclusiveProfiler::default());
        let _ = verify_pack!(
            worker,
            PackLanguage::Elixir,
            ExpectationKind::RuleLine,
            90,
            274
        );
    }
}
