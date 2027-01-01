//! Canonical P3 Tastemaker multi-language, parameterized, 2-stage (`match`/`extract` + `compare`)
//! execution adapter delegating compilation and execution strictly through the public `ryo` SDK.

use crate::{
    Cli, NativeBatch, PackRequest, ensure_unique_paths, load_request_json, load_starlark_libraries,
    python_target, structural,
};
use cpu_time::ProcessTime;
use instrumentation::{Instruments, point_literal};
use ryo_binding_starlark::rules::{
    Client as _, Entry, ModulePath, ParamKey, ParamNumber, ParamText, ParamValue, Request, Source,
};
use ryo_sdk::query::{
    ByteSpan, Cache, CacheOutcome, Client as _, DiskFile, FileBytes, FileMeta, FilePath,
    FileReadability, Files, Instrumented, ModulePath as SdkModulePath, Program as _, RuleId,
    Settings, SourceFile, Span, StreamItem, Workers,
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

fn json_value_to_param_value(
    rule_id: &str,
    name: &str,
    val: &serde_json::Value,
) -> Result<ParamValue, String> {
    enum Step<'a> {
        Visit(&'a serde_json::Value),
        BuildList(usize),
        BuildMap(Vec<ParamKey>),
    }
    let mut work: Vec<Step<'_>> = vec![Step::Visit(val)];
    let mut out: Vec<ParamValue> = Vec::with_capacity(4);
    let mut err_buf = String::new();
    while let Some(step) = work.pop() {
        match step {
            Step::Visit(node) => match node {
                serde_json::Value::String(s) => {
                    out.push(ParamValue::Text(ParamText::from(s.as_str())));
                }
                serde_json::Value::Number(n) => {
                    let Some(i) = n.as_i64() else {
                        err_buf.clear();
                        if write!(
                            &mut err_buf,
                            "{rule_id}: parameter `{name}` must be an integer, got `{n}`"
                        )
                        .is_err()
                        {
                            unreachable!("writing to String cannot fail");
                        }
                        return Err(err_buf);
                    };
                    out.push(ParamValue::Number(ParamNumber(i)));
                }
                serde_json::Value::Bool(b) => {
                    out.push(if *b {
                        ParamValue::True
                    } else {
                        ParamValue::False
                    });
                }
                serde_json::Value::Array(items) => {
                    work.push(Step::BuildList(items.len()));
                    work.extend(items.iter().rev().map(Step::Visit));
                }
                serde_json::Value::Object(entries) => {
                    let keys: Vec<ParamKey> =
                        entries.keys().map(|k| ParamKey::from(k.as_str())).collect();
                    work.push(Step::BuildMap(keys));
                    work.extend(entries.values().rev().map(Step::Visit));
                }
                other => {
                    err_buf.clear();
                    if write!(
                        &mut err_buf,
                        "{rule_id}: unsupported parameter `{name}` value type: `{other}`"
                    )
                    .is_err()
                    {
                        unreachable!("writing to String cannot fail");
                    }
                    return Err(err_buf);
                }
            },
            Step::BuildList(len) => {
                let split = out.len().saturating_sub(len);
                let children = out.split_off(split);
                out.push(ParamValue::List(children));
            }
            Step::BuildMap(keys) => {
                let split = out.len().saturating_sub(keys.len());
                let values = out.split_off(split);
                let map: BTreeMap<ParamKey, ParamValue> = keys.into_iter().zip(values).collect();
                out.push(ParamValue::Map(map));
            }
        }
    }
    out.pop()
        .ok_or_else(|| String::from("internal error converting parameter value"))
}

/// Convert JSON `"parameters"` map into typed `BTreeMap<ParamKey, ParamValue>` (fail closed on unsupported types).
fn json_params_to_binding_params(
    rule_id: &str,
    params: &BTreeMap<String, serde_json::Value>,
) -> Result<BTreeMap<ParamKey, ParamValue>, String> {
    params
        .iter()
        .map(|(name, val)| {
            let value = json_value_to_param_value(rule_id, name, val)?;
            Ok((ParamKey::from(name.as_str()), value))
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

fn measure_file_bytes(root: &Path, rel: &str, beside: Option<&str>) -> Result<u64, String> {
    if let Some(edited) = beside {
        return u64::try_from(edited.len()).map_err(|_| {
            let mut msg = String::new();
            if write!(&mut msg, "{rel}: byte length exceeds u64::MAX").is_err() {
                unreachable!("writing to String cannot fail");
            }
            msg
        });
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
    Ok(meta.len())
}

/// Check whether a Tastemaker request needs multi-language / parameterized / include-exclude
/// orchestration via `run_tastemaker_p3`, OR can run directly on the single-language Rust
/// `ryo_sdk` path (which natively executes both single-file and cross-file Rust rules).
pub(crate) fn requires_p3_multi_stage(
    _cli: &Cli,
    request: &PackRequest,
    _pack: &Path,
) -> Result<bool, String> {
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
    if let Some(meta) = request.tastemaker_meta.as_ref() {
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
    }
    Ok(false)
}

struct P3PackExecutor<'a, K: Instruments> {
    request: &'a PackRequest,
    cache_dir: Option<&'a Path>,
    libraries: Option<BTreeMap<ModulePath, Source>>,
    rule_names: &'a [String],
    rule_queries: &'a [&'a str],
    rule_specs: &'a [Option<&'a TastemakerRuleSpec>],
    beside_by_path: BTreeMap<&'a str, &'a str>,
    file_langs: Vec<Option<TmLang>>,
    file_index_by_path: BTreeMap<&'a str, u32>,
    workers: Workers,
    py_ver: ryo_python::settings::TargetVersion,
    kit: K,
    hits: structural::StreamHitCollector,
    all_evaluated: BTreeSet<std::sync::Arc<str>>,
    all_replayed: BTreeSet<std::sync::Arc<str>>,
    all_unreadable: BTreeSet<std::sync::Arc<str>>,
    all_rejected: BTreeSet<std::sync::Arc<str>>,
    loaded_caches: usize,
    created_caches: usize,
}

impl<K: Instruments> P3PackExecutor<'_, K> {
    fn run_language(
        &mut self,
        lang: TmLang,
        rule_indices: &[usize],
        is_last: bool,
    ) -> Result<(), String> {
        let target_global_indices: Vec<usize> = self
            .file_langs
            .iter()
            .enumerate()
            .filter_map(|(idx, file_lang)| (*file_lang == Some(lang)).then_some(idx))
            .collect();
        if target_global_indices.is_empty() {
            return Ok(());
        }
        let disk_files: Vec<DiskFile> = target_global_indices
            .iter()
            .filter_map(|&idx| {
                let rel = self.request.files[idx].as_str();
                (!self.beside_by_path.contains_key(rel)).then(|| DiskFile {
                    path: FilePath::from(rel),
                    module: SdkModulePath::from(""),
                })
            })
            .collect();
        let overrides: Vec<SourceFile> = target_global_indices
            .iter()
            .filter_map(|&idx| {
                let rel = self.request.files[idx].as_str();
                self.beside_by_path.get(rel).map(|&edited| {
                    let executable = structural::disk_file_executable(&self.request.root.join(rel));
                    SourceFile {
                        path: FilePath::from(rel),
                        bytes: FileBytes(Vec::from(edited.as_bytes())),
                        meta: FileMeta {
                            executable,
                            readable: FileReadability::Readable,
                            module: SdkModulePath::from(""),
                        },
                    }
                })
            })
            .collect();
        let target_files = Files::Disk {
            root: self.request.root.clone(),
            files: disk_files,
            overrides,
        };

        let mut rule_index_by_name: BTreeMap<&str, usize> = BTreeMap::new();
        let entries: Vec<Entry> = rule_indices
            .iter()
            .map(|&global_idx| {
                let rule_name = self.rule_names[global_idx].as_str();
                rule_index_by_name.insert(rule_name, global_idx);
                let mut entry_path = String::with_capacity(rule_name.len() + 18);
                if write!(&mut entry_path, "rules/{rule_name}/query.star").is_err() {
                    unreachable!("writing to String cannot fail");
                }
                let params = match self.rule_specs[global_idx] {
                    Some(spec) => json_params_to_binding_params(rule_name, &spec.parameters)?,
                    None => BTreeMap::new(),
                };
                Ok(Entry {
                    id: RuleId::from(rule_name),
                    path: ModulePath(entry_path),
                    source: Source::from(self.rule_queries[global_idx]),
                    params,
                })
            })
            .collect::<Result<Vec<Entry>, String>>()?;
        let libraries = if is_last {
            self.libraries.take().unwrap_or_default()
        } else {
            self.libraries.as_ref().map_or_else(BTreeMap::new, |libs| {
                libs.iter()
                    .map(|(k, v)| (ModulePath::from(k.0.as_str()), Source::from(v.0.as_str())))
                    .collect()
            })
        };
        let lang_name = lang.as_str();
        let loaded_rules = self
            .kit
            .measure_with_counts(const { point_literal(b"bind.run") }, &[], || {
                ryo_binding_starlark::factory::new().load(Request { entries, libraries })
            })
            .map_err(|err| {
                let mut msg = String::new();
                if write!(&mut msg, "load starlark {lang_name}: {err}").is_err() {
                    unreachable!("writing to String cannot fail");
                }
                msg
            })?;
        let mut err_buf = String::new();

        let cache = match self.cache_dir {
            Some(dir) => Cache::Directory(dir.to_path_buf()),
            None => Cache::Off,
        };

        macro_rules! run_sdk {
            ($provider_expr:expr) => {{
                let provider = $provider_expr;
                let client = ryo_sdk::factory::new(
                    Settings {
                        workers: self.workers,
                        cache,
                    },
                    Instrumented {
                        languages: &provider,
                        instruments: self.kit.clone(),
                    },
                );
                let program = self
                    .kit
                    .measure_with_counts(
                        const {
                            point_literal(
                                b"ryo_operators::direct_match::concepts::compiler::compile",
                            )
                        },
                        &[],
                        || client.compile(loaded_rules),
                    )
                    .map_err(|err| {
                        let mut msg = String::new();
                        if write!(&mut msg, "compile {lang_name}: {err}").is_err() {
                            unreachable!("writing to String cannot fail");
                        }
                        msg
                    })?;
                let stream = program.query_stream(target_files).map_err(|err| {
                    let mut msg = String::new();
                    if write!(&mut msg, "execute {lang_name}: {err}").is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    msg
                })?;
                let mut done_report = None;
                for item in stream {
                    match item {
                        Ok(StreamItem::Result(result)) => {
                            let rule_name = result.rule.0.as_ref();
                            let Some(&global_rule) = rule_index_by_name.get(rule_name) else {
                                err_buf.clear();
                                if write!(
                                    &mut err_buf,
                                    "result referenced unknown rule `{rule_name}`"
                                )
                                .is_err()
                                {
                                    unreachable!("writing to String cannot fail");
                                }
                                return Err(err_buf);
                            };
                            let hit_file = result.file.0.as_ref();
                            if let Some(spec) = self.rule_specs[global_rule]
                                && !path_allowed_by_globs(hit_file, &spec.include, &spec.exclude)
                            {
                                continue;
                            }
                            let Some(&file_idx) = self.file_index_by_path.get(hit_file) else {
                                err_buf.clear();
                                if write!(
                                    &mut err_buf,
                                    "result referenced file `{hit_file}` outside corpus"
                                )
                                .is_err()
                                {
                                    unreachable!("writing to String cannot fail");
                                }
                                return Err(err_buf);
                            };
                            let (s, e) = match result.span {
                                Span::Range(ByteSpan { start, end }) => (start.0, end.0),
                                Span::File => (0_u32, 0_u32),
                            };
                            let rule_u32 = match u32::try_from(global_rule) {
                                Ok(v) => v,
                                Err(_) => {
                                    err_buf.clear();
                                    if write!(&mut err_buf, "rule index exceeds u32::MAX").is_err()
                                    {
                                        unreachable!("writing to String cannot fail");
                                    }
                                    return Err(err_buf);
                                }
                            };
                            self.hits.push_hit(file_idx, rule_u32, s, e)?;
                        }
                        Ok(StreamItem::Done(done)) => {
                            done_report = Some(done);
                        }
                        Err(err) => {
                            err_buf.clear();
                            if write!(&mut err_buf, "execute {lang_name}: {err}").is_err() {
                                unreachable!("writing to String cannot fail");
                            }
                            return Err(err_buf);
                        }
                    }
                }
                done_report.ok_or_else(|| {
                    let mut msg = String::new();
                    if write!(&mut msg, "execute {lang_name}: stream ended without Done").is_err() {
                        unreachable!("writing to String cannot fail");
                    }
                    msg
                })?
            }};
        }

        let done = match lang {
            TmLang::Rust => run_sdk!(ryo_rust::factory::new(self.kit.clone())),
            TmLang::Typescript => run_sdk!(ryo_typescript::factory::new(self.kit.clone())),
            TmLang::Python => run_sdk!(ryo_python::factory::new(
                self.kit.clone(),
                ryo_python::settings::Settings::new(self.py_ver),
            )),
            TmLang::Go => run_sdk!(ryo_go::factory::new(self.kit.clone())),
            TmLang::Toml => run_sdk!(ryo_toml::factory::new(self.kit.clone())),
            TmLang::Json => run_sdk!(ryo_json::factory::new(self.kit.clone())),
            TmLang::Html => run_sdk!(ryo_html::factory::new(self.kit.clone())),
            TmLang::Css => run_sdk!(ryo_css::factory::new(self.kit.clone())),
            TmLang::Markdown => run_sdk!(ryo_markdown::factory::new(self.kit.clone())),
            TmLang::Yaml => run_sdk!(ryo_yaml::factory::new(self.kit.clone())),
            TmLang::Sql => run_sdk!(ryo_sql::factory::new(self.kit.clone())),
            TmLang::Bash => run_sdk!(ryo_bash::factory::new(
                self.kit.clone(),
                ryo_bash::settings::Settings::latest(),
            )),
            TmLang::Haskell => run_sdk!(ryo_haskell::factory::new(
                self.kit.clone(),
                ryo_haskell::settings::Settings::latest(),
            )),
            TmLang::Elixir => run_sdk!(ryo_elixir::factory::new(self.kit.clone())),
        };

        match done.stats.cache {
            CacheOutcome::Loaded => self.loaded_caches += 1,
            CacheOutcome::Created => self.created_caches += 1,
            CacheOutcome::Disabled => {}
        }
        for path in done.stats.evaluated_files {
            self.all_evaluated.insert(path.0);
        }
        for path in done.stats.replayed_files {
            self.all_replayed.insert(path.0);
        }
        for path in done.stats.unreadable_files {
            self.all_unreadable.insert(path.0);
        }
        for rej in done.rejected_files {
            self.all_rejected.insert(rej.path.0);
        }
        Ok(())
    }
}

/// Execute a full P3 Tastemaker pack via the public `ryo` SDK (`Client::compile` + `Program::query`),
/// supporting single-file rules, parameterized rules, Stage-1 `extract` + Stage-2 `compare`,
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
    let workers_count = cli.workers.min(request.files.len().max(1));
    let workers = Workers(NonZeroUsize::new(workers_count).expect("workers >= 1"));
    let overrides = load_request_json(cli.request_json.as_deref())?;
    let query_modules = overrides.as_ref().and_then(|r| r.query_modules.as_ref());
    let libraries = load_starlark_libraries(pack, query_modules, Some("rust/tastemaker"))?;
    let mut err_buf = String::new();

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

    rule_names
        .iter()
        .zip(rule_specs.iter())
        .try_for_each(|(name, spec)| {
            if let Some(s) = spec {
                let _ = json_params_to_binding_params(name, &s.parameters)?;
            }
            Ok::<(), String>(())
        })?;

    let py_ver = python_target(py_target)?;

    let beside_by_path: BTreeMap<&str, &str> = request
        .beside
        .iter()
        .map(|(p, body)| (p.as_str(), body.as_str()))
        .collect();
    let source_bytes = request.files.iter().try_fold(0_u64, |acc, rel| {
        let len = measure_file_bytes(
            &request.root,
            rel,
            beside_by_path.get(rel.as_str()).copied(),
        )?;
        Ok::<u64, String>(acc.saturating_add(len))
    })?;
    let file_langs: Vec<Option<TmLang>> = request
        .files
        .iter()
        .map(|rel| TmLang::from_path(rel))
        .collect();
    let file_index_by_path: BTreeMap<&str, u32> = request
        .files
        .iter()
        .enumerate()
        .map(|(idx, rel)| {
            let idx_u32 = u32::try_from(idx).expect("file count exceeds u32::MAX");
            (rel.as_str(), idx_u32)
        })
        .collect();

    let mut executor = P3PackExecutor {
        request,
        cache_dir: cli.cache_dir.as_deref(),
        libraries: Some(libraries),
        rule_names: &rule_names,
        rule_queries: &rule_queries,
        rule_specs: &rule_specs,
        beside_by_path,
        file_langs,
        file_index_by_path,
        workers,
        py_ver,
        kit,
        hits: structural::StreamHitCollector::new(crate::HIT_RAM_SPILL_THRESHOLD),
        all_evaluated: BTreeSet::new(),
        all_replayed: BTreeSet::new(),
        all_unreadable: BTreeSet::new(),
        all_rejected: BTreeSet::new(),
        loaded_caches: 0,
        created_caches: 0,
    };

    let active_langs: Vec<TmLang> = TmLang::ALL
        .into_iter()
        .filter(|lang| (active_langs_mask & lang.bit()) != 0)
        .collect();
    let active_count = active_langs.len();
    for (lang_idx, lang) in active_langs.into_iter().enumerate() {
        let lang_bit = lang.bit();
        let rule_indices: Vec<usize> = rule_lang_masks
            .iter()
            .enumerate()
            .filter_map(|(idx, &mask)| ((mask & lang_bit) != 0).then_some(idx))
            .collect();
        executor.run_language(lang, &rule_indices, lang_idx + 1 == active_count)?;
    }
    let warm_cache_loaded = executor.loaded_caches;
    let warm_cache_created = executor.created_caches;

    let chunks = executor.hits.finish()?;
    let all_evaluated = executor.all_evaluated;
    let all_replayed = executor.all_replayed;
    let all_unreadable = executor.all_unreadable;
    let all_rejected = executor.all_rejected;

    let live_paths: Vec<String> = all_evaluated
        .into_iter()
        .map(|path| String::from(path.as_ref()))
        .collect();
    let replayed_paths: Vec<String> = all_replayed
        .into_iter()
        .filter(|path| {
            live_paths
                .binary_search_by(|s| s.as_str().cmp(path.as_ref()))
                .is_err()
        })
        .map(|path| String::from(path.as_ref()))
        .collect();
    let mut processed_paths: Vec<String> = live_paths
        .iter()
        .chain(replayed_paths.iter())
        .map(|path| String::from(path.as_str()))
        .collect();
    processed_paths.sort_unstable();
    let refused_files: Vec<String> = all_rejected
        .into_iter()
        .map(|path| String::from(path.as_ref()))
        .collect();
    let refused = refused_files.len();
    let live_refused = refused_files
        .iter()
        .filter(|path| live_paths.binary_search(path).is_ok())
        .count();
    let files_processed = live_paths.len();
    let cache_replayed = replayed_paths.len();
    let skipped = request.files.len().saturating_sub(processed_paths.len());
    let unread = all_unreadable.len();
    let unread_samples: Vec<String> = all_unreadable
        .into_iter()
        .take(16)
        .map(|path| String::from(path.as_ref()))
        .collect();

    Ok(NativeBatch {
        rules: rule_names,
        files: request.files.clone(),
        processed_paths,
        live_paths,
        replayed_paths,
        chunks,
        workers: workers_count,
        files_processed,
        cache_replayed,
        skipped,
        source_bytes,
        unread,
        unread_samples,
        refused,
        live_refused,
        refused_files,
        warm_cache_loaded,
        warm_cache_created,
        wall_ms: start.elapsed().as_secs_f64() * 1000.0,
        cpu_ms: cpu.elapsed().as_secs_f64() * 1000.0,
    })
}
