//! Canonical P3 Tastemaker multi-language, parameterized, 2-stage (`match`/`extract` + `compare`)
//! execution adapter delegating compilation and execution strictly through `ryo_sdk`.

use crate::all_packs::{NoopSdkLoader, NoopSdkSink};
use crate::{
    ChunkHits, Cli, FileHitChunk, NativeBatch, PackRequest, ensure_unique_paths, load_request_json,
    module_paths, normalize_rel_path, python_target,
};
use cpu_time::ProcessTime;
use instrumentation::Instruments;
use ryo_sdk::query::{
    BatchBytes, BatchCache, BatchPath, CompareHitSpan, CorpusFileMeta, ExecutionWorkers,
    HostedCell, HostedCellType, HostedColumnNullability, HostedColumnSpec, HostedRelationSpec,
    HostedRow, HostedTable, MultiFilePackSpec, MultiFileRuleSpec, MultiFileRunRequest,
    ProfileRecording, ProviderName, QueryModule, QueryParamBinding, QueryParamValue,
    RejectedFilePolicy, RunEntryServicePort as _, ScreeningPolicy, SdkCellNumber, SdkCellText,
    SdkColumnName, SdkCorpusBytes, SdkLineCount, SdkModuleName, SdkModuleSource, SdkParamName,
    SdkRelationName, SdkRuleName, SdkRuleSource, SdkSettings, SourceFile,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Instant;

const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;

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

fn is_legacy_relational_query(query: &str) -> bool {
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
    rest.strip_prefix("let")
        .and_then(|after_let| after_let.chars().next())
        .is_some_and(|ch| ch.is_ascii_whitespace())
}

fn json_array_to_param_value(
    rule_id: &str,
    name: &str,
    items: &[serde_json::Value],
) -> Result<QueryParamValue, String> {
    let Some(first) = items.first() else {
        return Ok(QueryParamValue::TextList(Vec::new()));
    };
    if first.is_string() {
        let strs = items
            .iter()
            .map(|item| {
                item.as_str().map(str::to_owned).ok_or_else(|| {
                    let mut msg = String::new();
                    if write!(
                        &mut msg,
                        "{rule_id}: parameter `{name}` array must contain uniform strings or integers"
                    )
                    .is_err()
                    {
                        unreachable!("writing to String cannot fail");
                    }
                    msg
                })
            })
            .collect::<Result<Vec<String>, String>>()?;
        return Ok(QueryParamValue::TextList(
            strs.into_iter().map(SdkCellText).collect(),
        ));
    }
    if first.is_i64() {
        let nums = items
            .iter()
            .map(|item| {
                item.as_i64().ok_or_else(|| {
                    let mut msg = String::new();
                    if write!(
                        &mut msg,
                        "{rule_id}: parameter `{name}` array must contain uniform strings or integers"
                    )
                    .is_err()
                    {
                        unreachable!("writing to String cannot fail");
                    }
                    msg
                })
            })
            .collect::<Result<Vec<i64>, String>>()?;
        return Ok(QueryParamValue::NumberList(
            nums.into_iter().map(SdkCellNumber).collect(),
        ));
    }
    let mut msg = String::new();
    if write!(
        &mut msg,
        "{rule_id}: parameter `{name}` array must contain uniform strings or integers"
    )
    .is_err()
    {
        unreachable!("writing to String cannot fail");
    }
    Err(msg)
}

/// Convert JSON `"parameters"` map into typed SDK `QueryParamBinding`s (fail closed on unsupported types).
fn json_params_to_sdk_bindings(
    rule_id: &str,
    params: &BTreeMap<String, serde_json::Value>,
) -> Result<Vec<QueryParamBinding>, String> {
    params
        .iter()
        .map(|(name, val)| {
            let value = match val {
                serde_json::Value::String(s) => {
                    QueryParamValue::Text(SdkCellText(s.as_str().to_owned()))
                }
                serde_json::Value::Number(n) => {
                    let i = n.as_i64().ok_or_else(|| {
                        let mut msg = String::new();
                        if write!(
                            &mut msg,
                            "{rule_id}: parameter `{name}` must be an integer, got `{n}`"
                        )
                        .is_err()
                        {
                            unreachable!("writing to String cannot fail");
                        }
                        msg
                    })?;
                    QueryParamValue::Number(SdkCellNumber(i))
                }
                serde_json::Value::Array(items) => json_array_to_param_value(rule_id, name, items)?,
                other => {
                    let mut msg = String::new();
                    if write!(
                        &mut msg,
                        "{rule_id}: unsupported parameter `{name}` value type: `{other}`"
                    )
                    .is_err()
                    {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(msg);
                }
            };
            Ok(QueryParamBinding {
                param_name: SdkParamName(name.as_str().to_owned()),
                param_value: value,
            })
        })
        .collect()
}

/// Match a normalized repository-relative POSIX path against a glob pattern supporting `**`, `*`, `?`.
pub(crate) fn glob_matches(pattern: &str, path: &str) -> bool {
    let pat = pattern.trim_start_matches("./");
    if pat == "**" || pat == "**/*" {
        return true;
    }
    let pat_segs: Vec<&str> = pat.split('/').filter(|s| !s.is_empty()).collect();
    let path_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let (mut pi, mut ti) = (0_usize, 0_usize);
    let mut globstar_pi: Option<usize> = None;
    let mut globstar_ti = 0_usize;
    let mut in_seg = false;
    let mut seg_pat = "";
    let mut seg_txt = "";
    let mut seg_star_pat: Option<&str> = None;
    let mut seg_star_txt = "";

    while ti < path_segs.len() || in_seg {
        if !in_seg {
            if pi < pat_segs.len() && pat_segs[pi] == "**" {
                globstar_pi = Some(pi);
                pi += 1;
                globstar_ti = ti;
                continue;
            }
            if pi < pat_segs.len() {
                in_seg = true;
                seg_pat = pat_segs[pi];
                seg_txt = path_segs[ti];
                seg_star_pat = None;
                seg_star_txt = "";
                continue;
            }
            let Some(sp) = globstar_pi else {
                return false;
            };
            pi = sp + 1;
            globstar_ti += 1;
            ti = globstar_ti;
            continue;
        }

        if let Some(tc) = seg_txt.chars().next() {
            let mut p_chars = seg_pat.chars();
            match p_chars.next() {
                Some('*') => {
                    seg_star_pat = Some(p_chars.as_str());
                    seg_pat = p_chars.as_str();
                    seg_star_txt = seg_txt;
                }
                Some(pc) if pc == '?' || pc == tc => {
                    seg_pat = p_chars.as_str();
                    seg_txt = &seg_txt[tc.len_utf8()..];
                }
                _ => {
                    if let Some(sp) = seg_star_pat
                        && let Some(sc) = seg_star_txt.chars().next()
                    {
                        seg_star_txt = &seg_star_txt[sc.len_utf8()..];
                        seg_txt = seg_star_txt;
                        seg_pat = sp;
                    } else {
                        in_seg = false;
                        let Some(sp) = globstar_pi else {
                            return false;
                        };
                        pi = sp + 1;
                        globstar_ti += 1;
                        ti = globstar_ti;
                    }
                }
            }
        } else if seg_pat.trim_start_matches('*').is_empty() {
            in_seg = false;
            pi += 1;
            ti += 1;
        } else {
            in_seg = false;
            let Some(sp) = globstar_pi else {
                return false;
            };
            pi = sp + 1;
            globstar_ti += 1;
            ti = globstar_ti;
        }
    }
    while pi < pat_segs.len() && pat_segs[pi] == "**" {
        pi += 1;
    }
    pi == pat_segs.len()
}

/// Check whether `path` satisfies a rule's `include` and `exclude` glob filters.
pub(crate) fn path_allowed_by_globs(path: &str, include: &[String], exclude: &[String]) -> bool {
    if !include.is_empty() {
        let mut matched = false;
        for pat in include {
            if glob_matches(pat, path) {
                matched = true;
                break;
            }
        }
        if !matched {
            return false;
        }
    }
    for pat in exclude {
        if glob_matches(pat, path) {
            return false;
        }
    }
    true
}

/// Hosted `tastemaker.placed` relation schema visible to Stage-2 `compare` clauses.
fn placed_hosted_schema() -> HostedRelationSpec {
    let non_null = |name: &str, cell_type: HostedCellType| HostedColumnSpec {
        col_name: SdkColumnName(name.to_owned()),
        cell_type,
        nullability: HostedColumnNullability::NonNull,
    };
    HostedRelationSpec {
        rel_name: SdkRelationName(String::from("tastemaker.placed")),
        rel_columns: vec![
            non_null("path", HostedCellType::File),
            non_null("entry", HostedCellType::Text),
            non_null("package", HostedCellType::Text),
            non_null("template", HostedCellType::Text),
            non_null("version", HostedCellType::Text),
            non_null("spec", HostedCellType::Text),
        ],
    }
}

fn build_placed_hosted_table(placed: &[ExportedPlacedRow]) -> Result<HostedTable, String> {
    let rows = placed
        .iter()
        .map(|entry| {
            let norm = normalize_rel_path(&entry.path)?;
            Ok(HostedRow {
                cells: vec![
                    HostedCell::File(BatchPath(norm)),
                    HostedCell::Text(SdkCellText(entry.entry.as_str().to_owned())),
                    HostedCell::Text(SdkCellText(entry.package.as_str().to_owned())),
                    HostedCell::Text(SdkCellText(entry.template.as_str().to_owned())),
                    HostedCell::Text(SdkCellText(entry.version.as_str().to_owned())),
                    HostedCell::Text(SdkCellText(entry.spec.as_str().to_owned())),
                ],
            })
        })
        .collect::<Result<Vec<HostedRow>, String>>()?;
    Ok(HostedTable {
        table_name: SdkRelationName(String::from("tastemaker.placed")),
        table_columns: vec![
            SdkColumnName(String::from("path")),
            SdkColumnName(String::from("entry")),
            SdkColumnName(String::from("package")),
            SdkColumnName(String::from("template")),
            SdkColumnName(String::from("version")),
            SdkColumnName(String::from("spec")),
        ],
        table_rows: rows,
    })
}

/// Supported target language identifiers for P3 Tastemaker rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
enum TmLang {
    Rust = 0,
    Typescript = 1,
    Python = 2,
    Go = 3,
    Toml = 4,
    Json = 5,
    Html = 6,
    Css = 7,
    Markdown = 8,
    Yaml = 9,
    Sql = 10,
    Bash = 11,
    Haskell = 12,
    Elixir = 13,
}

impl TmLang {
    const ALL: [Self; 14] = [
        Self::Rust,
        Self::Typescript,
        Self::Python,
        Self::Go,
        Self::Toml,
        Self::Json,
        Self::Html,
        Self::Css,
        Self::Markdown,
        Self::Yaml,
        Self::Sql,
        Self::Bash,
        Self::Haskell,
        Self::Elixir,
    ];

    fn parse(name: &str) -> Option<Self> {
        match name {
            "rust" | "rs" => Some(Self::Rust),
            "typescript" | "ts" | "javascript" | "js" => Some(Self::Typescript),
            "python" | "py" => Some(Self::Python),
            "go" => Some(Self::Go),
            "toml" => Some(Self::Toml),
            "json" => Some(Self::Json),
            "html" => Some(Self::Html),
            "css" => Some(Self::Css),
            "markdown" | "md" => Some(Self::Markdown),
            "yaml" | "yml" => Some(Self::Yaml),
            "sql" => Some(Self::Sql),
            "bash" | "sh" => Some(Self::Bash),
            "haskell" | "hs" => Some(Self::Haskell),
            "elixir" | "ex" => Some(Self::Elixir),
            _ => None,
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

    fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            "rs" => Some(Self::Rust),
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(Self::Typescript),
            "py" | "pyi" => Some(Self::Python),
            "go" => Some(Self::Go),
            "toml" => Some(Self::Toml),
            "json" | "jsonc" => Some(Self::Json),
            "html" | "htm" => Some(Self::Html),
            "css" => Some(Self::Css),
            "md" | "markdown" => Some(Self::Markdown),
            "yaml" | "yml" => Some(Self::Yaml),
            "sql" => Some(Self::Sql),
            "sh" | "bash" => Some(Self::Bash),
            "hs" => Some(Self::Haskell),
            "ex" | "exs" => Some(Self::Elixir),
            _ => None,
        }
    }

    fn from_path(rel: &str) -> Option<Self> {
        Path::new(rel)
            .extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_extension)
    }

    fn bit(self) -> u16 {
        1_u16 << (self as u8)
    }
}

fn has_p3_stage_keyword(query: &str) -> bool {
    let bytes = query.as_bytes();
    let mut i = 0_usize;
    while i < bytes.len() {
        let rest = &bytes[i..];
        if (rest[0] == b'e' && rest.starts_with(b"extract "))
            || (rest[0] == b'c' && rest.starts_with(b"compare "))
            || (rest[0] == b'p' && rest.starts_with(b"param "))
        {
            return true;
        }
        i += 1;
    }
    false
}

fn rule_lang_mask(spec: Option<&TastemakerRuleSpec>) -> Result<u16, &str> {
    let Some(spec) = spec else {
        return Ok(TmLang::Rust.bit());
    };
    if spec.languages.is_empty() {
        return Ok(TmLang::Rust.bit());
    }
    let mut mask = 0_u16;
    for lang_name in &spec.languages {
        let Some(lang) = TmLang::parse(lang_name) else {
            return Err(lang_name.as_str());
        };
        mask |= lang.bit();
    }
    Ok(mask)
}

fn load_file_bytes(root: &Path, rel: &str, beside: Option<&str>) -> Result<Vec<u8>, String> {
    if let Some(edited) = beside {
        return Ok(Vec::from(edited.as_bytes()));
    }
    let full = root.join(rel);
    let meta = fs::metadata(&full).map_err(|err| {
        let mut msg = String::new();
        if write!(&mut msg, "{rel}: {err}").is_err() {
            unreachable!("writing to String cannot fail");
        }
        msg
    })?;
    if meta.len() > MAX_FILE_BYTES {
        let mut msg = String::new();
        if write!(&mut msg, "{rel}: exceeds {MAX_FILE_BYTES} bytes").is_err() {
            unreachable!("writing to String cannot fail");
        }
        return Err(msg);
    }
    fs::read(&full).map_err(|err| {
        let mut msg = String::new();
        if write!(&mut msg, "{rel}: {err}").is_err() {
            unreachable!("writing to String cannot fail");
        }
        msg
    })
}

fn count_logical_lines(bytes: &[u8]) -> Result<u64, String> {
    let nl = bytes.iter().filter(|&&b| b == b'\n').count();
    let lines = match bytes.last() {
        None => 0_usize,
        Some(&b'\n') => nl,
        Some(_) => nl.saturating_add(1_usize),
    };
    u64::try_from(lines).map_err(|_| String::from("line count exceeds u64::MAX"))
}

fn measure_file_stats(
    root: &Path,
    rel: &str,
    beside: Option<&str>,
) -> Result<(u64, usize), String> {
    let bytes = load_file_bytes(root, rel, beside)?;
    Ok((count_logical_lines(&bytes)?, bytes.len()))
}

/// Check whether a Tastemaker request can run on the fast single-file Rust structural path
/// (with warm cache), OR requires full P3 multi-language / parameterized / 2-stage execution.
pub(crate) fn requires_p3_multi_stage(request: &PackRequest) -> Result<bool, String> {
    let mut err_buf = String::new();
    for (rule_id, query) in &request.rules {
        if is_legacy_relational_query(query) {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{rule_id}: legacy pre-P3 relational RyoQL (`let ... = select ...`) is unsupported on the canonical P3 engine; lift the rule to P3 structural (`match ...; emit ...`) or 2-stage (`extract ...; compare ...; emit ...`) RyoQL"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
    }
    let Some(meta) = request.tastemaker_meta.as_ref() else {
        return Ok(false);
    };
    if !meta.placed.is_empty() {
        return Ok(true);
    }
    if meta.rule_specs.values().any(|spec| {
        !spec.parameters.is_empty() || !spec.include.is_empty() || !spec.exclude.is_empty()
    }) {
        return Ok(true);
    }
    if meta
        .rule_specs
        .values()
        .flat_map(|spec| spec.languages.iter())
        .any(|lang| !matches!(lang.as_str(), "rust" | "rs"))
    {
        return Ok(true);
    }
    for query in request.rules.values() {
        if has_p3_stage_keyword(query) {
            return Ok(true);
        }
    }
    Ok(false)
}

struct P3PackExecutor<'a, K: Instruments> {
    request: &'a PackRequest,
    rule_names: &'a [String],
    rule_queries: &'a [&'a str],
    rule_specs: &'a [Option<&'a TastemakerRuleSpec>],
    rule_bindings: &'a [Vec<QueryParamBinding>],
    query_modules: &'a [QueryModule],
    placed_rows: &'a [ExportedPlacedRow],
    beside_by_path: BTreeMap<&'a str, &'a str>,
    file_stats: Vec<(u64, usize)>,
    file_langs: Vec<Option<TmLang>>,
    file_index_by_path: BTreeMap<&'a str, usize>,
    exec_workers: ExecutionWorkers,
    py_ver: ryo_python::settings::PythonTargetVersion,
    kit: K,
    flat_hits: Vec<(usize, usize, u32, u32, u32)>,
    all_rejected: BTreeSet<String>,
}

