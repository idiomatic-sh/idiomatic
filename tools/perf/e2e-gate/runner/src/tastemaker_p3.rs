//! Canonical P3 Tastemaker multi-language, parameterized, 2-stage (`match`/`extract` + `compare`)
//! execution adapter delegating compilation and execution strictly through `ryo_sdk`.

use crate::{
    ChunkHits, Cli, FileHitChunk, NativeBatch, PackRequest, ensure_unique_paths, load_request_json,
    module_paths, normalize_rel_path, python_target,
};
use cpu_time::ProcessTime;
use instrumentation::Instruments;
use ryo_sdk::query::{
    BatchBytes, BatchPath, BoundProvider, CompareHitSpan, CompiledMultiFileQuery, CorpusFileMeta,
    ExecutionWorkers, HostedCell, HostedCellType, HostedColumnSchema, HostedRelationSchema,
    HostedRow, HostedTable, MultiFilePackSpec, MultiFileRuleSpec, MultiFileRunConfig,
    MultiFileRunEntryServicePort as _, MultiFileRunRequest, ProfileRecording, ProviderName,
    QueryModule, QueryParamBinding, QueryParamValue, RejectedFilePolicy,
    SourceFile, count_logical_lines,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Instant;

/// Exported Tastemaker rule entry inside a pack JSON file.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ExportedRule {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) category: String,
    pub(crate) query: String,
    #[serde(default)]
    pub(crate) language: Option<String>,
    #[serde(default)]
    pub(crate) languages: Vec<String>,
    #[serde(default)]
    pub(crate) parameters: BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub(crate) include: Vec<String>,
    #[serde(default)]
    pub(crate) exclude: Vec<String>,
}

/// Exported `tastemaker.placed` relation row inside a pack JSON file.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct ExportedPlacedRow {
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) entry: String,
    #[serde(default)]
    pub(crate) package: String,
    #[serde(default)]
    pub(crate) template: String,
    #[serde(default)]
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) spec: String,
}

/// Per-rule metadata attached to a `PackRequest` for canonical P3 Tastemaker execution.
#[derive(Clone, Debug)]
pub(crate) struct TastemakerRuleSpec {
    pub(crate) languages: Vec<String>,
    pub(crate) parameters: BTreeMap<String, serde_json::Value>,
    pub(crate) include: Vec<String>,
    pub(crate) exclude: Vec<String>,
}

/// Complete Tastemaker pack metadata attached to `PackRequest`.
#[derive(Clone, Debug, Default)]
pub(crate) struct TastemakerPackMeta {
    pub(crate) rule_specs: BTreeMap<String, TastemakerRuleSpec>,
    pub(crate) placed: Vec<ExportedPlacedRow>,
}

/// Fail loudly with an explicit diagnostic if a query uses legacy pre-P3 relational syntax
/// (`let <ident> = ...`) instead of canonical P3 structural/compare RyoQL.
pub(crate) fn reject_legacy_relational_query(rule_id: &str, query: &str) -> Result<(), String> {
    let mut rest = query;
    loop {
        rest = rest.trim_start();
        if let Some(after_hash) = rest.strip_prefix('#') {
            rest = after_hash.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        if let Some(after_slash) = rest.strip_prefix("//") {
            rest = after_slash.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        break;
    }
    if let Some(after_let) = rest.strip_prefix("let")
        && after_let
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_whitespace())
    {
        return Err(format!(
            "{rule_id}: legacy pre-P3 relational RyoQL (`let ... = select ...`) is unsupported on the canonical P3 engine; lift the rule to P3 structural (`match ...; emit ...`) or 2-stage (`extract ...; compare ...; emit ...`) RyoQL"
        ));
    }
    Ok(())
}

/// Convert JSON `"parameters"` map into typed SDK `QueryParamBinding`s (fail closed on unsupported types).
fn json_params_to_sdk_bindings(
    rule_id: &str,
    params: &BTreeMap<String, serde_json::Value>,
) -> Result<Vec<QueryParamBinding>, String> {
    let mut out = Vec::with_capacity(params.len());
    for (name, val) in params {
        let value = match val {
            serde_json::Value::String(s) => QueryParamValue::Text(s.clone()),
            serde_json::Value::Number(n) => {
                let i = n.as_i64().ok_or_else(|| {
                    format!("{rule_id}: parameter `{name}` must be an integer, got `{n}`")
                })?;
                QueryParamValue::Number(i)
            }
            serde_json::Value::Array(items) => {
                if items.is_empty() {
                    QueryParamValue::TextList(Vec::new())
                } else if items.iter().all(serde_json::Value::is_string) {
                    let strs: Vec<String> = items
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                    QueryParamValue::TextList(strs)
                } else if items.iter().all(serde_json::Value::is_i64) {
                    let nums: Vec<i64> =
                        items.iter().filter_map(serde_json::Value::as_i64).collect();
                    QueryParamValue::NumberList(nums)
                } else {
                    return Err(format!(
                        "{rule_id}: parameter `{name}` array must contain uniform strings or integers"
                    ));
                }
            }
            other => {
                return Err(format!(
                    "{rule_id}: unsupported parameter `{name}` value type: `{other}`"
                ));
            }
        };
        out.push(QueryParamBinding {
            name: name.clone(),
            value,
        });
    }
    Ok(out)
}

/// Match a single path segment against a glob segment containing `*` and `?` wildcards.
fn glob_segment_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0_usize, 0_usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0_usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Match a normalized repository-relative POSIX path against a glob pattern supporting `**`, `*`, `?`.
pub(crate) fn glob_matches(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim_start_matches("./");
    if pat == "**" || pat == "**/*" {
        return true;
    }
    let pat_segs: Vec<&str> = pat.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut dp = vec![false; path_segs.len() + 1];
    dp[0] = true;
    for pseg in pat_segs {
        if pseg == "**" {
            for idx in 1..=path_segs.len() {
                dp[idx] = dp[idx] || dp[idx - 1];
            }
        } else {
            let mut next = vec![false; path_segs.len() + 1];
            for idx in 0..path_segs.len() {
                if dp[idx] && glob_segment_matches(pseg, path_segs[idx]) {
                    next[idx + 1] = true;
                }
            }
            dp = next;
        }
    }
    dp[path_segs.len()]
}

/// Check whether `path` satisfies a rule's `include` and `exclude` glob filters.
pub(crate) fn path_allowed_by_globs(path: &str, include: &[String], exclude: &[String]) -> bool {
    let included = include.is_empty() || include.iter().any(|pat| glob_matches(pat, path));
    if !included {
        return false;
    }
    !exclude.iter().any(|pat| glob_matches(pat, path))
}

/// Hosted `tastemaker.placed` relation schema visible to Stage-2 `compare` clauses.
fn placed_hosted_schema() -> HostedRelationSchema {
    HostedRelationSchema {
        name: String::from("tastemaker.placed"),
        columns: vec![
            HostedColumnSchema::non_null("path", HostedCellType::File),
            HostedColumnSchema::non_null("entry", HostedCellType::Text),
            HostedColumnSchema::non_null("package", HostedCellType::Text),
            HostedColumnSchema::non_null("template", HostedCellType::Text),
            HostedColumnSchema::non_null("version", HostedCellType::Text),
            HostedColumnSchema::non_null("spec", HostedCellType::Text),
        ],
    }
}

fn build_placed_hosted_table(placed: &[ExportedPlacedRow]) -> Result<HostedTable, String> {
    let mut rows = Vec::with_capacity(placed.len());
    for entry in placed {
        let norm = normalize_rel_path(&entry.path)?;
        rows.push(HostedRow {
            cells: vec![
                HostedCell::File(norm),
                HostedCell::Text(entry.entry.clone()),
                HostedCell::Text(entry.package.clone()),
                HostedCell::Text(entry.template.clone()),
                HostedCell::Text(entry.version.clone()),
                HostedCell::Text(entry.spec.clone()),
            ],
        });
    }
    Ok(HostedTable {
        name: String::from("tastemaker.placed"),
        columns: vec![
            String::from("path"),
            String::from("entry"),
            String::from("package"),
            String::from("template"),
            String::from("version"),
            String::from("spec"),
        ],
        rows,
    })
}

/// Supported target language identifiers for P3 Tastemaker rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum TmLang {
    Rust,
    Typescript,
    Python,
    Go,
    Toml,
    Json,
    Html,
    Css,
    Markdown,
    Yaml,
    Sql,
    Bash,
    Haskell,
    Elixir,
}

impl TmLang {
    fn parse(name: &str) -> Result<Self, String> {
        match name {
            "rust" | "rs" => Ok(Self::Rust),
            "typescript" | "ts" | "javascript" | "js" => Ok(Self::Typescript),
            "python" | "py" => Ok(Self::Python),
            "go" => Ok(Self::Go),
            "toml" => Ok(Self::Toml),
            "json" => Ok(Self::Json),
            "html" => Ok(Self::Html),
            "css" => Ok(Self::Css),
            "markdown" | "md" => Ok(Self::Markdown),
            "yaml" | "yml" => Ok(Self::Yaml),
            "sql" => Ok(Self::Sql),
            "bash" | "sh" => Ok(Self::Bash),
            "haskell" | "hs" => Ok(Self::Haskell),
            "elixir" | "ex" => Ok(Self::Elixir),
            other => Err(format!("unsupported tastemaker rule language `{other}`")),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Typescript => "typescript",
            Self::Python => "python",
            Self::Go => "go",
            Self::Toml => "toml",
            Self::Json => "json",
            Self::Html => "html",
            Self::Css => "css",
            Self::Markdown => "markdown",
            Self::Yaml => "yaml",
            Self::Sql => "sql",
            Self::Bash => "bash",
            Self::Haskell => "haskell",
            Self::Elixir => "elixir",
        }
    }