impl<K: Instruments> P3PackExecutor<'_, K> {
    fn run_language(&mut self, lang: TmLang, rule_indices: &[usize]) -> Result<(), String> {
        let target_global_indices: Vec<usize> = self
            .file_langs
            .iter()
            .enumerate()
            .filter_map(|(idx, file_lang)| (*file_lang == Some(lang)).then_some(idx))
            .collect();
        let target_files: Vec<SourceFile> = target_global_indices
            .iter()
            .map(|&idx| {
                let rel = self.request.files[idx].as_str();
                let bytes = load_file_bytes(
                    &self.request.root,
                    rel,
                    self.beside_by_path.get(rel).copied(),
                )?;
                Ok(SourceFile {
                    path: BatchPath(rel.to_owned()),
                    source: BatchBytes(bytes),
                })
            })
            .collect::<Result<Vec<SourceFile>, String>>()?;
        let additional_files: Vec<CorpusFileMeta> = self
            .file_langs
            .iter()
            .enumerate()
            .filter_map(|(idx, file_lang)| {
                if *file_lang == Some(lang) {
                    return None;
                }
                let (lines, bytes) = self.file_stats[idx];
                Some(CorpusFileMeta {
                    corpus_path: BatchPath(self.request.files[idx].as_str().to_owned()),
                    corpus_lines: SdkLineCount(lines),
                    corpus_bytes: SdkCorpusBytes(bytes),
                })
            })
            .collect();

        let pack_spec = MultiFilePackSpec {
            multi_rules: rule_indices
                .iter()
                .map(|&global_idx| MultiFileRuleSpec {
                    multi_rule_name: SdkRuleName(self.rule_names[global_idx].as_str().to_owned()),
                    multi_rule_source: SdkRuleSource(self.rule_queries[global_idx].to_owned()),
                    multi_rule_params: Vec::from(self.rule_bindings[global_idx].as_slice()),
                })
                .collect(),
            hosted_specs: vec![placed_hosted_schema()],
        };
        let sdk_modules: Vec<QueryModule> = self.query_modules.to_vec();
        let placed_table = build_placed_hosted_table(self.placed_rows)?;
        let lang_name = lang.as_str();
        let mut err_buf = String::new();

        macro_rules! run_sdk_multi {
            ($provider_expr:expr) => {{
                let provider = $provider_expr;
                let runner = ryo_sdk::factory::new(
                    SdkSettings {
                        provider_name: ProviderName(lang_name.to_owned()),
                        workers: self.exec_workers,
                        cache: BatchCache::Off,
                        screening: ScreeningPolicy::Diagnosed,
                        modules: sdk_modules,
                    },
                    &provider,
                    NoopSdkLoader,
                    NoopSdkSink,
                );
                let compiled = runner.compile_multi(pack_spec).map_err(|err| {
                    let mut msg = String::new();
                    if write!(&mut msg, "compile {lang_name}: {err}").is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    msg
                })?;
                runner
                    .run_multi(MultiFileRunRequest {
                        multi_program: compiled,
                        multi_files: target_files,
                        additional_files,
                        hosted_tables: vec![placed_table],
                        multi_recording: ProfileRecording::Off,
                        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
                    })
                    .map_err(|err| {
                        let mut msg = String::new();
                        if write!(&mut msg, "execute {lang_name}: {err}").is_err() {
                            unreachable!("writing to String cannot fail");
                        }
                        msg
                    })?
            }};
        }

        let report = match lang {
            TmLang::Rust => run_sdk_multi!(ryo_rust::factory::new(self.kit.clone())),
            TmLang::Typescript => run_sdk_multi!(ryo_typescript::factory::new(self.kit.clone())),
            TmLang::Python => run_sdk_multi!(ryo_python::factory::new(
                self.kit.clone(),
                ryo_python::settings::Settings::new(self.py_ver),
            )),
            TmLang::Go => run_sdk_multi!(ryo_go::factory::new(self.kit.clone())),
            TmLang::Toml => run_sdk_multi!(ryo_toml::factory::new(self.kit.clone())),
            TmLang::Json => run_sdk_multi!(ryo_json::factory::new(self.kit.clone())),
            TmLang::Html => run_sdk_multi!(ryo_html::factory::new(self.kit.clone())),
            TmLang::Css => run_sdk_multi!(ryo_css::factory::new(self.kit.clone())),
            TmLang::Markdown => run_sdk_multi!(ryo_markdown::factory::new(self.kit.clone())),
            TmLang::Yaml => run_sdk_multi!(ryo_yaml::factory::new(self.kit.clone())),
            TmLang::Sql => run_sdk_multi!(ryo_sql::factory::new(self.kit.clone())),
            TmLang::Bash => run_sdk_multi!(ryo_bash::factory::new(
                self.kit.clone(),
                ryo_bash::settings::Settings::latest(),
            )),
            TmLang::Haskell => run_sdk_multi!(ryo_haskell::factory::new(
                self.kit.clone(),
                ryo_haskell::settings::Settings::latest(),
            )),
            TmLang::Elixir => run_sdk_multi!(ryo_elixir::factory::new(self.kit.clone())),
        };

        for rej in report.multi_rejected_files {
            self.all_rejected.insert(rej.rejected_path.0);
        }
        for (global_file_idx, hit) in report.multi_findings.into_iter().flat_map(|file_findings| {
            let global_file_idx = target_global_indices[file_findings.file_index.0];
            file_findings
                .hits
                .into_iter()
                .map(move |hit| (global_file_idx, hit))
        }) {
            let path = &self.request.files[global_file_idx];
            let global_rule = rule_indices[hit.rule.0];
            if let Some(spec) = self.rule_specs[global_rule]
                && !path_allowed_by_globs(path, &spec.include, &spec.exclude)
            {
                continue;
            }
            let rule_u32 = match u32::try_from(global_rule) {
                Ok(v) => v,
                Err(_) => {
                    err_buf.clear();
                    if write!(&mut err_buf, "rule index exceeds u32::MAX").is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            };
            let seq = self.flat_hits.len();
            self.flat_hits
                .push((global_file_idx, seq, rule_u32, hit.start.0, hit.end.0));
        }
        for hit in report.compare_hits {
            let global_rule = rule_indices[hit.compare_rule.0];
            let hit_file = hit.compare_file.0.as_str();
            if let Some(spec) = self.rule_specs[global_rule]
                && !path_allowed_by_globs(hit_file, &spec.include, &spec.exclude)
            {
                continue;
            }
            let Some(&file_idx) = self.file_index_by_path.get(hit_file) else {
                err_buf.clear();
                if write!(
                    &mut err_buf,
                    "Stage-2 compare hit referenced file `{hit_file}` outside corpus"
                )
                .is_err()
                {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            };
            let (s, e) = match hit.compare_span {
                CompareHitSpan::Range {
                    range_start,
                    range_end,
                } => (range_start.0, range_end.0),
                CompareHitSpan::FileOnly => (0_u32, 0_u32),
            };
            let rule_u32 = match u32::try_from(global_rule) {
                Ok(v) => v,
                Err(_) => {
                    err_buf.clear();
                    if write!(&mut err_buf, "rule index exceeds u32::MAX").is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            };
            let seq = self.flat_hits.len();
            self.flat_hits.push((file_idx, seq, rule_u32, s, e));
        }
        Ok(())
    }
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
    let mod_entries = module_paths(
        pack,
        overrides.as_ref().and_then(|r| r.query_modules.as_ref()),
        Some("rust/tastemaker"),
    )?;
    let mut query_modules = Vec::with_capacity(mod_entries.len());
    let mut err_buf = String::new();
    for (name, path) in mod_entries {
        let file = pack.join(path);
        let meta_info = match fs::metadata(&file) {
            Ok(info) => info,
            Err(err) => {
                err_buf.clear();
                if write!(&mut err_buf, "{} {err}", file.display()).is_err() {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        if meta_info.len() > MAX_FILE_BYTES {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{} exceeds {MAX_FILE_BYTES} bytes",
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
                if write!(&mut err_buf, "{} {err}", file.display()).is_err() {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        query_modules.push(QueryModule {
            module_name: SdkModuleName(name),
            module_source: SdkModuleSource(body),
        });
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

    let mut rule_lang_masks: Vec<u16> = Vec::with_capacity(rule_names.len());
    let mut active_langs_mask = 0_u16;
    for (idx, name) in rule_names.iter().enumerate() {
        if is_legacy_relational_query(rule_queries[idx]) {
            err_buf.clear();
            if write!(
                &mut err_buf,
                "{name}: legacy pre-P3 relational RyoQL (`let ... = select ...`) is unsupported on the canonical P3 engine; lift the rule to P3 structural (`match ...; emit ...`) or 2-stage (`extract ...; compare ...; emit ...`) RyoQL"
            )
            .is_err()
            {
                unreachable!("writing to String cannot fail");
            }
            return Err(err_buf);
        }
        let mask = match rule_lang_mask(rule_specs[idx]) {
            Ok(m) => m,
            Err(other) => {
                err_buf.clear();
                if write!(
                    &mut err_buf,
                    "unsupported tastemaker rule language `{other}`"
                )
                .is_err()
                {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        active_langs_mask |= mask;
        rule_lang_masks.push(mask);
    }

    let rule_bindings: Vec<Vec<QueryParamBinding>> = rule_names
        .iter()
        .enumerate()
        .map(|(idx, name)| match rule_specs[idx] {
            Some(spec) => json_params_to_sdk_bindings(name, &spec.parameters),
            None => Ok(Vec::new()),
        })
        .collect::<Result<Vec<_>, _>>()?;

    let py_ver = python_target(py_target)?;
    let placed_rows = meta.map_or(&[][..], |m| m.placed.as_slice());

    let beside_by_path: BTreeMap<&str, &str> = request
        .beside
        .iter()
        .map(|(p, body)| (p.as_str(), body.as_str()))
        .collect();
    let file_stats: Vec<(u64, usize)> = request
        .files
        .iter()
        .map(|rel| {
            measure_file_stats(
                &request.root,
                rel,
                beside_by_path.get(rel.as_str()).copied(),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let file_langs: Vec<Option<TmLang>> = request
        .files
        .iter()
        .map(|rel| TmLang::from_path(rel))
        .collect();
    let file_index_by_path: BTreeMap<&str, usize> = request
        .files
        .iter()
        .enumerate()
        .map(|(idx, rel)| (rel.as_str(), idx))
        .collect();

    let mut source_bytes = 0_u64;
    for &(_, byte_len) in &file_stats {
        let len_u64 = match u64::try_from(byte_len) {
            Ok(v) => v,
            Err(_) => {
                err_buf.clear();
                if write!(&mut err_buf, "file byte length exceeds u64::MAX").is_err() {
                    unreachable!("writing to String cannot fail");
                }
                return Err(err_buf);
            }
        };
        source_bytes = source_bytes.saturating_add(len_u64);
    }

    let mut executor = P3PackExecutor {
        request,
        rule_names: &rule_names,
        rule_queries: &rule_queries,
        rule_specs: &rule_specs,
        rule_bindings: &rule_bindings,
        query_modules: &query_modules,
        placed_rows,
        beside_by_path,
        file_stats,
        file_langs,
        file_index_by_path,
        exec_workers,
        py_ver,
        kit,
        flat_hits: Vec::new(),
        all_rejected: BTreeSet::new(),
    };

    let active_langs: Vec<TmLang> = TmLang::ALL
        .into_iter()
        .filter(|lang| (active_langs_mask & lang.bit()) != 0)
        .collect();
    for lang in active_langs {
        let lang_bit = lang.bit();
        let rule_indices: Vec<usize> = rule_lang_masks
            .iter()
            .enumerate()
            .filter_map(|(idx, &mask)| ((mask & lang_bit) != 0).then_some(idx))
            .collect();
        executor.run_language(lang, &rule_indices)?;
    }

    let mut flat_hits = executor.flat_hits;
    let all_rejected = executor.all_rejected;

    flat_hits.sort_unstable_by_key(|&(file_idx, seq, _, _, _)| (file_idx, seq));
    let chunks: Vec<FileHitChunk> = flat_hits
        .chunk_by(|a, b| a.0 == b.0)
        .map(|group| {
            let file_idx_u32 = u32::try_from(group[0].0)
                .map_err(|_| String::from("file index exceeds u32::MAX"))?;
            let hits: Vec<(u32, u32, u32)> =
                group.iter().map(|&(_, _, r, s, e)| (r, s, e)).collect();
            Ok((file_idx_u32, ChunkHits::Owned(hits)))
        })
        .collect::<Result<Vec<_>, String>>()?;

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