    fn matches_extension(self, ext: &str) -> bool {
        match self {
            Self::Rust => ext == "rs",
            Self::Typescript => {
                matches!(
                    ext,
                    "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs"
                )
            }
            Self::Python => matches!(ext, "py" | "pyi"),
            Self::Go => ext == "go",
            Self::Toml => ext == "toml",
            Self::Json => matches!(ext, "json" | "jsonc"),
            Self::Html => matches!(ext, "html" | "htm"),
            Self::Css => ext == "css",
            Self::Markdown => matches!(ext, "md" | "markdown"),
            Self::Yaml => matches!(ext, "yaml" | "yml"),
            Self::Sql => ext == "sql",
            Self::Bash => matches!(ext, "sh" | "bash"),
            Self::Haskell => ext == "hs",
            Self::Elixir => matches!(ext, "ex" | "exs"),
        }
    }
}

/// Check whether a Tastemaker request can run on the fast single-file Rust structural path
/// (with warm cache), OR requires full P3 multi-language / parameterized / 2-stage execution.
pub(crate) fn requires_p3_multi_stage(request: &PackRequest) -> Result<bool, String> {
    for (rule_id, query) in &request.rules {
        reject_legacy_relational_query(rule_id, query)?;
    }
    let Some(meta) = request.tastemaker_meta.as_ref() else {
        return Ok(false);
    };
    if !meta.placed.is_empty() {
        return Ok(true);
    }
    for spec in meta.rule_specs.values() {
        if !spec.parameters.is_empty() || !spec.include.is_empty() || !spec.exclude.is_empty() {
            return Ok(true);
        }
        if !spec.languages.is_empty()
            && spec
                .languages
                .iter()
                .any(|lang| !matches!(lang.as_str(), "rust" | "rs"))
        {
            return Ok(true);
        }
    }
    for query in request.rules.values() {
        if query.contains("extract ") || query.contains("compare ") || query.contains("param ") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Execute a full P3 Tastemaker pack via `ryo_sdk::query::CompiledMultiFileQuery` +
/// `MultiFileRunEntryServicePort`, supporting single-file rules, parameterized rules,
/// Stage-1 `extract` + Stage-2 `compare`, hosted `tastemaker.placed`, built-in `files`,
/// `include`/`exclude` globs, and multi-language corpora.
pub(crate) fn run_tastemaker_p3<K: Instruments>(
    cli: &Cli,
    py_target: &str,
    request: &PackRequest,
    pack: &Path,
    kit: K,
) -> Result<NativeBatch, String> {
    ensure_unique_paths(request.files.iter().map(String::as_str))?;
    if cli.workers == 0 {
        return Err("workers must be positive".into());
    }
    let workers = cli.workers.min(request.files.len().max(1));
    let exec_workers = if workers <= 1 {
        ExecutionWorkers::Single
    } else {
        ExecutionWorkers::Parallel(NonZeroUsize::new(workers).expect("workers > 1"))
    };
    let overrides = load_request_json(cli.request_json.as_deref())?;
    let mut query_modules = Vec::new();
    for (name, path) in module_paths(
        pack,
        overrides.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("rust/tastemaker"),
    )? {
        let file = pack.join(path);
        let body = fs::read_to_string(&file).map_err(|err| format!("{} {err}", file.display()))?;
        query_modules.push(QueryModule { name, source: body });
    }

    let start = Instant::now();
    let cpu = ProcessTime::now();

    let rule_names: Vec<String> = request.rules.keys().cloned().collect();
    let rule_queries: Vec<&str> = request.rules.values().map(String::as_str).collect();
    let meta = request.tastemaker_meta.as_ref();
    let rule_specs: Vec<Option<&TastemakerRuleSpec>> = rule_names
        .iter()
        .map(|name| meta.and_then(|m| m.rule_specs.get(name)))
        .collect();
    let mut rule_bindings = Vec::with_capacity(rule_names.len());
    let mut lang_to_rules: BTreeMap<TmLang, Vec<usize>> = BTreeMap::new();
    for (idx, name) in rule_names.iter().enumerate() {
        reject_legacy_relational_query(name, rule_queries[idx])?;
        let bindings = match rule_specs[idx] {
            Some(spec) => json_params_to_sdk_bindings(name, &spec.parameters)?,
            None => Vec::new(),
        };
        rule_bindings.push(bindings);
        let langs: Vec<TmLang> = match rule_specs[idx] {
            Some(spec) if !spec.languages.is_empty() => spec
                .languages
                .iter()
                .map(|l| TmLang::parse(l))
                .collect::<Result<Vec<_>, _>>()?,
            _ => vec![TmLang::Rust],
        };
        for lang in langs {
            lang_to_rules.entry(lang).or_default().push(idx);
        }
    }

    let py_ver = python_target(py_target)?;
    let placed_rows = meta.map_or(&[][..], |m| m.placed.as_slice());
    let placed_table = build_placed_hosted_table(placed_rows)?;
    let hosted_schemas = vec![placed_hosted_schema()];

    let mut file_bytes: Vec<Vec<u8>> = Vec::with_capacity(request.files.len());
    let mut files_meta: Vec<CorpusFileMeta> = Vec::with_capacity(request.files.len());
    let mut file_index_by_path: HashMap<&str, usize> = HashMap::with_capacity(request.files.len());
    let mut source_bytes = 0_u64;
    for (idx, rel) in request.files.iter().enumerate() {
        let bytes = if let Some((_, edited)) = request.beside.iter().find(|(p, _)| p == rel) {
            edited.as_bytes().to_vec()
        } else {
            let full = request.root.join(rel);
            fs::read(&full).map_err(|err| format!("{rel}: {err}"))?
        };
        let byte_len = bytes.len();
        source_bytes = source_bytes.saturating_add(u64::try_from(byte_len).unwrap_or(u64::MAX));
        let lines = count_logical_lines(&bytes);
        files_meta.push(CorpusFileMeta {
            path: BatchPath(rel.clone()),
            lines,
            bytes: byte_len,
        });
        file_bytes.push(bytes);
        file_index_by_path.insert(rel.as_str(), idx);
    }

    let mut per_file_hits_map: BTreeMap<usize, Vec<(u32, u32, u32)>> = BTreeMap::new();
    let mut all_rejected: BTreeSet<String> = BTreeSet::new();

    for (lang, rule_indices) in &lang_to_rules {
        let mut target_files = Vec::new();
        let mut target_global_indices = Vec::new();
        let mut additional_files = Vec::new();
        for (idx, rel) in request.files.iter().enumerate() {
            let matches_lang = Path::new(rel)
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| lang.matches_extension(ext));
            if matches_lang {
                target_global_indices.push(idx);
                target_files.push(SourceFile {
                    path: BatchPath(rel.clone()),
                    source: BatchBytes(file_bytes[idx].clone()),
                });
            } else {
                additional_files.push(files_meta[idx].clone());
            }
        }

        let pack_spec = MultiFilePackSpec {
            rules: rule_indices
                .iter()
                .map(|&global_idx| MultiFileRuleSpec {
                    name: rule_names[global_idx].clone(),
                    source: rule_queries[global_idx].to_owned(),
                    params: rule_bindings[global_idx].clone(),
                })
                .collect(),
            modules: query_modules.clone(),
            hosted_schemas: hosted_schemas.clone(),
        };

        macro_rules! run_sdk_multi {
            ($provider_expr:expr) => {{
                let bound =
                    BoundProvider::new(ProviderName(lang.as_str().to_owned()), $provider_expr)
                        .map_err(|err| format!("bind {}: {err}", lang.as_str()))?;
                let compiled = CompiledMultiFileQuery::compile_pack_with_instruments(
                    bound,
                    &pack_spec,
                    kit.clone(),
                )
                .map_err(|err| format!("compile {}: {err}", lang.as_str()))?;
                let mut runner = ryo_sdk::factory::new_multi_file(
                    compiled,
                    MultiFileRunConfig::single_worker()
                        .with_workers(exec_workers)
                        .with_instruments(kit.clone()),
                );
                let report = runner
                    .run_multi_with_corpus(
                        MultiFileRunRequest {
                            files: target_files,
                            hosted_tables: vec![placed_table.clone()],
                            recording: ProfileRecording::Off,
                            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
                        },
                        additional_files,
                    )
                    .map_err(|err| format!("execute {}: {err}", lang.as_str()))?;

                for rej in report.rejected_files {
                    all_rejected.insert(rej.path.0);
                }
                for file_findings in report.files {
                    let global_file_idx = target_global_indices[file_findings.file_index.0];
                    let path = &request.files[global_file_idx];
                    for hit in file_findings.hits {
                        let global_rule = rule_indices[hit.rule.0];
                        if let Some(spec) = rule_specs[global_rule]
                            && !path_allowed_by_globs(path, &spec.include, &spec.exclude)
                        {
                            continue;
                        }
                        let rule_u32 = u32::try_from(global_rule)
                            .map_err(|_| String::from("rule index exceeds u32::MAX"))?;
                        per_file_hits_map.entry(global_file_idx).or_default().push((
                            rule_u32,
                            hit.start.0,
                            hit.end.0,
                        ));
                    }
                }
                for hit in report.compare_hits {
                    let global_rule = rule_indices[hit.rule.0];
                    let hit_file = hit.file.as_str();
                    if let Some(spec) = rule_specs[global_rule]
                        && !path_allowed_by_globs(hit_file, &spec.include, &spec.exclude)
                    {
                        continue;
                    }
                    let Some(&file_idx) = file_index_by_path.get(hit_file) else {
                        return Err(format!(
                            "Stage-2 compare hit referenced file `{hit_file}` outside corpus"
                        ));
                    };
                    let (s, e) = match hit.span {
                        CompareHitSpan::Range { start, end } => (start.0, end.0),
                        CompareHitSpan::FileOnly => (0_u32, 0_u32),
                    };
                    let rule_u32 = u32::try_from(global_rule)
                        .map_err(|_| String::from("rule index exceeds u32::MAX"))?;
                    per_file_hits_map
                        .entry(file_idx)
                        .or_default()
                        .push((rule_u32, s, e));
                }
            }};
        }

        match lang {
            TmLang::Rust => run_sdk_multi!(ryo_rust::factory::new(kit.clone())),
            TmLang::Typescript => run_sdk_multi!(ryo_typescript::factory::new(kit.clone())),
            TmLang::Python => run_sdk_multi!(ryo_python::factory::new(
                kit.clone(),
                ryo_python::settings::Settings::new(py_ver),
            )),
            TmLang::Go => run_sdk_multi!(ryo_go::factory::new(kit.clone())),
            TmLang::Toml => run_sdk_multi!(ryo_toml::factory::new(kit.clone())),
            TmLang::Json => run_sdk_multi!(ryo_json::factory::new(kit.clone())),
            TmLang::Html => run_sdk_multi!(ryo_html::factory::new(kit.clone())),
            TmLang::Css => run_sdk_multi!(ryo_css::factory::new(kit.clone())),
            TmLang::Markdown => run_sdk_multi!(ryo_markdown::factory::new(kit.clone())),
            TmLang::Yaml => run_sdk_multi!(ryo_yaml::factory::new(kit.clone())),
            TmLang::Sql => run_sdk_multi!(ryo_sql::factory::new(kit.clone())),
            TmLang::Bash => run_sdk_multi!(ryo_bash::factory::new(
                kit.clone(),
                ryo_bash::settings::Settings::latest(),
            )),
            TmLang::Haskell => run_sdk_multi!(ryo_haskell::factory::new(
                kit.clone(),
                ryo_haskell::settings::Settings::latest(),
            )),
            TmLang::Elixir => run_sdk_multi!(ryo_elixir::factory::new(kit.clone())),
        }
    }

    drop(file_bytes);

    let mut chunks: Vec<FileHitChunk> = Vec::with_capacity(per_file_hits_map.len());
    for (file_idx, hits) in per_file_hits_map {
        if !hits.is_empty() {
            let file_idx_u32 =
                u32::try_from(file_idx).map_err(|_| String::from("file index exceeds u32::MAX"))?;
            chunks.push((file_idx_u32, ChunkHits::Owned(hits)));
        }
    }

    let mut processed_paths = request.files.clone();
    processed_paths.sort_unstable();
    let live_paths = processed_paths.clone();
    let refused_files: Vec<String> = all_rejected.into_iter().collect();
    let refused = refused_files.len();

    Ok(NativeBatch {
        rules: rule_names,
        files: request.files.clone(),
        processed_paths,
        live_paths,
        replayed_paths: Vec::new(),
        chunks,
        workers,
        files_processed: request.files.len(),
        cache_replayed: 0,
        source_bytes,
        unread: 0,
        unread_samples: Vec::new(),
        refused,
        live_refused: refused,
        refused_files,
        warm_cache_loaded: 0,
        warm_cache_created: 0,
        wall_ms: start.elapsed().as_secs_f64() * 1000.0,
        cpu_ms: cpu.elapsed().as_secs_f64() * 1000.0,
    })
}
